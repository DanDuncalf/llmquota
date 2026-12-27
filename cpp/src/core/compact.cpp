#include "core/compact.hpp"

#include <algorithm>
#include <cctype>
#include <cmath>
#include <format>

namespace lq {

RowTone used_tone(double used_pct) {
    if (used_pct >= 90.0) return RowTone::Danger;
    if (used_pct >= 70.0) return RowTone::Warn;
    return RowTone::Normal;
}

bool fully_unavailable(const CardGroup& g) {
    return !g.all_buckets.empty() && std::ranges::all_of(g.all_buckets, [](const Bucket& b) { return b.unavailable; });
}

namespace {

std::string trim_hours(double h) {
    if (std::abs(h - std::round(h)) < 1e-6) return std::to_string(static_cast<long long>(std::llround(h)));
    return std::format("{}", h);
}

std::string tag_of(const CardSpec* spec, const Bucket& b) {
    const std::string_view kind = classify_window(spec, b);
    if (kind == "five_hour") return "5h";
    if (kind == "weekly") return "wk";
    if (kind == "monthly") return "mo";
    if (kind == "daily") return "day";
    if (auto h = window_hours(spec, b); h && *h > 0) {
        if (std::fmod(*h, 24.0) == 0.0) return trim_hours(*h / 24.0) + "d";
        return trim_hours(*h) + "h";
    }
    std::string label = window_label(spec, b);
    std::string word = label.substr(0, label.find(' '));
    word = word.substr(0, 4);
    std::ranges::transform(word, word.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return word;
}

RowValue percent_value(const CardSpec* spec, const Bucket& b, std::int64_t now) {
    const double used = b.capacity.used_pct;
    return {tag_of(spec, b), std::format("{}%", std::llround(used)), used_tone(used),
            std::format("{}: {:.1f}% used \xC2\xB7 resets {}", window_label(spec, b), used, format_reset_label(b.capacity, now))};
}

std::vector<std::string> words(const std::string& s) {
    std::vector<std::string> out;
    std::string cur;
    auto flush = [&] {
        if (!cur.empty()) out.push_back(std::move(cur));
        cur.clear();
    };
    for (std::size_t i = 0; i < s.size(); ++i) {
        if (std::isspace(static_cast<unsigned char>(s[i]))) {
            flush();
        } else if (s.compare(i, 2, "\xC2\xB7") == 0) {  // the middle dot
            flush();
            ++i;
        } else {
            cur += s[i];
        }
    }
    flush();
    return out;
}

// The first `n` characters (code points) of a UTF-8 word.
std::string first_chars(const std::string& w, std::size_t n) {
    std::size_t i = 0, count = 0;
    while (i < w.size() && count < n) {
        const unsigned char c = static_cast<unsigned char>(w[i]);
        i += c < 0x80 ? 1 : c < 0xE0 ? 2 : c < 0xF0 ? 3 : 4;
        ++count;
    }
    return w.substr(0, std::min(i, w.size()));
}

std::vector<const Bucket*> pick_plan_windows(const CardSpec* spec, const std::vector<const Bucket*>& plan) {
    auto kind = [&](const Bucket* b) { return classify_window(spec, *b); };
    auto find_kind = [&](std::string_view k) -> const Bucket* {
        for (const Bucket* b : plan)
            if (kind(b) == k) return b;
        return nullptr;
    };
    const Bucket* five = find_kind("five_hour");
    if (!five) return {plan.begin(), plan.begin() + static_cast<std::ptrdiff_t>(std::min<std::size_t>(2, plan.size()))};
    const Bucket* longer = find_kind("weekly");
    if (!longer) longer = find_kind("monthly");
    if (!longer) longer = find_kind("daily");
    if (!longer)
        for (const Bucket* b : plan)
            if (b != five) {
                longer = b;
                break;
            }
    if (longer) return {five, longer};
    return {five};
}

}  // namespace

std::pair<std::string, std::string> distinct_words(const std::string& a, const std::string& b) {
    const auto wa = words(a), wb = words(b);
    for (std::size_t i = 0; i < std::max(wa.size(), wb.size()); ++i) {
        const std::string x = i < wa.size() ? wa[i] : "", y = i < wb.size() ? wb[i] : "";
        if (x != y) return {first_chars(x, 5), first_chars(y, 5)};
    }
    return {};
}

RowSummary row_summary(const CardSpec* spec, const CardGroup& g, std::int64_t now) {
    std::vector<const Bucket*> usable;
    for (const CardRow& r : g.rows)
        if (!r.bucket.unavailable && !r.bucket.info_only) usable.push_back(&r.bucket);

    std::vector<const Bucket*> plan;
    for (const Bucket* b : usable)
        if (!b->metered() && display_of(spec, *b) == "percent") plan.push_back(b);
    if (!plan.empty()) {
        const auto picked = pick_plan_windows(spec, plan);
        RowSummary s;
        for (const Bucket* b : picked) s.values.push_back(percent_value(spec, *b, now));
        if (s.values.size() == 2 && s.values[0].tag == s.values[1].tag) {
            auto [x, y] = distinct_words(window_label(spec, *picked[0]), window_label(spec, *picked[1]));
            if (!x.empty() && !y.empty()) {
                s.values[0].tag = x;
                s.values[1].tag = y;
            }
        }
        return s;
    }

    for (const Bucket* b : usable) {
        if (display_of(spec, *b) != "currency" && !b->metered()) continue;
        const Capacity& c = b->capacity;
        auto finite = [](const std::optional<double>& v) { return v && std::isfinite(*v); };
        std::string text, word;
        if (finite(c.balance_usd)) {
            text = format_usd(*c.balance_usd);
            word = "balance";
        } else if (finite(c.balance_credits)) {
            text = format_credits(*c.balance_credits);
            word = "credits";
        } else if (finite(c.spend_usd)) {
            text = format_usd(*c.spend_usd);
            word = c.spend_period_label && !c.spend_period_label->empty() ? "spent " + *c.spend_period_label : "spent";
        } else {
            break;
        }
        return {{{"", text, RowTone::Money, std::format("{}: {} {}", window_label(spec, *b), text, word)}}, false};
    }
    return {{}, usable.empty()};
}

}  // namespace lq
