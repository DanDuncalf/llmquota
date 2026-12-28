// The LLMQuota wave mark and its hover animation, as on threadbull.com: on
// hover the thread starts knotted in a loop around the line and untangles,
// and the straight line turns into a gentle wave; on leave the wave flattens.
#pragma once

#include <optional>
#include <utility>
#include <vector>

namespace lq {

struct LogoMotion {
    float loop = 0.0f;  // 1 = fully knotted, 0 = the plain curve
    float wave = 0.0f;  // 1 = the line fully waved, 0 = straight
    bool animating = false;
};

// Tracks the pointer over the mark; times in seconds.
class LogoAnimator {
public:
    LogoMotion update(bool hovered, double now);

private:
    std::optional<double> hover_since_, left_at_;
    float wave_at_leave_ = 0.0f;
    LogoMotion last_;
};

using LogoPoint = std::pair<float, float>;
struct LogoPaths {
    std::vector<LogoPoint> curve, line;  // in the mark's 24x24 box
};
LogoPaths logo_paths(float loop, float wave);

inline constexpr double kLogoUntangleSeconds = 0.9;
inline constexpr double kLogoFlattenSeconds = 0.35;

}  // namespace lq
