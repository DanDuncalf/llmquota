// The ☰ menus' logic: which option is active, the PUT /api/settings patches
// they send, and where the popup opens.
#pragma once

#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>

#include "core/model.hpp"

namespace lq {

inline constexpr std::array<std::int64_t, 6> kAlertThresholdOptions = {50, 75, 80, 90, 95, 99};
// The daemon's log files: how many to keep, and hours per file.
inline constexpr std::array<std::int64_t, 4> kLogKeepOptions = {1, 3, 7, 14};
inline constexpr std::array<std::int64_t, 5> kLogHoursOptions = {1, 6, 12, 24, 168};
// "1 hour", "24 hours", "7 days".
std::string format_log_hours(std::int64_t hours);
std::string format_log_keep(std::int64_t files);

// A value set in settings.json that none of the menu's options match.
std::optional<std::int64_t> custom_option(std::int64_t current, std::span<const std::int64_t> options);

struct CardRefreshState {
    std::int64_t global = 20;
    std::optional<std::int64_t> override_seconds;
    std::int64_t effective = 20;
    bool quiet = false;

    bool operator==(const CardRefreshState&) const = default;
};
CardRefreshState card_refresh_state(std::string_view provider, const PulseSettingsView& pulse);
std::optional<std::int64_t> card_override(const CardOverrides& map, std::string_view provider);

Json card_refresh_patch(std::string_view provider, std::optional<std::int64_t> seconds);
Json card_view_patch(std::string_view provider, std::optional<std::int64_t> seconds);
Json card_alert_patch(std::string_view provider, std::optional<std::int64_t> threshold);
// The account's alias ("" account for a card with none); nullopt or blank clears it.
Json card_alias_patch(std::string_view provider, const std::optional<std::string>& account,
                      const std::optional<std::string>& alias);

// A Custom box's limits, in the unit it shows; `per_unit` converts to the
// stored value (seconds or percent).
struct CustomLimits {
    const char* unit;
    std::int64_t min, max, per_unit;
};
inline constexpr CustomLimits kRefreshCustom{"seconds", 10, 300, 1};
inline constexpr CustomLimits kViewCustom{"minutes", 5, 1440, 60};
inline constexpr CustomLimits kAlertCustom{"% used", 1, 100, 1};
inline constexpr CustomLimits kLogKeepCustom{"files", 1, 100, 1};
inline constexpr CustomLimits kLogHoursCustom{"hours", 1, 720, 1};
// The stored value a Custom box holds, if it is a whole number within its limits.
std::optional<std::int64_t> parse_custom(std::string_view text, const CustomLimits& limits);

struct Rect {
    float x0 = 0, y0 = 0, x1 = 0, y1 = 0;
    float width() const { return x1 - x0; }
    float height() const { return y1 - y0; }
    bool contains(float x, float y) const { return x >= x0 && x <= x1 && y >= y0 && y <= y1; }
};

inline constexpr float kMenuWidth = 208.0f;
inline constexpr float kMenuMaxHeight = 520.0f;
inline constexpr float kMenuFrameMarginY = 8.0f;
inline constexpr float kViewportMargin = 8.0f;
inline constexpr float kTriggerGap = 4.0f;

struct PopupPlacement {
    float x = 0, y = 0, width = 0, max_scroll_height = 0, used_height = 0;
    bool open_up = false;
};
// Right-aligned to the trigger, below it unless there is more room above,
// always inside the viewport.
PopupPlacement compute_popup_placement(Rect trigger, Rect screen, std::optional<float> known_height);

}  // namespace lq
