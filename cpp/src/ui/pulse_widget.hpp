// The token-rate sparkline in a card header and its hover chart.
#pragma once

#include <map>
#include <string>

#include "core/pulse.hpp"

namespace lq::ui {

void draw_sparkline(const PulseView& view, const std::string& refresh_note,
                    const std::map<std::string, std::string>& labels);

}  // namespace lq::ui
