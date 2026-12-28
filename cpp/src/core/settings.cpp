#include "core/settings.hpp"

#include <algorithm>
#include <format>

namespace lq {

std::optional<std::int64_t> custom_option(std::int64_t current, std::span<const std::int64_t> options) {
    if (std::ranges::find(options, current) != options.end()) return std::nullopt;
    return current;
}

std::optional<std::int64_t> card_override(const CardOverrides& map, std::string_view provider) {
    auto it = map.find(std::string(provider));
    return it == map.end() ? std::nullopt : it->second;
}

CardRefreshState card_refresh_state(std::string_view provider, const PulseSettingsView& pulse) {
    CardRefreshState s;
    s.global = pulse.settings.refresh_seconds;
    s.override_seconds = card_override(pulse.settings.cards, provider);
    s.effective = s.override_seconds.value_or(s.global);
    if (auto it = pulse.schedule.find(std::string(provider)); it != pulse.schedule.end()) {
        s.quiet = it->second.quiet;
        if (it->second.effective_seconds > 0) s.effective = it->second.effective_seconds;
    }
    return s;
}

namespace {
Json value_or_null(std::optional<std::int64_t> v) { return v ? Json(*v) : Json(nullptr); }
}  // namespace

Json card_refresh_patch(std::string_view provider, std::optional<std::int64_t> seconds) {
    return {{"cards", {{std::string(provider), value_or_null(seconds)}}}};
}

Json card_view_patch(std::string_view provider, std::optional<std::int64_t> seconds) {
    return {{"card_views", {{std::string(provider), value_or_null(seconds)}}}};
}

Json card_alert_patch(std::string_view provider, std::optional<std::int64_t> threshold) {
    return {{"alerts", {{"cards", {{std::string(provider), value_or_null(threshold)}}}}}};
}

Json card_alias_patch(std::string_view provider, const std::optional<std::string>& account,
                      const std::optional<std::string>& alias) {
    const bool blank = !alias || alias->find_first_not_of(" \t") == std::string::npos;
    return {{"account_aliases", {{std::string(provider), {{account.value_or(""), blank ? Json(nullptr) : Json(*alias)}}}}}};
}

std::string format_log_hours(std::int64_t h) {
    if (h == 1) return "1 hour";
    if (h >= 48 && h % 24 == 0) return std::format("{} days", h / 24);
    return std::format("{} hours", h);
}

std::string format_log_keep(std::int64_t n) { return n == 1 ? "1 file" : std::format("{} files", n); }

std::optional<std::int64_t> parse_custom(std::string_view text, const CustomLimits& limits) {
    while (!text.empty() && text.front() == ' ') text.remove_prefix(1);
    while (!text.empty() && text.back() == ' ') text.remove_suffix(1);
    if (text.empty() || text.size() > 9) return std::nullopt;
    std::int64_t v = 0;
    for (char c : text) {
        if (c < '0' || c > '9') return std::nullopt;
        v = v * 10 + (c - '0');
    }
    if (v < limits.min || v > limits.max) return std::nullopt;
    return v * limits.per_unit;
}

PopupPlacement compute_popup_placement(Rect trigger, Rect screen, std::optional<float> known_height) {
    PopupPlacement p;
    const float avail_w = std::max(screen.width() - kViewportMargin * 2.0f, 1.0f);
    p.width = std::min(kMenuWidth, avail_w);
    const float min_x = screen.x0 + kViewportMargin;
    const float max_x = std::max(screen.x1 - p.width - kViewportMargin, min_x);
    p.x = std::clamp(trigger.x1 - p.width, min_x, max_x);

    const float min_y = screen.y0 + kViewportMargin;
    const float max_y = std::max(screen.y1 - kViewportMargin, min_y);
    const float viewport_h = std::max(max_y - min_y, 1.0f);
    const float below_top = trigger.y1 + kTriggerGap;
    const float above_bottom = trigger.y0 - kTriggerGap;
    const float space_below = std::max(max_y - below_top, 0.0f);
    const float space_above = std::max(above_bottom - min_y, 0.0f);

    p.open_up = space_above > space_below;
    const float avail_h = p.open_up ? space_above : space_below;
    const float max_outer_h = std::max(std::min({avail_h, kMenuMaxHeight, viewport_h}), 1.0f);
    p.max_scroll_height = std::max(max_outer_h - kMenuFrameMarginY, 1.0f);
    p.used_height = std::min(known_height.value_or(max_outer_h), max_outer_h);
    const float max_top = std::max(max_y - p.used_height, min_y);
    p.y = std::clamp(p.open_up ? above_bottom - p.used_height : below_top, min_y, max_top);
    return p;
}

}  // namespace lq
