// The cards view's Dials style (Settings -> Card style): one gauge per
// percent window, as in docs/dashboard.md#dials. egui (rust/egui/src/model.rs
// `dial`) and the web page use the same numbers.
#pragma once

#include <algorithm>
#include <cstddef>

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
// The arc opens at the bottom: from the lower left, clockwise round the top,
// to the lower right (degrees, 0 = right, clockwise on screen).
inline constexpr float kStartDeg = 135.0f;
inline constexpr float kSweepDeg = 270.0f;

// Percent left, 0 to 100, from percent used.
inline double left_pct(double used_pct) { return std::clamp(100.0 - used_pct, 0.0, 100.0); }
// The angle (degrees) at a fraction of the arc, 0 to 1.
inline float angle_at(double frac) { return kStartDeg + kSweepDeg * static_cast<float>(std::clamp(frac, 0.0, 1.0)); }
// Dials that fit side by side in a card body `body_w` wide (at least 1).
inline std::size_t columns(float body_w) { return std::max<std::size_t>(1, static_cast<std::size_t>(body_w / kCellW)); }

}  // namespace lq::dial
