#include "ui/theme.hpp"

#include <algorithm>
#include <cmath>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace lq::ui {

ImU32 Color::u32() const {
    const float alpha = static_cast<float>(a) * ImGui::GetStyle().Alpha;
    return IM_COL32(r, g, b, static_cast<int>(std::lround(alpha)));
}

ImVec4 Color::vec4() const { return {r / 255.0f, g / 255.0f, b / 255.0f, a / 255.0f}; }

Color scale(Rgb c, float factor) {
    auto s = [factor](std::uint8_t v) {
        return static_cast<std::uint8_t>(std::clamp(std::lround(v * factor), 0L, 255L));
    };
    return {s(c[0]), s(c[1]), s(c[2])};
}

Color lerp(Color a, Color b, float t) {
    auto l = [t](std::uint8_t x, std::uint8_t y) {
        return static_cast<std::uint8_t>(std::lround(x + (static_cast<float>(y) - x) * t));
    };
    return {l(a.r, b.r), l(a.g, b.g), l(a.b, b.b), l(a.a, b.a)};
}

Color brighten(Color c, float factor) {
    auto s = [factor](std::uint8_t v) { return static_cast<std::uint8_t>(std::min(255L, std::lround(v * factor))); };
    return {s(c.r), s(c.g), s(c.b), c.a};
}

void apply_style() {
    ImGuiStyle& s = ImGui::GetStyle();
    ImGui::StyleColorsDark(&s);
    s.WindowPadding = {0, 0};
    s.WindowRounding = 8;
    s.WindowBorderSize = 0;
    s.ChildRounding = 0;
    s.ChildBorderSize = 0;
    s.PopupRounding = 6;
    s.PopupBorderSize = 1;
    s.FrameRounding = 6;
    s.FramePadding = {8, 4};
    s.ItemSpacing = {8, 4};
    s.ItemInnerSpacing = {6, 4};
    s.ScrollbarSize = 10;
    s.ScrollbarRounding = 6;
    s.GrabRounding = 6;
    s.TabRounding = 6;
    s.SelectableTextAlign = {0, 0.5f};

    ImVec4* c = s.Colors;
    c[ImGuiCol_Text] = col::zinc200.vec4();
    c[ImGuiCol_TextDisabled] = col::zinc600.vec4();
    c[ImGuiCol_WindowBg] = col::surface950.vec4();
    c[ImGuiCol_ChildBg] = {0, 0, 0, 0};
    c[ImGuiCol_PopupBg] = col::surface800.vec4();
    c[ImGuiCol_Border] = col::surface600.vec4();
    c[ImGuiCol_FrameBg] = col::surface800.vec4();
    c[ImGuiCol_FrameBgHovered] = col::surface700.vec4();
    c[ImGuiCol_FrameBgActive] = col::surface700.vec4();
    c[ImGuiCol_Button] = col::surface800.vec4();
    c[ImGuiCol_ButtonHovered] = col::surface700.vec4();
    c[ImGuiCol_ButtonActive] = col::surface700.vec4();
    c[ImGuiCol_Header] = col::accent500.with_alpha(50).vec4();
    c[ImGuiCol_HeaderHovered] = col::surface700.vec4();
    c[ImGuiCol_HeaderActive] = col::surface700.vec4();
    c[ImGuiCol_ScrollbarBg] = {0, 0, 0, 0};
    c[ImGuiCol_ScrollbarGrab] = col::surface600.vec4();
    c[ImGuiCol_ScrollbarGrabHovered] = col::zinc600.vec4();
    c[ImGuiCol_ScrollbarGrabActive] = col::zinc500.vec4();
    c[ImGuiCol_Separator] = col::surface700.vec4();
    c[ImGuiCol_TextSelectedBg] = col::accent500.with_alpha(60).vec4();
    c[ImGuiCol_NavCursor] = col::accent500.vec4();
    c[ImGuiCol_DragDropTarget] = col::emerald400.vec4();
}

Highlight selection_highlight() {
#ifdef _WIN32
    auto sys = [](int index) {
        const DWORD c = GetSysColor(index);
        return Color{GetRValue(c), GetGValue(c), GetBValue(c), 255};
    };
    return {sys(COLOR_HIGHLIGHT), sys(COLOR_HIGHLIGHTTEXT)};
#else
    return {hex(0x0078D7), hex(0xFFFFFF)};
#endif
}

}  // namespace lq::ui
