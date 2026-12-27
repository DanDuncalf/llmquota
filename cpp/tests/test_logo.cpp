#include <doctest.h>

#include <algorithm>

#include "core/logo.hpp"

using namespace lq;

TEST_CASE("logo: hover knots the thread then untangles it; leaving flattens the wave") {
    LogoAnimator a;
    LogoMotion m = a.update(false, 0.0);
    CHECK(m.loop == 0.0f);
    CHECK(m.wave == 0.0f);
    CHECK_FALSE(m.animating);
    m = a.update(true, 1.0);
    CHECK(m.loop == doctest::Approx(1.0f));
    CHECK(m.animating);
    m = a.update(true, 1.01 + kLogoUntangleSeconds);
    CHECK(m.loop == doctest::Approx(0.0f));
    CHECK(m.wave == doctest::Approx(1.0f));
    CHECK_FALSE(m.animating);
    m = a.update(false, 3.0);
    CHECK(m.wave == doctest::Approx(1.0f));
    CHECK(m.animating);
    m = a.update(false, 3.01 + kLogoFlattenSeconds);
    CHECK(m.wave == doctest::Approx(0.0f));
    CHECK_FALSE(m.animating);
}

TEST_CASE("logo: at rest the paths are the plain mark") {
    const LogoPaths p = logo_paths(0.0f, 0.0f);
    CHECK(p.curve.front().first == doctest::Approx(3.0f));
    CHECK(p.curve.front().second == doctest::Approx(7.0f));
    CHECK(p.curve.back().first == doctest::Approx(21.0f));
    CHECK(p.curve.back().second == doctest::Approx(14.0f));
    for (const auto& [x, y] : p.line) CHECK(y == doctest::Approx(12.0f));
    // Knotted: the middle of the curve swings back left of where it started.
    const LogoPaths k = logo_paths(1.0f, 0.0f);
    float min_x = 99.0f;
    for (std::size_t i = k.curve.size() / 3; i < k.curve.size() * 2 / 3; ++i) min_x = std::min(min_x, k.curve[i].first);
    CHECK(min_x < 9.0f);
}
