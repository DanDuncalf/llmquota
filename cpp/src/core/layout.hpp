// Pure helpers behind the dashboard's layout and texts, kept out of the
// drawing code so they can be tested.
#pragma once

#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>

#include "core/model.hpp"
#include "core/pulse.hpp"
#include "core/settings.hpp"

namespace lq {

std::span<const SortMode> available_sort_modes(bool has_custom_order);
const char* sort_mode_label(SortMode mode);
const char* sort_mode_short_label(SortMode mode, bool reversed);
const char* sort_mode_title(SortMode mode);

std::size_t column_count(float avail_w);
std::size_t grid_column_count(float avail_w, bool compact);

std::string plural_word(std::size_t n, std::string_view word);
std::string format_time_since_secs(std::optional<std::int64_t> elapsed_secs);
std::optional<std::string> time_since_rfc3339(std::string_view ts, std::int64_t now);
std::string version_label(std::string_view version);
// The server's version label ("v0.14.4") when it differs from `app_label`
// (as version_label gives it); nullopt when they match or the server is silent.
std::optional<std::string> server_version_mismatch(std::string_view app_label, const std::optional<std::string>& server);

struct PulseViewNote {
    std::int64_t view_seconds = 900;
    std::string note;
    bool operator==(const PulseViewNote&) const = default;
};
PulseViewNote pulse_view_and_note(std::string_view provider, const PulseSettingsView* pulse);

bool card_matches_filter(const CardSpec& card, std::string_view query);

// The Cards table's Data cell: how the card gets its numbers (the server's
// data_method, or "No scraper"), and what's wrong when nothing arrives.
struct CardData {
    std::string method;
    bool known = false;               // the server named a method
    std::optional<std::string> problem;
    bool operator==(const CardData&) const = default;
};
CardData card_data_cell(const CardSpec& card, const std::vector<const Bucket*>& buckets);
// The Cards table's Updated cell: the newest reading's age, or a dash.
std::string card_updated_cell(const std::vector<const Bucket*>& buckets, std::int64_t now);
std::vector<std::string> orphan_provider_ids(const std::vector<CardSpec>& cards, const std::vector<Bucket>& buckets);

// Provider card helpers.
struct MeteredHeadline {
    enum class Kind { BalanceUsd, Credits, SpendUsd, None } kind = Kind::None;
    double value = 0.0;
    bool operator==(const MeteredHeadline&) const = default;
};
MeteredHeadline metered_headline(const Capacity& cap);
std::vector<const UsageResetCredit*> reset_credits_of(const std::vector<Bucket>& buckets);
std::string_view short_model_id(std::string_view id);
std::optional<std::string> days_ago_label(std::string_view iso, std::int64_t now_secs);
// The age of a card's oldest reading when it is cached or 5+ minutes old
// (readingFreshness in src/lib/freshness.ts); nullopt for a fresh card.
std::optional<std::string> stale_age(const std::vector<Bucket>& buckets, std::int64_t now_secs);
std::string format_short_duration(std::int64_t secs);
std::string_view unavailable_reason(const Bucket& b);

struct TableColumns {
    float total, model, h1, h5, h24;
};
TableColumns table_col_widths(float avail_w, bool compact);

// The pulse popup stays open for 150 ms after the pointer leaves, so it can
// cross the gap between sparkline and popup; Esc closes it until refocus.
inline constexpr double kLeaveGraceSecs = 0.150;
struct HoverState {
    bool open = false;
    std::optional<double> close_at;
    bool esc_closed = false;
    void step(double now, bool active_hover, bool focused, bool esc_pressed);
};

inline constexpr float kPulsePopupWidth = 286.0f;
inline constexpr float kPulsePopupReserve = 330.0f;
struct Point {
    float x, y;
};
Point clamp_pulse_popup_pos(Rect button, Rect screen);

}  // namespace lq
