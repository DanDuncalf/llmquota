// The ☰ menus: global refresh/graph/alert defaults in the header, and the
// per-card menu (refresh now, hide, per-card overrides).
#pragma once

#include <optional>
#include <string_view>

#include "core/client.hpp"
#include "core/model.hpp"

namespace lq::ui {

std::optional<Command> global_menu(const PulseSettingsView& pulse, bool busy);
std::optional<Command> card_menu(std::string_view provider, const CardSpec* card, const PulseSettingsView& pulse,
                                 bool busy);

}  // namespace lq::ui
