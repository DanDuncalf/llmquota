#include <doctest.h>

#include <string>
#include <vector>

#include <imgui.h>
#include <imgui_internal.h>

#include "ui/fonts.hpp"
#include "ui/menus.hpp"

using namespace lq;
using namespace lq::ui;

namespace {

struct ImGuiHarness {
    ImGuiContext* ctx = nullptr;
    std::vector<std::string> errors;

    ImGuiHarness(float w = 360.0f, float h = 320.0f) {
        ctx = ImGui::CreateContext();
        ImGui::SetCurrentContext(ctx);
        ImGuiIO& io = ImGui::GetIO();
        io.DisplaySize = ImVec2(w, h);
        io.DeltaTime = 1.0f / 60.0f;
        io.IniFilename = nullptr;
        io.BackendFlags |= ImGuiBackendFlags_RendererHasTextures;
        io.ConfigErrorRecovery = true;
        io.ConfigErrorRecoveryEnableAssert = false;
        io.ConfigErrorRecoveryEnableDebugLog = false;
        io.ConfigErrorRecoveryEnableTooltip = false;

        GImGui->ErrorCallbackUserData = this;
        GImGui->ErrorCallback = [](ImGuiContext*, void* user_data, const char* msg) {
            auto* self = static_cast<ImGuiHarness*>(user_data);
            self->errors.emplace_back(msg ? msg : "unknown ImGui error");
        };

        load_fonts();
        set_popups_grow_window(true);
    }

    ~ImGuiHarness() {
        if (ctx) ImGui::DestroyContext(ctx);
    }

    ImGuiHarness(const ImGuiHarness&) = delete;
    ImGuiHarness& operator=(const ImGuiHarness&) = delete;

    template <class Fn>
    void run_frame(Fn&& fn) {
        ImGuiIO& io = ImGui::GetIO();
        ImGui::NewFrame();
        ImGui::SetNextWindowPos(ImVec2(0.0f, 0.0f));
        ImGui::SetNextWindowSize(io.DisplaySize);
        ImGui::Begin("##test_root", nullptr,
                     ImGuiWindowFlags_NoDecoration | ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoSavedSettings);

        const int colors_before = GImGui->ColorStack.Size;
        const int vars_before = GImGui->StyleVarStack.Size;
        const int fonts_before = GImGui->FontStack.Size;
        const int groups_before = GImGui->GroupStack.Size;

        fn();

        CHECK(GImGui->ColorStack.Size == colors_before);
        CHECK(GImGui->StyleVarStack.Size == vars_before);
        CHECK(GImGui->FontStack.Size == fonts_before);
        CHECK(GImGui->GroupStack.Size == groups_before);

        ImGui::End();
        ImGui::Render();
    }

    void move_mouse(ImVec2 pos) {
        ImGui::GetIO().AddMousePosEvent(pos.x, pos.y);
    }

    void click_at(ImVec2 pos) {
        ImGuiIO& io = ImGui::GetIO();
        io.AddMousePosEvent(pos.x, pos.y);
        io.AddMouseButtonEvent(0, true);
    }

    void release() {
        ImGui::GetIO().AddMouseButtonEvent(0, false);
    }
};

}  // namespace

TEST_CASE("menus: sort_controls popup opens, selects mode, reverses, and leaves zero ImGui errors") {
    ImGuiHarness h(360.0f, 320.0f);
    const ImVec2 origin(120.0f, 12.0f);
    const float total_w = sort_controls_width(SortMode::Alpha, false, true);
    const ImVec2 mode_pt(origin.x + 16.0f, origin.y + 14.0f);
    const ImVec2 reverse_pt(origin.x + total_w - 14.0f, origin.y + 14.0f);

    SortControlResult last;
    auto draw = [&](SortMode mode = SortMode::Alpha, bool reversed = false) {
        ImGui::SetCursorScreenPos(origin);
        last = sort_controls(mode, reversed, true, true);
    };

    // Frame 1: initial layout.
    h.run_frame([&] { draw(); });
    CHECK(h.errors.empty());
    CHECK(GImGui->OpenPopupStack.Size == 0);

    // Frames 2-3: click the Sort mode button to open sort_popup.
    h.click_at(mode_pt);
    h.run_frame([&] { draw(); });
    h.release();
    h.run_frame([&] { draw(); });
    CHECK(h.errors.empty());
    REQUIRE(GImGui->OpenPopupStack.Size > 0);

    // Frame 4: hover over the open popup items (inline details footer shown inside 224px popup).
    ImRect popup_rect;
    h.run_frame([&] {
        draw();
        if (ImGuiWindow* pw = GImGui->OpenPopupStack[0].Window) {
            popup_rect = pw->Rect();
        }
    });
    CHECK(popup_rect.GetWidth() >= 220.0f);
    CHECK(popup_rect.GetHeight() >= 150.0f);
    const ImVec2 second_item(popup_rect.GetCenter().x, popup_rect.Min.y + 34.0f);
    h.move_mouse(second_item);
    h.run_frame([&] { draw(); });
    CHECK(h.errors.empty());

    // Frames 5-6: click the second item ("Availability") to select it and close popup.
    std::optional<SortMode> picked;
    h.click_at(second_item);
    h.run_frame([&] {
        draw();
        if (last.mode) picked = last.mode;
    });
    h.release();
    h.run_frame([&] {
        draw();
        if (last.mode) picked = last.mode;
    });
    CHECK(picked == std::optional<SortMode>(SortMode::Availability));
    CHECK(GImGui->OpenPopupStack.Size == 0);
    CHECK(h.errors.empty());

    // Frames 7-8: click the dual-arrow reverse button.
    h.click_at(reverse_pt);
    h.run_frame([&] { draw(); });
    h.release();
    h.run_frame([&] { draw(); });
    CHECK(last.toggle_reversed);
    CHECK(h.errors.empty());
}

TEST_CASE("menus: settings_menu and card_menu open with zero ImGui errors") {
    ImGuiHarness h(360.0f, 320.0f);
    PulseSettingsView pulse;
    LocalSettings local;
    local.theme = "dark";
    local.on_top = "list";
    CardSpec card;
    card.id = "claude";
    card.label = "Claude";

    // Open settings_menu.
    const ImVec2 settings_origin(318.0f, 12.0f);
    const ImVec2 settings_pt(settings_origin.x + 15.0f, settings_origin.y + 14.0f);
    auto draw_settings = [&] {
        ImGui::SetCursorScreenPos(settings_origin);
        (void)settings_menu(pulse, false, local);
    };
    h.run_frame(draw_settings);
    h.click_at(settings_pt);
    h.run_frame(draw_settings);
    h.release();
    h.run_frame(draw_settings);
    CHECK(GImGui->OpenPopupStack.Size > 0);
    CHECK(h.errors.empty());
    h.run_frame(draw_settings);
    CHECK(h.errors.empty());

    // Fresh context to open card_menu cleanly.
    ImGuiHarness h2(360.0f, 320.0f);
    const ImVec2 card_origin(300.0f, 12.0f);
    const ImVec2 card_pt(card_origin.x + 12.0f, card_origin.y + 11.0f);
    auto draw_card = [&] {
        ImGui::SetCursorScreenPos(card_origin);
        (void)card_menu("claude", std::nullopt, &card, pulse, false);
    };
    h2.run_frame(draw_card);
    h2.click_at(card_pt);
    h2.run_frame(draw_card);
    h2.release();
    h2.run_frame(draw_card);
    CHECK(GImGui->OpenPopupStack.Size > 0);
    CHECK(h2.errors.empty());
    h2.run_frame(draw_card);
    CHECK(h2.errors.empty());
}
