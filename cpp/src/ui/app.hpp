// The dashboard window: the toolbar, the compact list (the full card on
// hover), the grid of narrow cards and the Cards registry view.
#pragma once

#include <map>
#include <memory>
#include <optional>
#include <string>
#include <utility>

#include <imgui.h>
#include <imgui_internal.h>

#include "core/controller.hpp"
#include "core/logos.hpp"

namespace lq::ui {

// Where the hover card goes: beside the row when it fits, else under (or
// over) it, inside the screen.
ImVec2 hover_card_pos(ImRect anchor, ImVec2 size, ImRect screen);

class App {
public:
    App(Controller& controller, BaseUrl base) : c_(controller), logos_(std::move(base)) {}
    void draw();  // one frame, filling the main viewport

private:
    void apply_theme();
    void header(float content_w);
    void feedback(float content_w);
    void empty_state(float content_w);
    void compact_list(float content_w);
    void card_grid(float content_w);
    void cards_view(float content_w);
    ImTextureData* logo_texture(const std::string& card_id);

    Controller& c_;
    LogoFetcher logos_;
    std::map<std::string, std::unique_ptr<ImTextureData>> logo_tex_;
    std::map<std::string, float> natural_heights_;  // card key -> height its content wants
    std::map<std::string, ImRect> card_rects_;      // last frame, for the drop target
    // The compact-list row whose full card shows, and the row's rect.
    std::optional<std::pair<std::string, ImRect>> hover_;
    std::optional<double> hover_left_at_;
    std::optional<ImRect> hover_card_rect_;
    std::optional<bool> light_;  // the theme last applied
    bool system_light_ = false;
    double system_checked_at_ = -1.0;
};

}  // namespace lq::ui
