// The dashboard window: header, status panels, next pick, the card grid,
// the legend and the Cards registry view.
#pragma once

#include <map>
#include <string>

#include <imgui.h>
#include <imgui_internal.h>

#include "core/controller.hpp"

namespace lq::ui {

class App {
public:
    explicit App(Controller& controller) : c_(controller) {}
    void draw();  // one frame, filling the main viewport

private:
    void header(float content_w);
    void feedback(float content_w);
    void status_panels(float content_w);
    void next_pick(float content_w);
    void card_grid(float content_w);
    void legend(float content_w);
    void cards_view(float content_w);

    Controller& c_;
    std::map<std::string, float> natural_heights_;  // card key -> height its content wants
    std::map<std::string, ImRect> card_rects_;      // last frame, for the drop target
};

}  // namespace lq::ui
