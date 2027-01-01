// The cards view's Dials style (Settings -> Card style): one gauge per
// percent window, as in docs/dashboard.md#dials. egui (rust/egui/src/model.rs
// `dial`) and the web page use the same numbers.
#pragma once

#include <algorithm>
#include <cstddef>
#include <cmath>

namespace lq::dial {

inline constexpr float kSize = 104.0f;      // the gauge's box (points)
inline constexpr float kCellW = 116.0f;     // one dial's cell in the card
inline constexpr float kTitleH = 18.0f;     // the window's name above the box
inline constexpr float kCellH = kTitleH + kSize + 4.0f;
inline constexpr float kResetDy = 44.0f;    // the reset line, below the centre, in the arc's opening
inline constexpr float kRadius = 40.0f;     // the arc's centre line
inline constexpr float kStroke = 8.0f;      // the arc's width
inline constexpr float kTickIn = 47.0f;     // the tick ring just outside the arc
inline constexpr float kTickOut = 51.0f;
inline constexpr std::size_t kTicks = 46;
// The alert mark runs like a speedometer needle from just outside the arc in
// towards the centre, under the digits.
inline constexpr float kMarkIn = 14.0f;
// The arc opens at the bottom: from the lower left, clockwise round the top,
// to the lower right (degrees, 0 = right, clockwise on screen).
inline constexpr float kStartDeg = 135.0f;
inline constexpr float kSweepDeg = 270.0f;

// Percent used, 0 to 100: what the dial fills and shows, like the bars.
inline double used_pct(double used_pct) { return std::clamp(used_pct, 0.0, 100.0); }
// The angle (degrees) at a fraction of the arc, 0 to 1.
inline float angle_at(double frac) { return kStartDeg + kSweepDeg * static_cast<float>(std::clamp(frac, 0.0, 1.0)); }
// Dials that fit side by side in a card body `body_w` wide (at least 1).
inline std::size_t columns(float body_w) { return std::max<std::size_t>(1, static_cast<std::size_t>(body_w / kCellW)); }

// In the Dials style the cards view's cards are 30% wider than the bar cards'
// 210 minimum, so two dials sit side by side; kGap between cards.
inline constexpr float kCardMinW = 273.0f;
inline constexpr float kGap = 12.0f;
// Dial cards that fit across `avail_w` (at least 1).
inline std::size_t card_columns(float avail_w) {
    if (!std::isfinite(avail_w) || avail_w <= 0.0f) return 1;
    return static_cast<std::size_t>(std::max(1.0f, std::floor((avail_w + kGap) / (kCardMinW + kGap))));
}

}  // namespace lq::dial
