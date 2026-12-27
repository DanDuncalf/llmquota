#include "ui/fonts.hpp"

#include <array>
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

#ifdef _WIN32
std::optional<std::string> windows_font(const char* file) {
    const char* windir = std::getenv("WINDIR");
    const std::filesystem::path p = std::filesystem::path(windir ? windir : "C:\\Windows") / "Fonts" / file;
    std::ifstream in(p, std::ios::binary);
    if (!in) return std::nullopt;
    return std::string(std::istreambuf_iterator<char>(in), {});
}
#endif

ImFont* add_face([[maybe_unused]] const char* system_file, embedded::Blob fallback) {
    ImFontAtlas* atlas = ImGui::GetIO().Fonts;
    ImFont* face = nullptr;
#ifdef _WIN32
    // The atlas keeps a pointer to the TTF bytes for its whole life.
    static std::vector<std::string> keep;
    if (auto bytes = windows_font(system_file)) {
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
    g_fonts[static_cast<int>(Face::Regular)] = add_face("segoeui.ttf", embedded::dejavu_sans());
    g_fonts[static_cast<int>(Face::Bold)] = add_face("segoeuib.ttf", embedded::dejavu_sans_bold());
    g_fonts[static_cast<int>(Face::Mono)] = add_face("consola.ttf", embedded::dejavu_mono());
    g_fonts[static_cast<int>(Face::MonoBold)] = add_face("consolab.ttf", embedded::dejavu_mono_bold());
}

ImFont* font(Face face) { return g_fonts[static_cast<int>(face)]; }

}  // namespace lq::ui
