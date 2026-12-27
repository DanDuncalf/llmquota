#include "core/pulse.hpp"

#include <algorithm>
#include <cmath>
#include <format>
#include <numeric>

namespace lq {

std::string pulse_key(std::string_view provider, const std::optional<std::string>& account) {
    std::string key(provider);
    if (account && !account->empty()) {
        key += '\0';
        key += *account;
    }
    return key;
}

std::string format_pulse_view(std::int64_t s) {
    if (s < 3600 || s % 3600 != 0) return std::format("{} min", std::llround(static_cast<double>(s) / 60.0));
    if (s == 3600) return "1 hour";
    return std::format("{} hours", s / 3600);
}

std::string format_pulse_span(std::int64_t s) {
    if (s % 3600 == 0) return std::format("{}h", s / 3600);
    return std::format("{}m", std::llround(static_cast<double>(s) / 60.0));
}

std::string format_pulse_refresh(std::int64_t s) {
    if (s < 60) return std::format("{}s", s);
    if (s % 60 == 0) return std::format("{} min", s / 60);
    return std::format("{:.1f} min", static_cast<double>(s) / 60.0);
}

PulseView build_pulse_view(const std::vector<UsagePulseModel>& models, std::uint64_t bucket_ms, std::size_t bucket_count) {
    std::size_t n = std::max<std::size_t>(bucket_count, 1);
    for (const auto& m : models) n = std::max({n, m.cached.size(), m.output.size(), m.uncached.size()});

    PulseView view;
    view.buckets.assign(n, PulseBucketStat{});
    auto at = [](const std::vector<double>& v, std::size_t i) {
        return i < v.size() && std::isfinite(v[i]) ? v[i] : 0.0;
    };
    for (const auto& m : models) {
        PulseModelStat stat{m.model};
        for (std::size_t i = 0; i < n; ++i) {
            const double c = at(m.cached, i), o = at(m.output, i), u = at(m.uncached, i);
            const double total = c + o + u;
            auto& bucket = view.buckets[i];
            bucket.cached += c;
            bucket.output += o;
            bucket.uncached += u;
            bucket.total += total;
            stat.cached += c;
            stat.output += o;
            stat.uncached += u;
            stat.peak = std::max(stat.peak, total);
        }
        stat.total = stat.cached + stat.output + stat.uncached;
        view.totals.cached += stat.cached;
        view.totals.output += stat.output;
        view.totals.uncached += stat.uncached;
        view.totals.total += stat.total;
        if (stat.total > 0.0) view.models.push_back(std::move(stat));
    }
    std::ranges::stable_sort(view.models, std::greater{}, &PulseModelStat::total);

    for (const auto& b : view.buckets) view.peak = std::max(view.peak, b.total);
    const double per_second = std::max(static_cast<double>(bucket_ms) / 1000.0, 1e-9);
    view.now_tok_per_sec = view.buckets.back().total / per_second;
    view.peak_tok_per_sec = view.peak / per_second;
    view.bucket_ms = bucket_ms;
    view.range_seconds = std::max<std::int64_t>(
        static_cast<std::int64_t>(std::max<std::size_t>(bucket_count, 1) * bucket_ms / 1000), 1);
    return view;
}

// pulseFrame (src/lib/pulse.ts): a preset uses its own grid; any other length
// takes the shortest stored grid that covers it and keeps its newest buckets.
PulseView select_pulse_view(const UsagePulseProvider& pulse, std::int64_t view_seconds) {
    static constexpr PulseRange kRanges[] = {
        {900'000, kPulseBucketMs, kPulseBuckets}, {3'600'000, 60'000, 60}, {28'800'000, 480'000, 60}, {86'400'000, 1'440'000, 60}};
    const std::uint64_t wanted = static_cast<std::uint64_t>(std::clamp(view_seconds, kPulseViewMin, kPulseViewMax)) * 1000;
    PulseRange r = kRanges[3];
    for (const auto& c : kRanges)
        if (c.range_ms >= wanted) {
            r = c;
            break;
        }
    static const std::vector<UsagePulseModel> kNone;
    const std::vector<UsagePulseModel>* models = &kNone;
    std::uint64_t bucket_ms = r.bucket_ms;
    if (r.range_ms == 900'000) {
        models = &pulse.models;
    } else if (auto it = std::ranges::find(pulse.views, r.range_ms, &UsagePulseView::range_ms); it != pulse.views.end()) {
        models = &it->models;
        if (it->bucket_ms > 0) bucket_ms = it->bucket_ms;
    }
    const std::size_t keep = std::clamp<std::size_t>(
        static_cast<std::size_t>(std::llround(static_cast<double>(wanted) / static_cast<double>(bucket_ms))), 1, r.buckets);
    PulseView view;
    if (keep == r.buckets) {
        view = build_pulse_view(*models, bucket_ms, r.buckets);
    } else {
        auto tail = [keep](const std::vector<double>& xs) {
            return std::vector<double>(xs.end() - static_cast<std::ptrdiff_t>(std::min(keep, xs.size())), xs.end());
        };
        std::vector<UsagePulseModel> cropped;
        for (const auto& m : *models) cropped.push_back({m.model, tail(m.cached), tail(m.output), tail(m.uncached)});
        view = build_pulse_view(cropped, bucket_ms, keep);
    }
    view.range_seconds = std::max<std::int64_t>(static_cast<std::int64_t>(keep * bucket_ms / 1000), 1);
    return view;
}

std::int64_t effective_range_seconds(const PulseView& view) {
    if (view.range_seconds > 0) return view.range_seconds;
    return std::max<std::int64_t>(static_cast<std::int64_t>(view.buckets.size() * view.bucket_ms / 1000), 1);
}

std::vector<const PulseModelStat*> top_models(const PulseView& view) {
    std::vector<const PulseModelStat*> out;
    for (const auto& m : view.models)
        if (std::isfinite(m.total) && m.total > 0.0) out.push_back(&m);
    std::ranges::stable_sort(out, [](const auto* a, const auto* b) { return a->total > b->total; });
    if (out.size() > 4) out.resize(4);
    return out;
}

std::array<float, 3> bar_segment_heights(double output, double uncached, double cached, float bar_h, float min_segment) {
    std::array<float, 3> out{};
    if (!std::isfinite(bar_h) || bar_h <= 0.0f) return out;
    const std::array<double, 3> vals = {output, uncached, cached};
    std::vector<std::size_t> active;
    for (std::size_t i = 0; i < 3; ++i)
        if (std::isfinite(vals[i]) && vals[i] > 0.0) active.push_back(i);
    if (active.empty()) return out;

    std::vector<double> weights;
    for (std::size_t i : active) weights.push_back(std::sqrt(vals[i]));
    double wsum = std::accumulate(weights.begin(), weights.end(), 0.0);
    if (wsum <= 0.0) wsum = 1.0;
    const float min_h = std::min(std::max(min_segment, 0.0f), bar_h / static_cast<float>(active.size()));
    std::vector<float> hs;
    for (double w : weights) hs.push_back(std::max(min_h, bar_h * static_cast<float>(w / wsum)));

    float sum = std::accumulate(hs.begin(), hs.end(), 0.0f);
    if (sum > bar_h) {
        float excess = sum - bar_h;
        std::vector<std::size_t> order(hs.size());
        std::iota(order.begin(), order.end(), 0);
        std::ranges::stable_sort(order, [&](std::size_t a, std::size_t b) { return hs[a] > hs[b]; });
        for (std::size_t idx : order) {
            if (excess <= 0.0f) break;
            const float take = std::min(std::max(hs[idx] - min_h, 0.0f), excess);
            hs[idx] -= take;
            excess -= take;
        }
        sum = std::accumulate(hs.begin(), hs.end(), 0.0f);
        if (sum > bar_h && sum > 0.0f)
            for (float& h : hs) h *= bar_h / sum;
    }
    for (std::size_t k = 0; k < active.size(); ++k) out[active[k]] = hs[k];
    return out;
}

namespace {
std::string strip_trailing(std::string s, bool all_zeros) {
    if (all_zeros) {
        while (!s.empty() && s.back() == '0') s.pop_back();
        if (!s.empty() && s.back() == '.') s.pop_back();
    } else if (s.ends_with(".0")) {
        s.resize(s.size() - 2);
    }
    return s;
}
}  // namespace

std::string fmt_rate(double v) {
    if (!std::isfinite(v) || v <= 0.0) return "0";
    if (v >= 10'000.0) return std::format("{}k", std::llround(v / 1000.0));
    if (v >= 1000.0) return std::format("{:.1f}k", v / 1000.0);
    if (v >= 10.0) return std::format("{}", std::llround(v));
    if (v < 0.01) return "<0.01";
    if (v >= 1.0) return strip_trailing(std::format("{:.1f}", v), false);
    return strip_trailing(std::format("{:.2f}", v), true);
}

std::string fmt_axis_tick(double value, double peak) {
    if (!std::isfinite(value) || value <= 0.0) return "0";
    if (value >= 1000.0 || peak >= 100.0) return fmt_rate(value);
    const double step = peak / 4.0;
    const int decimals = step >= 1.0 ? 0 : step >= 0.1 ? 1 : step >= 0.01 ? 2 : 3;
    return std::format("{:.{}f}", value, decimals);
}

std::vector<AxisTick> x_axis_ticks(std::int64_t range_seconds) {
    const int steps = range_seconds <= 900 ? 3 : 4;
    std::vector<AxisTick> out;
    for (int i = 0; i <= steps; ++i) {
        AxisTick t;
        t.frac = static_cast<float>(i) / static_cast<float>(steps);
        if (i == steps) {
            t.label = "now";
        } else {
            const auto offset = std::llround(static_cast<double>(range_seconds) * (1.0 - static_cast<double>(i) / steps));
            t.label = "-" + format_pulse_span(offset);
        }
        t.anchor = i == 0 ? TickAnchor::Start : i == steps ? TickAnchor::End : TickAnchor::Middle;
        out.push_back(std::move(t));
    }
    return out;
}

std::string model_key(std::string_view model) {
    std::string lower(model);
    std::ranges::transform(lower, lower.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    const auto slash = lower.rfind('/');
    return slash == std::string::npos ? lower : lower.substr(slash + 1);
}

std::string catalog_label_for(const std::map<std::string, std::string>& labels, const std::string& id) {
    if (auto it = labels.find(id); it != labels.end()) return it->second;
    const std::string key = model_key(id);
    // std::map iterates keys in order, so the first match is the smallest key.
    for (const auto& [k, v] : labels)
        if (model_key(k) == key) return v;
    return id;
}

}  // namespace lq
