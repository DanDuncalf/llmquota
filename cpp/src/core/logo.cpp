#include "core/logo.hpp"

#include <algorithm>
#include <cmath>

namespace lq {

LogoMotion LogoAnimator::update(bool hovered, double now) {
    if (hovered) {
        if (!hover_since_) hover_since_ = now;
        left_at_.reset();
        const double p = std::clamp((now - *hover_since_) / kLogoUntangleSeconds, 0.0, 1.0);
        const float e = static_cast<float>(1.0 - std::pow(1.0 - p, 3.0));
        last_ = {1.0f - e, e, p < 1.0};
    } else {
        if (hover_since_) {
            hover_since_.reset();
            left_at_ = now;
            wave_at_leave_ = last_.wave;
        }
        const double q = left_at_ ? std::clamp((now - *left_at_) / kLogoFlattenSeconds, 0.0, 1.0) : 1.0;
        last_ = {0.0f, wave_at_leave_ * static_cast<float>(1.0 - q), q < 1.0};
    }
    return last_;
}

namespace {
LogoPoint cubic(LogoPoint a, LogoPoint b, LogoPoint c, LogoPoint d, float t) {
    const float u = 1.0f - t;
    const float w0 = u * u * u, w1 = 3 * u * u * t, w2 = 3 * u * t * t, w3 = t * t * t;
    return {w0 * a.first + w1 * b.first + w2 * c.first + w3 * d.first,
            w0 * a.second + w1 * b.second + w2 * c.second + w3 * d.second};
}
}  // namespace

LogoPaths logo_paths(float loop, float wave) {
    constexpr float kTau = 6.2831853f;
    LogoPaths p;
    // The curve: M3 7 c5 0 6 10 11 10 3 0 4-3 7-3, with a loop wound into
    // its low middle while knotted, around the line.
    constexpr int n = 96;
    for (int i = 0; i <= n; ++i) {
        const float s = static_cast<float>(i) / n;
        LogoPoint q = s < 0.6f ? cubic({3, 7}, {8, 7}, {9, 17}, {14, 17}, s / 0.6f)
                               : cubic({14, 17}, {17, 17}, {18, 14}, {21, 14}, (s - 0.6f) / 0.4f);
        if (loop > 0.0f && s > 0.43f && s < 0.67f) {
            const float w = (s - 0.43f) / 0.24f;
            const float r = 3.4f * loop;
            q.first -= r * std::sin(kTau * w);
            q.second -= r * (1.0f - std::cos(kTau * w));
        }
        p.curve.push_back(q);
    }
    // The line: y = 12, waved one full period across.
    constexpr int m = 24;
    for (int i = 0; i <= m; ++i) {
        const float x = 3.0f + 18.0f * static_cast<float>(i) / m;
        p.line.emplace_back(x, 12.0f - 1.4f * wave * std::sin(kTau * (x - 3.0f) / 18.0f));
    }
    return p;
}

}  // namespace lq
