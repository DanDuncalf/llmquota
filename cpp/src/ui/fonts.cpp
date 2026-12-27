#include "ui/fonts.hpp"

#include <array>
#include <cstdint>
#include <string_view>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <optional>
#include <string>
#include <vector>

#include "ui/embedded_fonts.hpp"

namespace lq::ui {

namespace {
std::array<ImFont*, 4> g_fonts{};
// ImGui sizes a font by its hhea ascent-to-descent height; the dashboard's
// sizes are CSS pixels, which size the em. Pushing css_px * this ratio makes
// text the size the web UI shows at the same scale.
std::array<float, 4> g_em_ratio{1.0f, 1.0f, 1.0f, 1.0f};

// DejaVu 2.37 (embedded, pinned by SHA-256): hhea 1901 - (-483) over 2048 units/em.
constexpr float kDejaVuEmRatio = 2384.0f / 2048.0f;

#ifdef _WIN32
// (ascent - descent) / unitsPerEm from a TTF's hhea and head tables.
std::optional<float> ttf_em_ratio(const std::string& d) {
    auto u16 = [&](std::size_t o) { return o + 2 <= d.size() ? static_cast<unsigned>(static_cast<unsigned char>(d[o]) << 8 | static_cast<unsigned char>(d[o + 1])) : 0u; };
    auto u32 = [&](std::size_t o) { return static_cast<std::size_t>(u16(o)) << 16 | u16(o + 2); };
    const unsigned tables = u16(4);
    std::size_t head = 0, hhea = 0;
    for (unsigned i = 0; i < tables; ++i) {
        const std::size_t rec = 12 + 16 * static_cast<std::size_t>(i);
        if (rec + 16 > d.size()) return std::nullopt;
        const std::string_view tag(d.data() + rec, 4);
        if (tag == "head") head = u32(rec + 8);
        if (tag == "hhea") hhea = u32(rec + 8);
    }
    if (!head || !hhea || head + 20 > d.size() || hhea + 8 > d.size()) return std::nullopt;
    const unsigned upem = u16(head + 18);
    const auto ascent = static_cast<std::int16_t>(u16(hhea + 4));
    const auto descent = static_cast<std::int16_t>(u16(hhea + 6));
    if (upem == 0 || ascent - descent <= 0) return std::nullopt;
    return static_cast<float>(ascent - descent) / static_cast<float>(upem);
}
#endif

#ifdef _WIN32
std::optional<std::string> windows_font(const char* file) {
    const char* windir = std::getenv("WINDIR");
    const std::filesystem::path p = std::filesystem::path(windir ? windir : "C:\\Windows") / "Fonts" / file;
    std::ifstream in(p, std::ios::binary);
    if (!in) return std::nullopt;
    return std::string(std::istreambuf_iterator<char>(in), {});
}
#endif

ImFont* add_face([[maybe_unused]] const char* system_file, embedded::Blob fallback, float& em_ratio) {
    ImFontAtlas* atlas = ImGui::GetIO().Fonts;
    ImFont* face = nullptr;
    em_ratio = kDejaVuEmRatio;
#ifdef _WIN32
    // The atlas keeps a pointer to the TTF bytes for its whole life.
    static std::vector<std::string> keep;
    if (auto bytes = windows_font(system_file); bytes && ttf_em_ratio(*bytes)) {
        em_ratio = *ttf_em_ratio(*bytes);
        keep.push_back(std::move(*bytes));
        ImFontConfig cfg;
        cfg.FontDataOwnedByAtlas = false;
        face = atlas->AddFontFromMemoryTTF(keep.back().data(), static_cast<int>(keep.back().size()), 0.0f, &cfg);
    }
#endif
    ImFontConfig cfg;
    cfg.MergeMode = face != nullptr;  // DejaVu fills in arrows, stars and symbols
    ImFont* dv = atlas->AddFontFromMemoryCompressedTTF(fallback.data, fallback.size, 0.0f, &cfg);
    return face ? face : dv;
}
}  // namespace

void load_fonts() {
    auto add = [](Face f, const char* system_file, embedded::Blob fallback) {
        const auto i = static_cast<std::size_t>(f);
        g_fonts[i] = add_face(system_file, fallback, g_em_ratio[i]);
    };
    add(Face::Regular, "segoeui.ttf", embedded::dejavu_sans());
    add(Face::Bold, "segoeuib.ttf", embedded::dejavu_sans_bold());
    add(Face::Mono, "consola.ttf", embedded::dejavu_mono());
    add(Face::MonoBold, "consolab.ttf", embedded::dejavu_mono_bold());
}

ImFont* font(Face face) { return g_fonts[static_cast<std::size_t>(face)]; }

float font_size(Face face, float css_px) { return css_px * g_em_ratio[static_cast<std::size_t>(face)]; }

}  // namespace lq::ui
