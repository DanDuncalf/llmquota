#include "core/layout.hpp"

#include <algorithm>
#include <cmath>
#include <format>
#include <map>
#include <set>
#include <unordered_set>

#include "core/dates.hpp"

namespace lq {

namespace {
constexpr std::array<SortMode, 5> kAllModes = {SortMode::Alpha, SortMode::Availability, SortMode::Underutilized,
                                                SortMode::Expiring, SortMode::Custom};

std::string lower(std::string_view s) {
    std::string out(s);
    std::ranges::transform(out, out.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return out;
}

std::string trim(std::string_view s) {
    const auto b = s.find_first_not_of(" \t\r\n");
    if (b == std::string_view::npos) return {};
    return std::string(s.substr(b, s.find_last_not_of(" \t\r\n") - b + 1));
}
}  // namespace

std::span<const SortMode> available_sort_modes(bool has_custom_order) {
    return std::span(kAllModes).first(has_custom_order ? 5 : 4);
}

const char* sort_mode_label(SortMode mode) {
    switch (mode) {
        case SortMode::Alpha: return "A\xE2\x86\x92Z";
        case SortMode::Availability: return "\xE2\x9A\xA1 Most available";
        case SortMode::Underutilized: return "\xE2\x86\x98 Most underutilized";
        case SortMode::Expiring: return "\xE2\x97\xB7 Use it or lose it";
        case SortMode::Custom: return "\xE2\xA0\xBF Custom order";
    }
    return "";
}

const char* sort_mode_short_label(SortMode mode, bool reversed) {
    switch (mode) {
        case SortMode::Alpha: return reversed ? "Z\xE2\x86\x92" "A" : "A\xE2\x86\x92" "Z";
        case SortMode::Availability: return "Available";
        case SortMode::Underutilized: return "Underutilized";
        case SortMode::Expiring: return "Expiring";
        case SortMode::Custom: return "Custom";
    }
    return "";
}

const char* sort_mode_title(SortMode mode) {
    switch (mode) {
        case SortMode::Alpha: return "A\xE2\x86\x92Z \xE2\x80\x94 alphabetical by provider label";
        case SortMode::Availability:
            return "Most available \xE2\x80\x94 highest remaining % on the plan's highest-level window, then metered "
                   "balance, then unavailable";
        case SortMode::Underutilized:
            return "Most underutilized \xE2\x80\x94 lowest burn vs. elapsed window time, then metered/exhausted, then "
                   "unavailable";
        case SortMode::Expiring:
            return "Use it or lose it \xE2\x80\x94 least window time left with \xE2\x89\xA5" "10% free still to use "
                   "first (highest % of window clock elapsed), then metered, then low-headroom/unknown-reset, then "
                   "unavailable";
        case SortMode::Custom: return "Your drag-and-drop order";
    }
    return "";
}

std::size_t column_count(float avail_w) {
    if (!std::isfinite(avail_w) || avail_w <= 0.0f) return 1;
    return std::clamp<std::size_t>(static_cast<std::size_t>(std::floor(avail_w / 360.0f)), 1, 4);
}

std::size_t grid_column_count(float avail_w, bool compact) {
    if (!std::isfinite(avail_w) || avail_w <= 0.0f) return 1;
    if (compact) return static_cast<std::size_t>(std::max(1.0f, std::floor((avail_w + 12.0f) / 222.0f)));
    return column_count(avail_w);
}

std::string plural_word(std::size_t n, std::string_view word) {
    return n == 1 ? std::format("{} {}", n, word) : std::format("{} {}s", n, word);
}

std::string format_time_since_secs(std::optional<std::int64_t> elapsed) {
    if (!elapsed) return "\xE2\x80\x94";
    const std::int64_t sec = std::max<std::int64_t>(*elapsed, 0);
    if (sec < 60) return std::format("{}s ago", sec);
    const std::int64_t min = sec / 60;
    if (min < 60) return std::format("{}m ago", min);
    return std::format("{}h ago", min / 60);
}

std::optional<std::string> time_since_rfc3339(std::string_view ts, std::int64_t now) {
    const std::string t = trim(ts);
    if (t.empty()) return std::nullopt;
    auto epoch = parse_rfc3339(t);
    if (!epoch) return std::nullopt;
    return format_time_since_secs(std::max<std::int64_t>(now - *epoch, 0));
}

std::string version_label(std::string_view version) {
    const std::string v = trim(version);
    if (v.empty()) return "v0.0.0";
    return v.starts_with('v') ? v : "v" + v;
}

std::optional<std::string> server_version_mismatch(std::string_view app_label, const std::optional<std::string>& server) {
    if (!server || trim(*server).empty()) return std::nullopt;
    std::string label = version_label(*server);
    if (label == app_label) return std::nullopt;
    return label;
}

PulseViewNote pulse_view_and_note(std::string_view provider, const PulseSettingsView* pulse) {
    PulseViewNote out;
    if (!pulse) {
        out.note = "refreshing every " + format_pulse_refresh(20);
        return out;
    }
    const std::string key(provider);
    out.view_seconds = card_override(pulse->settings.card_views, provider).value_or(pulse->settings.view_seconds);
    const auto sched_it = pulse->schedule.find(key);
    const PulseCardSchedule* sched = sched_it == pulse->schedule.end() ? nullptr : &sched_it->second;
    const std::int64_t configured = sched && sched->configured_seconds > 0
                                        ? sched->configured_seconds
                                        : card_override(pulse->settings.cards, provider).value_or(pulse->settings.refresh_seconds);
    const std::int64_t effective = sched && sched->effective_seconds > 0 ? sched->effective_seconds : configured;
    out.note = sched && sched->quiet ? "quiet \xC2\xB7 every " + format_pulse_refresh(effective)
                                     : "refreshing every " + format_pulse_refresh(effective);
    return out;
}

bool card_matches_filter(const CardSpec& card, std::string_view query) {
    const std::string q = lower(trim(query));
    if (q.empty()) return true;
    auto has = [&](std::string_view s) { return lower(s).find(q) != std::string::npos; };
    if (has(card.id) || has(card.label) || has(card.company.value_or(""))) return true;
    return std::ranges::any_of(card.aliases, has);
}

CardData card_data_cell(const CardSpec& card, const std::vector<const Bucket*>& buckets) {
    CardData d;
    if (card.raw.is_object() && card.raw.contains("data_method") && card.raw["data_method"].is_string()) {
        d.method = card.raw["data_method"].get<std::string>();
        d.known = !d.method.empty();
    }
    if (!d.known) d.method = "No scraper";
    const bool unavailable = !buckets.empty() && std::ranges::all_of(buckets, [](const Bucket* b) { return b->unavailable; });
    if (!card.shown) {
        d.problem = "hidden";
    } else if (!d.known) {
    } else if (buckets.empty()) {
        d.problem = "waiting for data";
    } else if (unavailable) {
        const Bucket* b = buckets.front();
        std::string why = b->unavailable_reason.value_or("");
        if (trim(why).empty()) why = b->notes.value_or("");
        d.problem = trim(why).empty() ? std::string("unavailable") : why;
    }
    return d;
}

std::string card_updated_cell(const std::vector<const Bucket*>& buckets, std::int64_t now) {
    std::optional<std::int64_t> newest;
    for (const Bucket* b : buckets) {
        if (b->unavailable) continue;
        if (auto t = parse_rfc3339(trim(b->last_updated)); t && (!newest || *t > *newest)) newest = t;
    }
    return newest ? format_time_since_secs(std::max<std::int64_t>(now - *newest, 0)) : std::string("\xE2\x80\x94");
}

std::vector<std::string> orphan_provider_ids(const std::vector<CardSpec>& cards, const std::vector<Bucket>& buckets) {
    std::unordered_set<std::string_view> known;
    for (const CardSpec& c : cards) known.insert(c.id);
    std::set<std::string> ids;
    for (const Bucket& b : buckets)
        if (!known.contains(b.provider)) ids.insert(b.provider);
    return {ids.begin(), ids.end()};
}

MeteredHeadline metered_headline(const Capacity& cap) {
    auto finite = [](const std::optional<double>& v) { return v && std::isfinite(*v); };
    if (finite(cap.balance_usd)) return {MeteredHeadline::Kind::BalanceUsd, *cap.balance_usd};
    if (finite(cap.balance_credits)) return {MeteredHeadline::Kind::Credits, *cap.balance_credits};
    if (finite(cap.spend_usd)) return {MeteredHeadline::Kind::SpendUsd, *cap.spend_usd};
    return {};
}

std::vector<const UsageResetCredit*> reset_credits_of(const std::vector<Bucket>& buckets) {
    std::map<std::string_view, const UsageResetCredit*> by_id;  // later duplicates win
    for (const Bucket& b : buckets)
        for (const UsageResetCredit& c : b.reset_credits) by_id[c.id] = &c;
    std::vector<const UsageResetCredit*> list;
    for (const auto& [id, c] : by_id) list.push_back(c);
    auto expiry = [](const UsageResetCredit* c) {
        return c->expires_at ? parse_rfc3339(*c->expires_at).value_or(INT64_MAX) : INT64_MAX;
    };
    std::ranges::stable_sort(list, std::less{}, expiry);
    return list;
}

std::string_view short_model_id(std::string_view id) {
    const auto slash = id.rfind('/');
    return slash == std::string_view::npos ? id : id.substr(slash + 1);
}

std::optional<std::string> days_ago_label(std::string_view iso, std::int64_t now_secs) {
    auto ts = parse_rfc3339(iso);
    if (!ts) return std::nullopt;
    return std::format("{}d ago", std::max<std::int64_t>((now_secs - *ts) / 86'400, 0));
}

std::optional<std::string> stale_age(const std::vector<Bucket>& buckets, std::int64_t now_secs) {
    std::optional<std::int64_t> worst;
    bool worst_cached = false;
    for (const Bucket& b : buckets) {
        if (b.unavailable) continue;
        const auto ts = parse_rfc3339(b.last_updated);
        if (!ts) continue;
        const bool cached = b.notes && b.notes->size() >= 6 && lower(b.notes->substr(0, 6)) == "cached";
        if ((cached || now_secs - *ts >= 300) && (!worst || *ts < *worst)) {
            worst = *ts;
            worst_cached = cached;
        }
    }
    if (!worst) return std::nullopt;
    const std::int64_t secs = std::max<std::int64_t>(now_secs - *worst, 0);
    std::string age = secs < 60     ? std::format("{}s ago", secs)
                      : secs < 3600 ? std::format("{}m ago", secs / 60)
                                    : std::format("{}h ago", secs / 3600);
    return worst_cached ? "cached \xC2\xB7 " + age : age;
}

std::string format_short_duration(std::int64_t secs) {
    if (secs <= 0) return "0m";
    const auto d = secs / 86'400, h = (secs % 86'400) / 3'600, m = (secs % 3'600) / 60;
    if (d > 0) return h > 0 ? std::format("{}d {}h", d, h) : std::format("{}d", d);
    if (h > 0) return m > 0 ? std::format("{}h {}m", h, m) : std::format("{}h", h);
    return std::format("{}m", m);
}

std::string_view unavailable_reason(const Bucket& b) {
    if (b.unavailable_reason && !b.unavailable_reason->empty()) return *b.unavailable_reason;
    if (b.notes && !b.notes->empty()) return *b.notes;
    return "unavailable";
}

TableColumns table_col_widths(float avail_w, bool compact) {
    const float total = std::max(avail_w, 120.0f);
    float w1 = compact ? 40.0f : 48.0f, w5 = compact ? 40.0f : 48.0f, w24 = compact ? 44.0f : 56.0f;
    constexpr float min_model = 48.0f;
    const float cols = w1 + w5 + w24;
    if (total < min_model + cols) {
        const float scale = std::max(total - min_model, 60.0f) / cols;
        w1 *= scale;
        w5 *= scale;
        w24 *= scale;
    }
    return {total, std::max(total - w1 - w5 - w24, 24.0f), w1, w5, w24};
}

void HoverState::step(double now, bool active_hover, bool focused, bool esc_pressed) {
    if (!focused) esc_closed = false;
    if (esc_pressed && open) {
        open = false;
        close_at.reset();
        esc_closed = focused;
        return;
    }
    if (active_hover || (focused && !esc_closed)) {
        open = true;
        close_at.reset();
        return;
    }
    if (open) {
        if (!close_at)
            close_at = now + kLeaveGraceSecs;
        else if (now >= *close_at) {
            open = false;
            close_at.reset();
        }
    }
}

Point clamp_pulse_popup_pos(Rect button, Rect screen) {
    const float min_x = screen.x0 + 8.0f;
    const float max_x = std::max(screen.x1 - kPulsePopupWidth - 8.0f, min_x);
    const float min_y = screen.y0 + 8.0f;
    const float max_y = std::max(screen.y1 - kPulsePopupReserve, min_y);
    return {std::clamp(button.x0, min_x, max_x), std::clamp(button.y1 + 6.0f, min_y, max_y)};
}

}  // namespace lq
