// Colours and ImGui style for the dashboard (the web UI's palette). Every
// colour is written as its dark-theme Tailwind shade; in the light theme
// u32()/vec4() swap it for the mirror shade (100 <-> 900, 300 <-> 700), the
// rule tailwind.config.js applies to the web page.
#pragma once

#include <cstdint>

#include <imgui.h>

#include "core/model.hpp"

namespace lq::ui {

// Opaque colours; alpha comes from the current ImGui style (dragged cards fade).
struct Color {
    std::uint8_t r, g, b, a = 255;
    constexpr Color with_alpha(std::uint8_t alpha) const { return {r, g, b, alpha}; }
    ImU32 u32() const;  // applies ImGui::GetStyle().Alpha
    ImVec4 vec4() const;
};

constexpr Color hex(std::uint32_t h, std::uint8_t a = 255) {
    return {static_cast<std::uint8_t>(h >> 16), static_cast<std::uint8_t>(h >> 8), static_cast<std::uint8_t>(h), a};
}
constexpr Color from(Rgb c, std::uint8_t a = 255) { return {c[0], c[1], c[2], a}; }
constexpr Color from(Rgba c) { return {c[0], c[1], c[2], c[3]}; }
Color scale(Rgb c, float factor);
Color lerp(Color a, Color b, float t);
Color brighten(Color c, float factor);

namespace col {
inline constexpr Color surface950 = hex(0x0E1013);
inline constexpr Color surface900 = hex(0x0A0C0E);
inline constexpr Color surface850 = hex(0x15181D);
inline constexpr Color surface800 = hex(0x1B1F25);
inline constexpr Color surface700 = hex(0x23272E);
inline constexpr Color surface600 = hex(0x3A4049);
inline constexpr Color accent400 = hex(0x67E8F9);
inline constexpr Color accent500 = hex(0x22D3EE);
inline constexpr Color zinc100 = hex(0xF4F4F5);
inline constexpr Color zinc200 = hex(0xE4E4E7);
inline constexpr Color zinc300 = hex(0xD4D4D8);
inline constexpr Color zinc400 = hex(0xA1A1AA);
inline constexpr Color zinc500 = hex(0x71717A);
inline constexpr Color zinc600 = hex(0x52525B);
inline constexpr Color zinc700 = hex(0x3F3F46);
inline constexpr Color grid800 = hex(0x27272A);
inline constexpr Color emerald300 = hex(0x6EE7B7);
inline constexpr Color emerald400 = hex(0x34D399);
inline constexpr Color emerald500 = hex(0x10B981);
inline constexpr Color sky200 = hex(0xBAE6FD);
inline constexpr Color sky300 = hex(0x7DD3FC);
inline constexpr Color sky400 = hex(0x38BDF8);
inline constexpr Color amber200 = hex(0xFDE68A);
inline constexpr Color amber300 = hex(0xFCD34D);
inline constexpr Color amber400 = hex(0xFBBF24);
inline constexpr Color orange300 = hex(0xFDBA74);
inline constexpr Color red300 = hex(0xFCA5A5);
inline constexpr Color red500 = hex(0xEF4444);
inline constexpr Color blue300 = hex(0x93C5FD);
inline constexpr Color black = hex(0x000000);
}  // namespace col

// Switch the light theme on or off, and restyle ImGui to match.
void apply_style(bool light);
bool light_theme();
// The light twin of a dark-theme colour (unchanged when it is no Tailwind shade).
Color mirror(Color c);
// The operating system's app theme: true for light (Windows and macOS; else false).
bool system_prefers_light();

// The hovered row of an open dropdown, as Chrome draws a <select>'s list:
// the system selection color (Windows' Highlight / HighlightText), else
// Windows' default blue on white.
struct Highlight {
    Color bg;
    Color fg;
};
Highlight selection_highlight();

}  // namespace lq::ui
