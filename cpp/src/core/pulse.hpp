// Token-rate pulse: per-card stacked sparkline data, built from the snapshot's
// usage_pulse (docs/usage.md, pulse grid).
#pragma once

#include <array>
#include <cstdint>
#include <map>
#include <string>
#include <string_view>
#include <vector>

#include "core/model.hpp"

namespace lq {

inline constexpr std::uint64_t kPulseBucketMs = 15'000;
inline constexpr std::size_t kPulseBuckets = 60;
inline constexpr std::array<std::int64_t, 4> kPulseViewOptions = {900, 3600, 28'800, 86'400};
inline constexpr std::array<std::int64_t, 5> kPulseRefreshOptions = {10, 20, 60, 120, 300};
// Custom graph views: 5 minutes to the 24 hours of history kept; refresh
// rates the API accepts.
inline constexpr std::int64_t kPulseViewMin = 300, kPulseViewMax = 86'400;
inline constexpr std::int64_t kPulseRefreshMin = 10, kPulseRefreshMax = 300;

struct PulseStackSpec {
    const char* key;
    const char* label;
    Rgb rgb;
};
// Okabe-Ito colours, bottom to top.
inline constexpr std::array<PulseStackSpec, 3> kPulseStackSpecs = {{
    {"output", "Output", {0xE6, 0x9F, 0x00}},
    {"uncached", "Uncached in", {0x56, 0xB4, 0xE9}},
    {"cached", "Cached in", {0x00, 0x9E, 0x73}},
}};

struct PulseBucketStat {
    double cached = 0, output = 0, uncached = 0, total = 0;
};

struct PulseModelStat {
    std::string model;
    double total = 0, peak = 0, cached = 0, output = 0, uncached = 0;
};

struct PulseTotals {
    double cached = 0, output = 0, uncached = 0, total = 0;
};

struct PulseView {
    std::vector<PulseBucketStat> buckets;
    std::vector<PulseModelStat> models;
    double peak = 0, peak_tok_per_sec = 0, now_tok_per_sec = 0;
    PulseTotals totals;
    std::uint64_t bucket_ms = kPulseBucketMs;
    std::int64_t range_seconds = 900;
};

enum class TickAnchor { Start, Middle, End };
struct AxisTick {
    float frac;
    std::string label;
    TickAnchor anchor;
};

std::string pulse_key(std::string_view provider, const std::optional<std::string>& account);
std::string format_pulse_view(std::int64_t seconds);
std::string format_pulse_span(std::int64_t seconds);
std::string format_pulse_refresh(std::int64_t seconds);

struct PulseRange {
    std::uint64_t range_ms, bucket_ms;
    std::size_t buckets;
};

PulseView build_pulse_view(const std::vector<UsagePulseModel>& models, std::uint64_t bucket_ms, std::size_t bucket_count);
PulseView select_pulse_view(const UsagePulseProvider& pulse, std::int64_t view_seconds);
std::int64_t effective_range_seconds(const PulseView& view);
// The four busiest models, busiest first.
std::vector<const PulseModelStat*> top_models(const PulseView& view);

// Segment heights for [output, uncached, cached], bottom to top: square-root
// weighted so small bands stay visible, each at least `min_segment` tall.
std::array<float, 3> bar_segment_heights(double output, double uncached, double cached, float bar_h, float min_segment);

std::string fmt_rate(double tok_per_sec);
std::string fmt_axis_tick(double value, double peak);
std::vector<AxisTick> x_axis_ticks(std::int64_t range_seconds);

std::string model_key(std::string_view model);
std::string catalog_label_for(const std::map<std::string, std::string>& labels, const std::string& id);

}  // namespace lq
