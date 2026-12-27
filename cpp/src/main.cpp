// llmquota-imgui: the Dear ImGui dashboard. Talks to llmquotad on loopback
// and starts it when the API is offline, like llmquota-egui.

#include <cstdio>
#include <cstdlib>
#include <optional>
#include <string>
#include <string_view>

#include <GLFW/glfw3.h>
#include <imgui.h>
#include <imgui_impl_glfw.h>
#include <imgui_impl_opengl3.h>

#include "core/client.hpp"
#include "core/controller.hpp"
#include "core/prefs.hpp"
#include "core/service.hpp"
#include "ui/app.hpp"
#include "ui/fonts.hpp"
#include "ui/theme.hpp"
#include "ui/widgets.hpp"

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace {

// A GUI-subsystem exe has no console: borrow the parent's for --help and errors.
void attach_console() {
#ifdef _WIN32
    if (GetConsoleWindow() == nullptr && AttachConsole(ATTACH_PARENT_PROCESS)) {
        FILE* f = nullptr;
        freopen_s(&f, "CONOUT$", "w", stdout);
        freopen_s(&f, "CONOUT$", "w", stderr);
    }
#endif
}

struct Args {
    std::optional<std::string> daemon;
    std::string base = "http://127.0.0.1:8787";
};

Args parse_args(int argc, char** argv) {
    Args a;
    if (const char* env = std::getenv("LLMQUOTAD"); env && std::string_view(env).find_first_not_of(" \t") != std::string_view::npos)
        a.daemon = env;
    for (int i = 1; i < argc; ++i) {
        const std::string_view arg = argv[i];
        if (arg == "--daemon" && i + 1 < argc) {
            a.daemon = argv[++i];
        } else if (arg == "--base-url" && i + 1 < argc) {
            a.base = argv[++i];
        } else if (arg == "--help" || arg == "-h") {
            attach_console();
            std::puts("llmquota-imgui [--daemon <path>] [--base-url http://127.0.0.1:8787]\n"
                      "  --daemon     llmquotad to start when the API is offline (or env LLMQUOTAD; default: next to this exe)\n"
                      "  --base-url   loopback API base URL (host must be 127.0.0.1, localhost or [::1])");
            std::exit(0);
        }
    }
    return a;
}

// Window coordinates per logical point. The UI is laid out in points, like
// egui's: on Windows and X11 GLFW reports physical pixels, so at 175% a point
// is 1.75 window units; on macOS window units are already points (the Retina
// factor is in the framebuffer), so this is 1 there.
float points_scale(GLFWwindow* window) {
    float sx = 1.0f, sy = 1.0f;
    glfwGetWindowContentScale(window, &sx, &sy);
    int ww = 0, wh = 0, fw = 0, fh = 0;
    glfwGetWindowSize(window, &ww, &wh);
    glfwGetFramebufferSize(window, &fw, &fh);
    const float fb_per_window = ww > 0 && fw > 0 ? static_cast<float>(fw) / static_cast<float>(ww) : 1.0f;
    const float k = sx / fb_per_window;
    return k >= 0.5f && k <= 8.0f ? k : 1.0f;
}

// The backend feeds ImGui window coordinates; ImGui works in points.
void cursor_pos_callback(GLFWwindow* window, double x, double y) {
    const double k = points_scale(window);
    ImGui_ImplGlfw_CursorPosCallback(window, x / k, y / k);
}

// Display size in points; the framebuffer scale carries the rest, so ImGui
// rasterizes fonts at full pixel density and text stays sharp.
void apply_points_scale(GLFWwindow* window) {
    ImGuiIO& io = ImGui::GetIO();
    const float k = points_scale(window);
    if (k == 1.0f || io.DisplaySize.x <= 0.0f || io.DisplaySize.y <= 0.0f) return;
    int fw = 0, fh = 0;
    glfwGetFramebufferSize(window, &fw, &fh);
    io.DisplaySize = ImVec2(io.DisplaySize.x / k, io.DisplaySize.y / k);
    if (fw > 0 && fh > 0)
        io.DisplayFramebufferScale = ImVec2(static_cast<float>(fw) / io.DisplaySize.x, static_cast<float>(fh) / io.DisplaySize.y);
    // The backend's fallback for a focused window the cursor is outside of
    // reports raw window coordinates: report it in points instead.
    if (glfwGetWindowAttrib(window, GLFW_FOCUSED)) {
        double x = 0.0, y = 0.0;
        glfwGetCursorPos(window, &x, &y);
        io.AddMousePosEvent(static_cast<float>(x / k), static_cast<float>(y / k));
    }
}

int fail(const std::string& message) {
    attach_console();
    std::fprintf(stderr, "%s\n", message.c_str());
    return 2;
}

}  // namespace

int main(int argc, char** argv) {
    const Args args = parse_args(argc, argv);
    const lq::BaseUrlResult base = lq::validate_base_url(args.base);
    if (!base.value) return fail("invalid --base-url '" + args.base + "': " + base.error);

    const auto daemon = lq::find_daemon(args.daemon, lq::sibling_exe("llmquotad"),
                                        [](const std::filesystem::path& p) {
                                            std::error_code ec;
                                            return std::filesystem::is_regular_file(p, ec);
                                        });
    std::optional<std::string> daemon_error;
    if (!daemon)
        daemon_error = args.daemon ? "llmquotad not found at '" + *args.daemon + "' - auto-start disabled"
                                   : "llmquotad not found next to this app (pass --daemon or set LLMQUOTAD) - auto-start disabled";

    // Preferences live in the daemon's data folder, beside egui's.
    std::optional<std::filesystem::path> prefs_path;
    if (daemon)
        if (auto dir = lq::daemon_data_dir(*daemon)) prefs_path = *dir / lq::kPrefsFileName;

    glfwSetErrorCallback([](int code, const char* desc) { std::fprintf(stderr, "GLFW error %d: %s\n", code, desc); });
    if (!glfwInit()) return fail("could not initialise GLFW (no display?)");
#ifdef __APPLE__
    const char* glsl = "#version 150";
    glfwWindowHint(GLFW_CONTEXT_VERSION_MAJOR, 3);
    glfwWindowHint(GLFW_CONTEXT_VERSION_MINOR, 2);
    glfwWindowHint(GLFW_OPENGL_PROFILE, GLFW_OPENGL_CORE_PROFILE);
    glfwWindowHint(GLFW_OPENGL_FORWARD_COMPAT, GL_TRUE);
#else
    const char* glsl = "#version 130";
    glfwWindowHint(GLFW_CONTEXT_VERSION_MAJOR, 3);
    glfwWindowHint(GLFW_CONTEXT_VERSION_MINOR, 0);
#endif
    // 460x600 points, like egui (the compact list): sized by the monitor's
    // scale on Windows and X11, and resized by GLFW when the window moves to a
    // monitor with another.
    glfwWindowHint(GLFW_SCALE_TO_MONITOR, GLFW_TRUE);
    GLFWwindow* window = glfwCreateWindow(460, 600, "LLMQuota", nullptr, nullptr);
    if (!window) {
        glfwTerminate();
        return fail("could not open a window (OpenGL 3 needed)");
    }
    glfwMakeContextCurrent(window);
    glfwSwapInterval(1);

    IMGUI_CHECKVERSION();
    ImGui::CreateContext();
    ImGuiIO& io = ImGui::GetIO();
    io.IniFilename = nullptr;  // window state is not worth a file
    io.ConfigFlags |= ImGuiConfigFlags_NavEnableKeyboard;
    lq::ui::load_fonts();
    lq::ui::apply_style(false);
    ImGui_ImplGlfw_InitForOpenGL(window, true);
    glfwSetCursorPosCallback(window, cursor_pos_callback);  // replaces the backend's, which it forwards to
    ImGui_ImplOpenGL3_Init(glsl);

    {
        lq::WorkerLink link;
        lq::Worker worker(lq::WorkerConfig{*base.value, daemon, daemon_error, [] { glfwPostEmptyEvent(); }}, link);
        lq::Controller controller(link, prefs_path);
        lq::ui::App app(controller, *base.value);
        int floating = -1;  // the GLFW_FLOATING value last set

        while (!glfwWindowShouldClose(window)) {
            // Always on top: on in the small list by default (Settings).
            if (const int want = controller.prefs().on_top_now() ? 1 : 0; want != floating) {
                glfwSetWindowAttrib(window, GLFW_FLOATING, want ? GLFW_TRUE : GLFW_FALSE);
                floating = want;
            }
            // Sleep until input, a worker event or the next timed redraw.
            glfwWaitEventsTimeout(lq::ui::take_frame_request(0.5));
            ImGui_ImplOpenGL3_NewFrame();
            ImGui_ImplGlfw_NewFrame();
            apply_points_scale(window);
            ImGui::NewFrame();
            app.draw();
            ImGui::Render();
            int w = 0, h = 0;
            glfwGetFramebufferSize(window, &w, &h);
            glViewport(0, 0, w, h);
            const ImVec4 bg = lq::ui::col::surface950.vec4();
            glClearColor(bg.x, bg.y, bg.z, 1.0f);
            glClear(GL_COLOR_BUFFER_BIT);
            ImGui_ImplOpenGL3_RenderDrawData(ImGui::GetDrawData());
            glfwSwapBuffers(window);
            // Input often needs a second frame to settle (hover, popups).
            if (ImGui::IsAnyItemActive() || io.MouseDelta.x != 0.0f || io.MouseDelta.y != 0.0f || io.InputQueueCharacters.Size > 0)
                lq::ui::request_frame_after(0.0);
        }
        glfwHideWindow(window);
        worker.stop(std::chrono::seconds(2));
    }

    ImGui_ImplOpenGL3_Shutdown();
    ImGui_ImplGlfw_Shutdown();
    ImGui::DestroyContext();
    glfwDestroyWindow(window);
    glfwTerminate();
    return 0;
}
