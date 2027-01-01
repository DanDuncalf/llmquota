// The toolbar's Settings menu (order, hide unavailable, theme, global
// refresh/graph/alert defaults, reload) and the per-card ☰ pane (name,
// per-card overrides with Custom values, refresh now, hide).
#pragma once

#include <optional>
#include <string>
#include <string_view>
#include <variant>
#include <vector>

#include "core/client.hpp"
#include "core/controller.hpp"
#include "core/model.hpp"
#include "ui/theme.hpp"

namespace lq::ui {

// The local (per-client) choices the Settings menu shows.
struct LocalSettings {
    bool hide_unavailable = false;
    std::string card_style;  // the full cards: "bars" or "dials"
    std::string theme;
    std::string on_top;  // "list", "always" or "off"
    std::vector<std::string> footer;  // version, data source, fetch age
    std::vector<ServerRow> servers;   // SERVERS: this computer, then each added server
    const Json* access = nullptr;     // this machine's GET /api/access, while it is on screen
    std::string server_name;          // the server on screen, by its name in the server list
    bool read_only = false;           // added with its read-only link: its settings show but can't change
};
// Under a read-only link, why the server's settings are greyed out.
inline constexpr const char* kReadOnlyNote =
    "Read-only link: these are the server's and can't change here. Add its admin link to change them.";
namespace act {
struct HideUnavailable {
    bool hide;
};
struct Theme {
    std::string theme;
};
struct CardStyle {
    std::string style;  // "bars" or "dials"
};
struct GraphView {
    std::int64_t seconds;  // this window's default graph range
};
struct CardView {
    std::string provider;
    std::optional<std::int64_t> seconds;  // this window's graph range for the card; nullopt = its default
};
struct OnTop {
    std::string on_top;
};
struct Reload {};
struct SwitchServer {
    std::string id;  // "" for this computer
};
struct AddServer {};
struct EditServer {
    std::string id;
};
struct RemoveServer {
    std::string id;
};
struct CopyServerLink {
    std::string id;
};
struct CopyText {
    std::string text;
};
struct ToggleShowLinks {};
struct OpenServers {};       // the Servers dialog
struct OpenRemoteAccess {};  // the Remote access dialog
struct SetTls {
    bool on;
};
struct SetLan {
    bool on;
};
struct ResetKey {
    std::string role;  // "read" or "admin"
};
}  // namespace act
using SettingsAction =
    std::variant<Command, act::HideUnavailable, act::CardStyle, act::GraphView, act::Theme, act::OnTop, act::Reload, act::SwitchServer,
                 act::AddServer, act::EditServer, act::RemoveServer, act::CopyServerLink, act::CopyText,
                 act::ToggleShowLinks, act::OpenServers, act::OpenRemoteAccess, act::SetLan, act::SetTls, act::ResetKey>;

// The dot beside a server: green connected, amber connecting, red key problem, grey idle.
Color server_dot(ServerRow::State s);

// Panes open at full height and the window grows to fit them (the small list,
// the hover card's own window).
void set_popups_grow_window(bool grow);
struct SortControlResult {
    std::optional<SortMode> mode;
    bool toggle_reversed = false;
};
float sort_controls_width(SortMode mode, bool reversed, bool compact);
SortControlResult sort_controls(SortMode mode, bool reversed, bool has_custom_order, bool compact);

std::optional<SettingsAction> settings_menu(const PulseSettingsView& pulse, bool busy, const LocalSettings& local);
// The bodies of the Servers and Remote access dialogs, `width` points wide.
std::optional<SettingsAction> servers_list(const std::vector<ServerRow>& rows, float width);
std::optional<SettingsAction> remote_access_body(const Json& access, bool show, float width);
// The panes' font and colors for a dialog (pair them).
void push_dialog_style();
void pop_dialog_style();
// The card's ☰ pane: the account's name (alias), Refresh rate, Graph view
// and Alert at drop-down lists (Default, presets, Custom with limits) and the
// card actions. Picks apply at once and leave the pane open. Graph view is
// this window's; the rest is the server's, greyed out under a read-only link.
using CardMenuAction = std::variant<Command, act::CardView>;
std::optional<CardMenuAction> card_menu(std::string_view provider, const std::optional<std::string>& account,
                                        const CardSpec* card, const PulseSettingsView& pulse, bool busy, bool read_only);

}  // namespace lq::ui
