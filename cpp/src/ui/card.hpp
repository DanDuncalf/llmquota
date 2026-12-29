// One provider card: status, renewal, every quota window with its bar and
// countdown, banked resets, token usage and console links.
#pragma once

#include <functional>
#include <string>

#include "core/model.hpp"

namespace lq::ui {

struct CardView {
    const CardGroup& group;
    const CardSpec* spec;
    const Bucket* top;
    const ProviderModels* models;
    bool compact;
    float width, height;
    bool dragging;     // this card is being dragged
    bool drop_target;  // another card is held over this one
    std::optional<std::string> alias = std::nullopt;  // the account's display name
    bool footer = true;  // the company / open console line (the small list's row logo opens the console instead)
    bool ghost = false;  // floating translucent copy drawn under the cursor while dragging
};

inline constexpr const char* kCardPayload = "LQ_CARD";

struct CardOutcome {
    float natural_height = 0.0f;  // the height the content wants
    std::optional<std::string> dropped_key;  // a card dropped onto this one
};

// Draws at the cursor, exactly width x height. `header_controls` draws the
// sparkline and the ☰ menu at the header's right.
CardOutcome draw_card(const CardView& view, bool& catalog_open, const std::function<void()>& header_controls);

}  // namespace lq::ui
