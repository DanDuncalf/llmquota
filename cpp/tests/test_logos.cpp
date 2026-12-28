#include <doctest.h>

#include "core/logos.hpp"

using namespace lq;

TEST_CASE("logos: a 1x1 PNG decodes to RGBA, anything else does not") {
    // 1x1 opaque red PNG.
    static const unsigned char png[] = {
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
        0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49,
        0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0,
        0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82};
    const auto logo = decode_png(std::string_view(reinterpret_cast<const char*>(png), sizeof png));
    REQUIRE(logo);
    CHECK(logo->width == 1);
    CHECK(logo->height == 1);
    CHECK(logo->rgba == std::vector<std::uint8_t>{255, 0, 0, 255});
    CHECK_FALSE(decode_png("not a png at all"));
}

#include "window_icon_png.hpp"

TEST_CASE("the window icons decode at their sizes") {
    const auto small = lq::decode_png(std::string_view(reinterpret_cast<const char*>(kCppIcon32), sizeof kCppIcon32));
    const auto large = lq::decode_png(std::string_view(reinterpret_cast<const char*>(kCppIcon128), sizeof kCppIcon128));
    REQUIRE(small);
    REQUIRE(large);
    CHECK((small->width == 32 && small->height == 32));
    CHECK((large->width == 128 && large->height == 128));
}
