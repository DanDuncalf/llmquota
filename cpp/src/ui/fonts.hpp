// The four faces the dashboard uses. Dear ImGui 1.92+ rasterizes any size on
// demand, so a face is pushed together with its pixel size.
#pragma once

#include <imgui.h>

namespace lq::ui {

enum class Face { Regular, Bold, Mono, MonoBold };

// Load the faces into the current context's atlas. On Windows Segoe UI and
// Consolas are used when installed; DejaVu (embedded) covers every other
// platform and fills in the symbols the system fonts lack.
void load_fonts();
ImFont* font(Face face);

// RAII PushFont/PopFont.
class FontScope {
public:
    FontScope(Face face, float size) { ImGui::PushFont(font(face), size); }
    ~FontScope() { ImGui::PopFont(); }
    FontScope(const FontScope&) = delete;
    FontScope& operator=(const FontScope&) = delete;
};

}  // namespace lq::ui
