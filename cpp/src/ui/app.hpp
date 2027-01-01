// The dashboard window: the toolbar, the compact list (the full card on
// hover), the grid of narrow cards and the Cards registry view.
#pragma once

#include <future>
#include <map>
#include <memory>
#include <array>
#include <optional>
#include <string>
#include <utility>

#include <imgui.h>
#include <imgui_internal.h>

#include "core/controller.hpp"
#include "core/logo.hpp"
#include "core/logos.hpp"
#include "core/servers.hpp"
#include "ui/menus.hpp"

namespace lq::ui {

// Where the hover card goes: beside the row when it fits, else under (or
// over) it, inside the screen.
ImVec2 hover_card_pos(ImRect anchor, ImVec2 size, ImRect screen);

// The hover card's own window, beside the main one: what main asks for.
struct OverlayRequest {
    float anchor_y = 0.0f;  // the row's top, in main-window points
    ImVec2 size;            // the overlay's size in points (the card, and any pane it opened)
};

class App {
public:
    explicit App(Controller& controller) : c_(controller) {}
    void draw();  // one frame, filling the main viewport
    // "LLMQuota", or "LLMQuota · Office" while a remote server is on screen.
    std::string window_title() const;

    // The small list: the window takes the list's height.
    bool small() const { return c_.view == View::Dashboard && c_.prefs().list_layout(); }
    // Height in points the main window's content wants (incl. any open pane).
    float wanted_height() const { return wanted_height_; }
    // The hover card, drawn in its own window (an ImGui context of its own).
    const std::optional<OverlayRequest>& overlay() const { return overlay_; }
    void set_overlay_state(bool hovered, bool menu_open) { overlay_hovered_ = hovered, overlay_menu_open_ = menu_open; }
    void draw_overlay();  // one frame of the hover card, filling the current viewport

private:
    void apply_theme();
    void header(float content_w);
    void feedback(float content_w);
    void empty_state(float content_w);
    void compact_list(float content_w);
    void card_grid(float content_w);
    void cards_view(float content_w);
    ImTextureData* logo_texture(const std::string& card_id);
    // Several servers (servers_ui.cpp).
    void server_action(SettingsAction a);
    // A pick in a card's ☰ pane: a server change, or this window's graph range.
    void card_menu_action(CardMenuAction a);
    void server_banner(float content_w);
    float switcher(ImVec2 pos);  // beside the title, with 2+ servers; returns its width
    void notice_bar();
    std::string notice_seen_;
    double notice_since_ = 0.0;
    float notice_bar_h_ = 0.0f;
    void dialogs();
    void dialogs_inner();
    void provider_picker();
    void seed_picker_selection(bool onboarding);

    // The Add or Edit server dialog.
    struct ServerDialog {
        std::optional<std::string> editing;  // the server's id, or nothing to add one
        std::string alias, link;
        std::optional<std::future<LinkCheck>> pending;
        std::optional<LinkCheck> result;
        bool opened = false;
    };
    struct Confirm {
        std::string title, body, yes;
        enum class Kind { ResetKey, RemoveServer, SetTls } kind = Kind::RemoveServer;  // on `arg`
        std::string arg;
        bool opened = false;
    };

    Controller& c_;
    std::map<std::string, LogoFetcher> logos_;  // by server id ("" for this computer)
    std::optional<ServerDialog> dialog_;
    std::optional<Confirm> confirm_;
    bool show_links_ = false;
    // Cards view filter pill + Provider Picker modal (local owner only).
    enum class CardsPill { All, Shown, Detected, HasScraper, NoScraper } card_pill_ = CardsPill::All;
    bool picker_open_ = false;
    bool picker_onboarding_ = false;
    bool picker_opened_modal_ = false;
    bool picker_show_templates_ = false;
    bool picker_waiting_close_ = false;
    std::string picker_filter_;
    std::set<std::string> picker_selected_;
    // The Servers or Remote access dialog from Settings. It steps aside while
    // an Add, Edit or confirm box it opened is up, then comes back.
    enum class SidePanel { None, Servers, RemoteAccess } panel_ = SidePanel::None;
    bool panel_opened_ = false;
    // The port dialog's box and whether its popup is open.
    std::array<char, 8> port_text_{};
    bool port_opened_ = false;
    std::map<std::string, std::unique_ptr<ImTextureData>> logo_tex_;
    std::map<std::string, float> natural_heights_;  // card key -> height its content wants
    std::map<std::string, ImRect> card_rects_;      // last frame, for the drop target
    std::optional<std::string> drag_key_;           // card currently being dragged (for grab offset)
    ImVec2 drag_offset_{0.0f, 0.0f};                // cursor offset from card top-left when drag started
    // The compact-list row whose full card shows, and the row's rect.
    std::optional<std::pair<std::string, ImRect>> hover_;
    std::optional<double> hover_left_at_;
    std::optional<OverlayRequest> overlay_;
    bool overlay_hovered_ = false, overlay_menu_open_ = false;
    ImVec2 overlay_extent_;  // last overlay frame: the card plus any pane, in points
    float wanted_height_ = 0.0f;
    LogoAnimator logo_anim_;     // the title mark's hover animation
    std::optional<bool> light_;  // the theme last applied
    bool system_light_ = false;
    double system_checked_at_ = -1.0;
};

}  // namespace lq::ui
