// llmquota-imgui: the Dear ImGui dashboard. Talks to llmquotad on loopback
// and starts it when the API is offline, like llmquota-egui.

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iterator>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <string_view>
#include <thread>
#include <vector>

#include <GLFW/glfw3.h>
#include <imgui.h>
#include <imgui_impl_glfw.h>
#include <imgui_impl_opengl3.h>

#include "core/client.hpp"
#include "core/controller.hpp"
#include "core/logos.hpp"
#include "core/notify.hpp"
#include "core/prefs.hpp"
#include "core/service.hpp"
#include "ui/app.hpp"
#include "ui/fonts.hpp"
#include "ui/theme.hpp"
#include "ui/widgets.hpp"
#include "window_icon_png.hpp"

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#define GLFW_EXPOSE_NATIVE_WIN32
#include <GLFW/glfw3native.h>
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
    bool base_given = false;  // --base-url: used as is, never endpoint.json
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
            a.base_given = true;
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

struct WorkArea {
    int x = 0, y = 0, w = 1920, h = 1080;
};

// The work area of the monitor holding a point (the primary one if none does).
WorkArea work_area_at(int px, int py) {
    int count = 0;
    GLFWmonitor** monitors = glfwGetMonitors(&count);
    WorkArea first;
    for (int i = 0; i < count; ++i) {
        WorkArea a;
        glfwGetMonitorWorkarea(monitors[i], &a.x, &a.y, &a.w, &a.h);
        if (i == 0) first = a;
        if (px >= a.x && px < a.x + a.w && py >= a.y && py < a.y + a.h) return a;
    }
    return first;
}

// The hover card's window: borderless, above others, never taking focus
// when it shows, with an ImGui context of its own sharing the fonts.
struct Overlay {
    GLFWwindow* window = nullptr;
    ImGuiContext* ctx = nullptr;
    bool shown = false;
    int x = 0, y = 0, w = 0, h = 0;
};

void render_frame(GLFWwindow* window) {
    ImGui::Render();
    int w = 0, h = 0;
    glfwGetFramebufferSize(window, &w, &h);
    glViewport(0, 0, w, h);
    const ImVec4 bg = lq::ui::col::surface950.vec4();
    glClearColor(bg.x, bg.y, bg.z, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    ImGui_ImplOpenGL3_RenderDrawData(ImGui::GetDrawData());
    glfwSwapBuffers(window);
}

int fail(const std::string& message) {
    attach_console();
    std::fprintf(stderr, "%s\n", message.c_str());
    return 2;
}

// Live resize: on Windows (and X11) a border drag runs a modal loop inside
// glfwWaitEvents, so main-loop frames stop until release. GLFW calls the
// window refresh callback on WM_PAINT during that drag — draw and swap right
// there so the window paints continuously while resizing.
struct MainWindowFrame {
    GLFWwindow* window = nullptr;
    ImGuiContext* ctx = nullptr;
    lq::ui::App* app = nullptr;
};
MainWindowFrame g_main_frame;
bool g_drawing_main = false;

void draw_main_frame() {
    if (!g_main_frame.window || !g_main_frame.ctx || !g_main_frame.app) return;
    ImGui::SetCurrentContext(g_main_frame.ctx);
    glfwMakeContextCurrent(g_main_frame.window);
    ImGui_ImplOpenGL3_NewFrame();
    ImGui_ImplGlfw_NewFrame();
    apply_points_scale(g_main_frame.window);
    ImGui::NewFrame();
    g_main_frame.app->draw();
    render_frame(g_main_frame.window);
}

void on_window_refresh(GLFWwindow*) {
    if (g_drawing_main) return;
    g_drawing_main = true;
    draw_main_frame();
    g_drawing_main = false;
}

void on_framebuffer_resize(GLFWwindow*, int, int) {
    lq::ui::request_frame_after(0.0);
}

}  // namespace

// The window's icon on its title bar and taskbar: the C++ logo (see
// assets/README.md), so this app is easy to tell from the Rust one. macOS
// takes icons from the app bundle instead.
static void set_window_icon(GLFWwindow* window) {
#if defined(_WIN32)
    HWND hwnd = glfwGetWin32Window(window);
    HINSTANCE inst = GetModuleHandleW(nullptr);
    if (hwnd && inst) {
        HANDLE big = LoadImageW(inst, L"GLFW_ICON", IMAGE_ICON, GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON), LR_SHARED);
        HANDLE small = LoadImageW(inst, L"GLFW_ICON", IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_SHARED);
        if (big) SendMessageW(hwnd, WM_SETICON, ICON_BIG, reinterpret_cast<LPARAM>(big));
        if (small) SendMessageW(hwnd, WM_SETICON, ICON_SMALL, reinterpret_cast<LPARAM>(small));
        if (big && small) return;
    }
#endif
#if !defined(__APPLE__)
    std::vector<lq::Logo> logos;
    for (std::string_view png : {std::string_view(reinterpret_cast<const char*>(kCppIcon32), sizeof kCppIcon32),
                                 std::string_view(reinterpret_cast<const char*>(kCppIcon128), sizeof kCppIcon128)})
        if (auto logo = lq::decode_png(png)) logos.push_back(std::move(*logo));
    std::vector<GLFWimage> images;
    for (lq::Logo& l : logos) images.push_back(GLFWimage{l.width, l.height, l.rgba.data()});
    if (!images.empty()) glfwSetWindowIcon(window, static_cast<int>(images.size()), images.data());
#else
    (void)window;
#endif
}

int main(int argc, char** argv) {
    const Args args = parse_args(argc, argv);
    lq::BaseUrlResult base = lq::validate_base_url(args.base);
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
    std::optional<std::filesystem::path> follow;  // endpoint.json's folder
    if (daemon)
        if (auto dir = lq::daemon_data_dir(*daemon)) {
            prefs_path = *dir / lq::kPrefsFileName;
            // With no --base-url, the daemon's port is in endpoint.json.
            if (!args.base_given) {
                follow = *dir;
                if (auto p = lq::endpoint_port(*dir)) base.value = lq::with_port(*base.value, *p);
            }
        }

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
    GLFWwindow* window = glfwCreateWindow(360, 400, "LLMQuota", nullptr, nullptr);
    if (!window) {
        glfwTerminate();
        return fail("could not open a window (OpenGL 3 needed)");
    }
    set_window_icon(window);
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
    ImGuiContext* main_ctx = ImGui::GetCurrentContext();

    Overlay overlay;
    glfwWindowHint(GLFW_DECORATED, GLFW_FALSE);
    glfwWindowHint(GLFW_FLOATING, GLFW_TRUE);
    glfwWindowHint(GLFW_FOCUS_ON_SHOW, GLFW_FALSE);
    glfwWindowHint(GLFW_FOCUSED, GLFW_FALSE);
    glfwWindowHint(GLFW_VISIBLE, GLFW_FALSE);
    glfwWindowHint(GLFW_RESIZABLE, GLFW_FALSE);
    overlay.window = glfwCreateWindow(264, 300, "LLMQuota card", nullptr, window);
    if (overlay.window) {
#ifdef _WIN32
        // No taskbar button for the card.
        HWND hwnd = glfwGetWin32Window(overlay.window);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) | WS_EX_TOOLWINDOW) & ~WS_EX_APPWINDOW);
#endif
        overlay.ctx = ImGui::CreateContext(io.Fonts);
        ImGui::SetCurrentContext(overlay.ctx);
        ImGui::GetIO().IniFilename = nullptr;
        lq::ui::apply_style(false);
        glfwMakeContextCurrent(overlay.window);
        glfwSwapInterval(0);
        ImGui_ImplGlfw_InitForOpenGL(overlay.window, true);
        glfwSetCursorPosCallback(overlay.window, cursor_pos_callback);
        ImGui_ImplOpenGL3_Init(glsl);
        ImGui::SetCurrentContext(main_ctx);
        glfwMakeContextCurrent(window);
    }

    {
        lq::WorkerLink link;
        lq::WorkerConfig wc{*base.value, daemon, daemon_error, follow, [] { glfwPostEmptyEvent(); }, std::nullopt};
        // Start on the server the app will show: a remote one is never
        // served by starting (or polling) the daemon on this computer.
        if (prefs_path)
            if (auto t = lq::remote_target(lq::load_prefs(*prefs_path))) {
                wc.base = t->base;
                wc.key = t->key;
            }
        lq::Worker worker(std::move(wc), link);
        // Close this client cleanly when its server signals shutdown — the
        // local notice file wakes us, and the target's own /api/health proves
        // this client is attached to the server that is stopping (whatever
        // URL/hostname/IP it was reached under).
        auto close_requested = std::make_shared<std::atomic<bool>>(false);
        struct SharedTarget {
            std::mutex m;
            std::optional<lq::BaseUrl> base;
            std::optional<std::string> key;
        };
        auto shared_target = std::make_shared<SharedTarget>();
        auto watch_done = std::make_shared<std::atomic<bool>>(false);
        if (follow) {
            const auto notice_path = *follow / "shutdown-notice";
            std::thread([notice_path, close_requested, shared_target, watch_done]() {
                while (!watch_done->load()) {
                    std::this_thread::sleep_for(std::chrono::milliseconds(150));
                    std::ifstream in(notice_path);
                    if (!in) continue;
                    std::optional<lq::BaseUrl> base;
                    std::optional<std::string> key;
                    {
                        std::lock_guard<std::mutex> lock(shared_target->m);
                        base = shared_target->base;
                        key = shared_target->key;
                    }
                    if (base && lq::query_server_shutting_down(*base, key)) {
                        close_requested->store(true);
                        glfwPostEmptyEvent();
                    }
                    break;
                }
            }).detach();
        }
        lq::Controller controller(link, prefs_path);
        // A client-only install (no llmquotad beside it) lists only added servers.
        controller.init_servers(*base.value, daemon.has_value());
        controller.notifier = [](const std::string& text) { lq::notify(text); };
        // Back where the window was when it last closed (kept in this
        // computer's prefs), if that spot is still on a monitor.
        if (const auto& pos = controller.prefs().window_pos) {
            int count = 0;
            GLFWmonitor** monitors = glfwGetMonitors(&count);
            for (int i = 0; i < count; ++i) {
                int mx = 0, my = 0, mw = 0, mh = 0;
                glfwGetMonitorWorkarea(monitors[i], &mx, &my, &mw, &mh);
                if (pos->first >= mx - 40 && pos->first < mx + mw - 80 && pos->second >= my - 10 && pos->second < my + mh - 80) {
                    glfwSetWindowPos(window, pos->first, pos->second);
                    break;
                }
            }
        }
        lq::ui::App app(controller);
        g_main_frame = {window, main_ctx, &app};
        glfwSetWindowRefreshCallback(window, on_window_refresh);
        glfwSetFramebufferSizeCallback(window, on_framebuffer_resize);
        std::string title = "LLMQuota";
        int floating = -1;  // the GLFW_FLOATING value last set
        std::optional<bool> was_small;  // the view the window was last sized for
        int locked_h = -1;              // the small list's height, held fixed
        auto save_sizes = [&](bool small_now) {
            const float k = points_scale(window);
            int ww = 0, wh = 0;
            glfwGetWindowSize(window, &ww, &wh);
            const lq::UiPrefs& p = controller.prefs();
            if (small_now)
                controller.set_window_sizes(ww / k, p.cards_width, p.cards_height);
            else
                controller.set_window_sizes(p.list_width, ww / k, wh / k);
        };

        while (!glfwWindowShouldClose(window) && !close_requested->load()) {
            {
                std::lock_guard<std::mutex> lock(shared_target->m);
                shared_target->base = controller.target_base();
                shared_target->key = controller.target_key();
            }
            // Always on top: on in the small list by default (Settings).
            if (const int want = controller.prefs().on_top_now() ? 1 : 0; want != floating) {
                glfwSetWindowAttrib(window, GLFW_FLOATING, want ? GLFW_TRUE : GLFW_FALSE);
                floating = want;
            }
            // The title names the server on screen.
            if (std::string want = app.window_title(); want != title) {
                glfwSetWindowTitle(window, want.c_str());
                title = std::move(want);
            }
            // Sleep until input, a worker event or the next timed redraw.
            glfwWaitEventsTimeout(lq::ui::take_frame_request(0.5));
            g_drawing_main = true;
            draw_main_frame();
            g_drawing_main = false;

            // The small list takes its list's height; each view keeps its own size.
            {
                const float k = points_scale(window);
                const bool small = app.small();
                int ww = 0, wh = 0;
                glfwGetWindowSize(window, &ww, &wh);
                if (small != was_small) {
                    if (was_small) save_sizes(*was_small);
                    const lq::UiPrefs& p = controller.prefs();
                    glfwSetWindowSizeLimits(window, GLFW_DONT_CARE, GLFW_DONT_CARE, GLFW_DONT_CARE, GLFW_DONT_CARE);
                    if (small) {
                        ww = static_cast<int>(std::lround((p.list_width > 0 ? p.list_width : 360.0f) * k));
                    } else {
                        ww = static_cast<int>(std::lround((p.cards_width > 0 ? p.cards_width : 900.0f) * k));
                        wh = static_cast<int>(std::lround((p.cards_height > 0 ? p.cards_height : 680.0f) * k));
                        glfwSetWindowSizeLimits(window, static_cast<int>(300 * k), static_cast<int>(200 * k), GLFW_DONT_CARE, GLFW_DONT_CARE);
                        glfwSetWindowSize(window, ww, wh);
                    }
                    locked_h = -1;
                    was_small = small;
                }
                if (small) {
                    const int h = static_cast<int>(std::ceil(app.wanted_height() * k));
                    if (h > 0 && h != locked_h) {
                        glfwSetWindowSizeLimits(window, static_cast<int>(240 * k), h, GLFW_DONT_CARE, h);
                        glfwSetWindowSize(window, ww, h);
                        locked_h = h;
                        lq::ui::request_frame_after(0.0);
                    }
                }
            }

            // The hover card, in its own window beside the main one.
            if (overlay.ctx && app.small() && app.overlay()) {
                const lq::ui::OverlayRequest req = *app.overlay();
                const float k = points_scale(window);
                int wx = 0, wy = 0, ww = 0, wh = 0, fl = 0, ft = 0, fr = 0, fb = 0;
                glfwGetWindowPos(window, &wx, &wy);
                glfwGetWindowSize(window, &ww, &wh);
                glfwGetWindowFrameSize(window, &fl, &ft, &fr, &fb);
                const int ow = static_cast<int>(std::ceil(req.size.x * k)), oh = static_cast<int>(std::ceil(req.size.y * k));
                const WorkArea wa = work_area_at(wx + ww / 2, wy + wh / 2);
                int ox = wx + ww + fr + 4;
                if (ox + ow > wa.x + wa.w) ox = wx - fl - 4 - ow;
                ox = std::clamp(ox, wa.x, std::max(wa.x, wa.x + wa.w - ow));
                int oy = wy + static_cast<int>(std::lround((req.anchor_y - 8.0f) * k));
                oy = std::clamp(oy, wa.y, std::max(wa.y, wa.y + wa.h - oh));
                if (ow != overlay.w || oh != overlay.h) glfwSetWindowSize(overlay.window, ow, oh);
                if (ox != overlay.x || oy != overlay.y) glfwSetWindowPos(overlay.window, ox, oy);
                overlay.x = ox, overlay.y = oy, overlay.w = ow, overlay.h = oh;
                if (!overlay.shown) {
                    glfwShowWindow(overlay.window);
                    overlay.shown = true;
                }
                ImGui::SetCurrentContext(overlay.ctx);
                glfwMakeContextCurrent(overlay.window);
                lq::ui::apply_style(lq::ui::light_theme());
                ImGui_ImplOpenGL3_NewFrame();
                ImGui_ImplGlfw_NewFrame();
                apply_points_scale(overlay.window);
                ImGui::NewFrame();
                app.draw_overlay();
                const bool menu_open = ImGui::IsPopupOpen("", ImGuiPopupFlags_AnyPopupId | ImGuiPopupFlags_AnyPopupLevel);
                const ImGuiIO& oio = ImGui::GetIO();
                const bool busy = ImGui::IsAnyItemActive() || oio.MouseDelta.x != 0.0f || oio.MouseDelta.y != 0.0f ||
                                  oio.InputQueueCharacters.Size > 0;
                render_frame(overlay.window);
                const bool hovered = glfwGetWindowAttrib(overlay.window, GLFW_HOVERED) == GLFW_TRUE;
                ImGui::SetCurrentContext(main_ctx);
                glfwMakeContextCurrent(window);
                app.set_overlay_state(hovered, menu_open);
                if (busy) lq::ui::request_frame_after(0.0);
            } else if (overlay.shown) {
                glfwHideWindow(overlay.window);
                overlay.shown = false;
                app.set_overlay_state(false, false);
            }
            // Input often needs a second frame to settle (hover, popups).
            if (ImGui::IsAnyItemActive() || io.MouseDelta.x != 0.0f || io.MouseDelta.y != 0.0f || io.InputQueueCharacters.Size > 0)
                lq::ui::request_frame_after(0.0);
        }
        glfwSetWindowRefreshCallback(window, nullptr);
        g_main_frame = {};
        if (was_small) save_sizes(*was_small);
        {
            int wx = 0, wy = 0;
            glfwGetWindowPos(window, &wx, &wy);
            controller.set_window_pos(wx, wy);
        }
        watch_done->store(true);
        glfwHideWindow(window);
        worker.stop(std::chrono::seconds(2));
    }

    if (overlay.ctx) {
        ImGui::SetCurrentContext(overlay.ctx);
        glfwMakeContextCurrent(overlay.window);
        ImGui_ImplOpenGL3_Shutdown();
        ImGui_ImplGlfw_Shutdown();
        ImGui::DestroyContext(overlay.ctx);
        glfwDestroyWindow(overlay.window);
        ImGui::SetCurrentContext(main_ctx);
        glfwMakeContextCurrent(window);
    }
    ImGui_ImplOpenGL3_Shutdown();
    ImGui_ImplGlfw_Shutdown();
    ImGui::DestroyContext();
    glfwDestroyWindow(window);
    glfwTerminate();
    return 0;
}
