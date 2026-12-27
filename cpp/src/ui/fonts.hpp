// The four faces the dashboard uses. Dear ImGui 1.92+ rasterizes any size on
// demand, so a face is pushed together with its size (CSS pixels, scaled
// to ImGui's ascent-to-descent sizing by font_size()).
#pragma once

#include <imgui.h>

namespace lq::ui {

enum class Face { Regular, Bold, Mono, MonoBold };

// Load the faces into the current context's atlas. On Windows Segoe UI and
// Consolas are used when installed; DejaVu (embedded) covers every other
// platform and fills in the symbols the system fonts lack.
void load_fonts();
ImFont* font(Face face);
// The ImGui size that renders `face` at a CSS font-size of `css_px` (em),
// so sizes copied from the web UI's classes match it.
float font_size(Face face, float css_px);

// RAII PushFont/PopFont; `size` is in CSS pixels.
class FontScope {
public:
    FontScope(Face face, float size) { ImGui::PushFont(font(face), font_size(face, size)); }
    ~FontScope() { ImGui::PopFont(); }
    FontScope(const FontScope&) = delete;
    FontScope& operator=(const FontScope&) = delete;
};

}  // namespace lq::ui
