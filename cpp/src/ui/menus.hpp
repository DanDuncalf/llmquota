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
#include "core/model.hpp"

namespace lq::ui {

// The local (per-client) choices the Settings menu shows.
struct LocalSettings {
    std::string sort_mode;
    bool has_custom_order = false;
    bool hide_unavailable = false;
    std::string theme;
    std::string on_top;  // "list", "always" or "off"
    std::vector<std::string> footer;  // version, data source, fetch age
};
namespace act {
struct Sort {
    std::string mode;
};
struct HideUnavailable {
    bool hide;
};
struct Theme {
    std::string theme;
};
struct OnTop {
    std::string on_top;
};
struct Reload {};
}  // namespace act
using SettingsAction = std::variant<Command, act::Sort, act::HideUnavailable, act::Theme, act::OnTop, act::Reload>;

// Panes open at full height and the window grows to fit them (the small list,
// the hover card's own window).
void set_popups_grow_window(bool grow);
std::optional<SettingsAction> settings_menu(const PulseSettingsView& pulse, bool busy, const LocalSettings& local);
// The card's ☰ pane: the account's name (alias), Refresh rate, Graph view
// and Alert at drop-down lists (Default, presets, Custom with limits) and the
// card actions. Picks apply at once and leave the pane open.
std::optional<Command> card_menu(std::string_view provider, const std::optional<std::string>& account,
                                 const CardSpec* card, const PulseSettingsView& pulse, bool busy);

}  // namespace lq::ui
