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

namespace {
bool g_light = false;

// (dark rgb, light rgb), sorted by the dark value; generated from tailwindcss/colors.
constexpr std::uint32_t kMirror[][2] = {
    {0x020617u, 0xF8FAFCu},
    {0x022C22u, 0xECFDF5u},
    {0x0284C7u, 0x38BDF8u},
    {0x030712u, 0xF9FAFBu},
    {0x0369A1u, 0x7DD3FCu},
    {0x042F2Eu, 0xF0FDFAu},
    {0x047857u, 0x6EE7B7u},
    {0x052E16u, 0xF0FDF4u},
    {0x059669u, 0x34D399u},
    {0x064E3Bu, 0xD1FAE5u},
    {0x065F46u, 0xA7F3D0u},
    {0x06B6D4u, 0x06B6D4u},
    {0x075985u, 0xBAE6FDu},
    {0x082F49u, 0xF0F9FFu},
    {0x083344u, 0xECFEFFu},
    {0x0891B2u, 0x22D3EEu},
    {0x09090Bu, 0xFAFAFAu},
    {0x0A0A0Au, 0xFAFAFAu},
    {0x0A0C0Eu, 0xECEEF1u},
    {0x0C0A09u, 0xFAFAF9u},
    {0x0C4A6Eu, 0xE0F2FEu},
    {0x0D9488u, 0x2DD4BFu},
    {0x0E1013u, 0xF3F4F6u},
    {0x0E7490u, 0x67E8F9u},
    {0x0EA5E9u, 0x0EA5E9u},
    {0x0F172Au, 0xF1F5F9u},
    {0x0F766Eu, 0x5EEAD4u},
    {0x10B981u, 0x10B981u},
    {0x111827u, 0xF3F4F6u},
    {0x115E59u, 0x99F6E4u},
    {0x134E4Au, 0xCCFBF1u},
    {0x14532Du, 0xDCFCE7u},
    {0x14B8A6u, 0x14B8A6u},
    {0x15181Du, 0xFFFFFFu},
    {0x155E75u, 0xA5F3FCu},
    {0x15803Du, 0x86EFACu},
    {0x164E63u, 0xCFFAFEu},
    {0x166534u, 0xBBF7D0u},
    {0x16A34Au, 0x4ADE80u},
    {0x171717u, 0xF5F5F5u},
    {0x172554u, 0xEFF6FFu},
    {0x18181Bu, 0xF4F4F5u},
    {0x1A2E05u, 0xF7FEE7u},
    {0x1B1F25u, 0xF5F6F8u},
    {0x1C1917u, 0xF5F5F4u},
    {0x1D4ED8u, 0x93C5FDu},
    {0x1E1B4Bu, 0xEEF2FFu},
    {0x1E293Bu, 0xE2E8F0u},
    {0x1E3A8Au, 0xDBEAFEu},
    {0x1E40AFu, 0xBFDBFEu},
    {0x1F2937u, 0xE5E7EBu},
    {0x22C55Eu, 0x22C55Eu},
    {0x22D3EEu, 0x0891B2u},
    {0x23272Eu, 0xE3E6EAu},
    {0x2563EBu, 0x60A5FAu},
    {0x262626u, 0xE5E5E5u},
    {0x27272Au, 0xE4E4E7u},
    {0x292524u, 0xE7E5E4u},
    {0x2DD4BFu, 0x0D9488u},
    {0x2E1065u, 0xF5F3FFu},
    {0x312E81u, 0xE0E7FFu},
    {0x334155u, 0xCBD5E1u},
    {0x34D399u, 0x059669u},
    {0x365314u, 0xECFCCBu},
    {0x3730A3u, 0xC7D2FEu},
    {0x374151u, 0xD1D5DBu},
    {0x38BDF8u, 0x0284C7u},
    {0x3A4049u, 0xC9CED5u},
    {0x3B0764u, 0xFAF5FFu},
    {0x3B82F6u, 0x3B82F6u},
    {0x3F3F46u, 0xD4D4D8u},
    {0x3F6212u, 0xD9F99Du},
    {0x404040u, 0xD4D4D4u},
    {0x422006u, 0xFEFCE8u},
    {0x431407u, 0xFFF7EDu},
    {0x4338CAu, 0xA5B4FCu},
    {0x44403Cu, 0xD6D3D1u},
    {0x450A0Au, 0xFEF2F2u},
    {0x451A03u, 0xFFFBEBu},
    {0x475569u, 0x94A3B8u},
    {0x4A044Eu, 0xFDF4FFu},
    {0x4ADE80u, 0x16A34Au},
    {0x4B5563u, 0x9CA3AFu},
    {0x4C0519u, 0xFFF1F2u},
    {0x4C1D95u, 0xEDE9FEu},
    {0x4D7C0Fu, 0xBEF264u},
    {0x4F46E5u, 0x818CF8u},
    {0x500724u, 0xFDF2F8u},
    {0x525252u, 0xA3A3A3u},
    {0x52525Bu, 0xA1A1AAu},
    {0x57534Eu, 0xA8A29Eu},
    {0x581C87u, 0xF3E8FFu},
    {0x5B21B6u, 0xDDD6FEu},
    {0x5EEAD4u, 0x0F766Eu},
    {0x60A5FAu, 0x2563EBu},
    {0x6366F1u, 0x6366F1u},
    {0x64748Bu, 0x64748Bu},
    {0x65A30Du, 0xA3E635u},
    {0x67E8F9u, 0x0E7490u},
    {0x6B21A8u, 0xE9D5FFu},
    {0x6B7280u, 0x6B7280u},
    {0x6D28D9u, 0xC4B5FDu},
    {0x6EE7B7u, 0x047857u},
    {0x701A75u, 0xFAE8FFu},
    {0x713F12u, 0xFEF9C3u},
    {0x71717Au, 0x71717Au},
    {0x737373u, 0x737373u},
    {0x78350Fu, 0xFEF3C7u},
    {0x78716Cu, 0x78716Cu},
    {0x7C2D12u, 0xFFEDD5u},
    {0x7C3AEDu, 0xA78BFAu},
    {0x7DD3FCu, 0x0369A1u},
    {0x7E22CEu, 0xD8B4FEu},
    {0x7F1D1Du, 0xFEE2E2u},
    {0x818CF8u, 0x4F46E5u},
    {0x831843u, 0xFCE7F3u},
    {0x84CC16u, 0x84CC16u},
    {0x854D0Eu, 0xFEF08Au},
    {0x86198Fu, 0xF5D0FEu},
    {0x86EFACu, 0x15803Du},
    {0x881337u, 0xFFE4E6u},
    {0x8B5CF6u, 0x8B5CF6u},
    {0x92400Eu, 0xFDE68Au},
    {0x9333EAu, 0xC084FCu},
    {0x93C5FDu, 0x1D4ED8u},
    {0x94A3B8u, 0x475569u},
    {0x991B1Bu, 0xFECACAu},
    {0x99F6E4u, 0x115E59u},
    {0x9A3412u, 0xFED7AAu},
    {0x9CA3AFu, 0x4B5563u},
    {0x9D174Du, 0xFBCFE8u},
    {0x9F1239u, 0xFECDD3u},
    {0xA16207u, 0xFDE047u},
    {0xA1A1AAu, 0x52525Bu},
    {0xA21CAFu, 0xF0ABFCu},
    {0xA3A3A3u, 0x525252u},
    {0xA3E635u, 0x65A30Du},
    {0xA5B4FCu, 0x4338CAu},
    {0xA5F3FCu, 0x155E75u},
    {0xA78BFAu, 0x7C3AEDu},
    {0xA7F3D0u, 0x065F46u},
    {0xA855F7u, 0xA855F7u},
    {0xA8A29Eu, 0x57534Eu},
    {0xB45309u, 0xFCD34Du},
    {0xB91C1Cu, 0xFCA5A5u},
    {0xBAE6FDu, 0x075985u},
    {0xBBF7D0u, 0x166534u},
    {0xBE123Cu, 0xFDA4AFu},
    {0xBE185Du, 0xF9A8D4u},
    {0xBEF264u, 0x4D7C0Fu},
    {0xBFDBFEu, 0x1E40AFu},
    {0xC026D3u, 0xE879F9u},
    {0xC084FCu, 0x9333EAu},
    {0xC2410Cu, 0xFDBA74u},
    {0xC4B5FDu, 0x6D28D9u},
    {0xC7D2FEu, 0x3730A3u},
    {0xCA8A04u, 0xFACC15u},
    {0xCBD5E1u, 0x334155u},
    {0xCCFBF1u, 0x134E4Au},
    {0xCFFAFEu, 0x164E63u},
    {0xD1D5DBu, 0x374151u},
    {0xD1FAE5u, 0x064E3Bu},
    {0xD4D4D4u, 0x404040u},
    {0xD4D4D8u, 0x3F3F46u},
    {0xD6D3D1u, 0x44403Cu},
    {0xD8B4FEu, 0x7E22CEu},
    {0xD946EFu, 0xD946EFu},
    {0xD97706u, 0xFBBF24u},
    {0xD9F99Du, 0x3F6212u},
    {0xDB2777u, 0xF472B6u},
    {0xDBEAFEu, 0x1E3A8Au},
    {0xDC2626u, 0xF87171u},
    {0xDCFCE7u, 0x14532Du},
    {0xDDD6FEu, 0x5B21B6u},
    {0xE0E7FFu, 0x312E81u},
    {0xE0F2FEu, 0x0C4A6Eu},
    {0xE11D48u, 0xFB7185u},
    {0xE2E8F0u, 0x1E293Bu},
    {0xE4E4E7u, 0x27272Au},
    {0xE5E5E5u, 0x262626u},
    {0xE5E7EBu, 0x1F2937u},
    {0xE7E5E4u, 0x292524u},
    {0xE879F9u, 0xC026D3u},
    {0xE9D5FFu, 0x6B21A8u},
    {0xEA580Cu, 0xFB923Cu},
    {0xEAB308u, 0xEAB308u},
    {0xEC4899u, 0xEC4899u},
    {0xECFCCBu, 0x365314u},
    {0xECFDF5u, 0x022C22u},
    {0xECFEFFu, 0x083344u},
    {0xEDE9FEu, 0x4C1D95u},
    {0xEEF2FFu, 0x1E1B4Bu},
    {0xEF4444u, 0xEF4444u},
    {0xEFF6FFu, 0x172554u},
    {0xF0ABFCu, 0xA21CAFu},
    {0xF0F9FFu, 0x082F49u},
    {0xF0FDF4u, 0x052E16u},
    {0xF0FDFAu, 0x042F2Eu},
    {0xF1F5F9u, 0x0F172Au},
    {0xF3E8FFu, 0x581C87u},
    {0xF3F4F6u, 0x111827u},
    {0xF43F5Eu, 0xF43F5Eu},
    {0xF472B6u, 0xDB2777u},
    {0xF4F4F5u, 0x18181Bu},
    {0xF59E0Bu, 0xF59E0Bu},
    {0xF5D0FEu, 0x86198Fu},
    {0xF5F3FFu, 0x2E1065u},
    {0xF5F5F4u, 0x1C1917u},
    {0xF5F5F5u, 0x171717u},
    {0xF7FEE7u, 0x1A2E05u},
    {0xF87171u, 0xDC2626u},
    {0xF8FAFCu, 0x020617u},
    {0xF97316u, 0xF97316u},
    {0xF9A8D4u, 0xBE185Du},
    {0xF9FAFBu, 0x030712u},
    {0xFACC15u, 0xCA8A04u},
    {0xFAE8FFu, 0x701A75u},
    {0xFAF5FFu, 0x3B0764u},
    {0xFAFAF9u, 0x0C0A09u},
    {0xFAFAFAu, 0x09090Bu},
    {0xFB7185u, 0xE11D48u},
    {0xFB923Cu, 0xEA580Cu},
    {0xFBBF24u, 0xD97706u},
    {0xFBCFE8u, 0x9D174Du},
    {0xFCA5A5u, 0xB91C1Cu},
    {0xFCD34Du, 0xB45309u},
    {0xFCE7F3u, 0x831843u},
    {0xFDA4AFu, 0xBE123Cu},
    {0xFDBA74u, 0xC2410Cu},
    {0xFDE047u, 0xA16207u},
    {0xFDE68Au, 0x92400Eu},
    {0xFDF2F8u, 0x500724u},
    {0xFDF4FFu, 0x4A044Eu},
    {0xFECACAu, 0x991B1Bu},
    {0xFECDD3u, 0x9F1239u},
    {0xFED7AAu, 0x9A3412u},
    {0xFEE2E2u, 0x7F1D1Du},
    {0xFEF08Au, 0x854D0Eu},
    {0xFEF2F2u, 0x450A0Au},
    {0xFEF3C7u, 0x78350Fu},
    {0xFEF9C3u, 0x713F12u},
    {0xFEFCE8u, 0x422006u},
    {0xFFE4E6u, 0x881337u},
    {0xFFEDD5u, 0x7C2D12u},
    {0xFFF1F2u, 0x4C0519u},
    {0xFFF7EDu, 0x431407u},
    {0xFFFBEBu, 0x451A03u},
    {0xFFFFFFu, 0x18181Bu},
};
}  // namespace

Color mirror(Color c) {
    const std::uint32_t key = (std::uint32_t{c.r} << 16) | (std::uint32_t{c.g} << 8) | c.b;
    const auto* end = std::end(kMirror);
    const auto* it = std::lower_bound(std::begin(kMirror), end, key, [](const auto& e, std::uint32_t k) { return e[0] < k; });
    if (it == end || (*it)[0] != key) return c;
    return hex((*it)[1], c.a);
}

bool light_theme() { return g_light; }

ImU32 Color::u32() const {
    const Color c = g_light ? mirror(*this) : *this;
    const float alpha = static_cast<float>(c.a) * ImGui::GetStyle().Alpha;
    return IM_COL32(c.r, c.g, c.b, static_cast<int>(std::lround(alpha)));
}

ImVec4 Color::vec4() const {
    const Color c = g_light ? mirror(*this) : *this;
    return {c.r / 255.0f, c.g / 255.0f, c.b / 255.0f, c.a / 255.0f};
}

bool system_prefers_light() {
#ifdef _WIN32
    DWORD value = 0, size = sizeof value;
    if (RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                     L"AppsUseLightTheme", RRF_RT_REG_DWORD, nullptr, &value, &size) == ERROR_SUCCESS)
        return value != 0;
    return false;
#else
    return false;
#endif
}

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

void apply_style(bool light) {
    g_light = light;
    ImGuiStyle& s = ImGui::GetStyle();
    if (light)
        ImGui::StyleColorsLight(&s);
    else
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
