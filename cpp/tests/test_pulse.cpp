#include <doctest.h>

#include <numeric>

#include "core/pulse.hpp"

using namespace lq;

TEST_CASE("bar segments keep stack order, minimums and the total") {
    auto hs = bar_segment_heights(1.0, 100.0, 10'000.0, 20.0f, 1.5f);
    for (float h : hs) CHECK(h >= 1.5f - 0.01f);
    CHECK(hs[0] + hs[1] + hs[2] <= 20.0f + 0.01f);
    CHECK(hs[2] > hs[1]);
    CHECK(hs[1] >= hs[0]);
    auto single = bar_segment_heights(0.0, 50.0, 0.0, 12.0f, 1.5f);
    CHECK(single[0] == 0.0f);
    CHECK(single[1] == doctest::Approx(12.0f));
    CHECK(single[2] == 0.0f);
    auto tiny = bar_segment_heights(10.0, 10.0, 10.0, 3.0f, 1.5f);
    for (float h : tiny) CHECK(h >= 1.0f - 0.01f);
    CHECK(tiny[0] + tiny[1] + tiny[2] <= 3.0f + 0.01f);
    CHECK(bar_segment_heights(1, 1, 1, 0.0f, 1.5f) == std::array<float, 3>{});
}

TEST_CASE("rates and axis ticks match the JS boundaries") {
    CHECK(fmt_rate(0.0) == "0");
    CHECK(fmt_rate(-5.0) == "0");
    CHECK(fmt_rate(0.005) == "<0.01");
    CHECK(fmt_rate(0.5) == "0.5");
    CHECK(fmt_rate(0.25) == "0.25");
    CHECK(fmt_rate(1.0) == "1");
    CHECK(fmt_rate(2.4) == "2.4");
    CHECK(fmt_rate(10.4) == "10");
    CHECK(fmt_rate(1234.0) == "1.2k");
    CHECK(fmt_rate(10'000.0) == "10k");
    CHECK(fmt_axis_tick(0.0, 0.4) == "0");
    CHECK(fmt_axis_tick(0.1, 0.4) == "0.1");
    CHECK(fmt_axis_tick(25.0, 100.0) == "25");

    auto labels = [](std::int64_t r) {
        std::vector<std::string> out;
        for (const auto& t : x_axis_ticks(r)) out.push_back(t.label);
        return out;
    };
    CHECK(labels(900) == std::vector<std::string>{"-15m", "-10m", "-5m", "now"});
    CHECK(labels(3600) == std::vector<std::string>{"-1h", "-45m", "-30m", "-15m", "now"});
    const auto t = x_axis_ticks(3600);
    CHECK(t[0].anchor == TickAnchor::Start);
    CHECK(t[2].anchor == TickAnchor::Middle);
    CHECK(t[4].anchor == TickAnchor::End);
}

TEST_CASE("views, labels and keys") {
    CHECK(format_pulse_view(900) == "15 min");
    CHECK(format_pulse_view(3600) == "1 hour");
    CHECK(format_pulse_view(28'800) == "8 hours");
    CHECK(format_pulse_refresh(20) == "20s");
    CHECK(format_pulse_refresh(300) == "5 min");
    CHECK(format_pulse_refresh(90) == "1.5 min");
    CHECK(pulse_key("claude", std::nullopt) == "claude");
    CHECK(pulse_key("claude", std::string("a@b")) == std::string("claude\0a@b", 10));

    UsagePulseProvider p;
    p.provider = "claude";
    p.models = {{"claude-sonnet", {0.0, 150.0}, {0.0, 30.0}, {0.0, 0.0}}};
    p.views = {{3'600'000, 60'000, 0, {{"claude-opus", {600.0}, {0.0}, {0.0}}}}};
    auto v15 = select_pulse_view(p, 900);
    CHECK(v15.buckets.size() == 60);
    CHECK(v15.totals.total == 180.0);
    CHECK(v15.peak_tok_per_sec == doctest::Approx(12.0));
    auto v1h = select_pulse_view(p, 3600);
    CHECK(v1h.totals.total == 600.0);
    CHECK(v1h.peak_tok_per_sec == doctest::Approx(10.0));
    CHECK(select_pulse_view(p, 28'800).totals.total == 0.0);

    std::map<std::string, std::string> labels = {{"k3", "Kimi K3"}};
    CHECK(catalog_label_for(labels, "kimi-code/k3") == "Kimi K3");
    CHECK(catalog_label_for(labels, "unknown") == "unknown");
    CHECK(model_key("Kimi-Code/K3") == "k3");
}

TEST_CASE("range seconds hold when a model has more buckets than nominal") {
    UsagePulseProvider p;
    p.models = {{"claude-sonnet", std::vector<double>(75, 10.0), std::vector<double>(75, 5.0), std::vector<double>(75, 0.0)}};
    p.views = {{3'600'000, 60'000, 0, {{"claude-opus", std::vector<double>(72, 60.0), std::vector<double>(72, 0.0), std::vector<double>(72, 0.0)}}}};
    auto v15 = select_pulse_view(p, 900);
    CHECK(v15.buckets.size() == 75);
    CHECK(v15.range_seconds == 900);
    auto v1h = select_pulse_view(p, 3600);
    CHECK(v1h.buckets.size() == 72);
    CHECK(v1h.range_seconds == 3600);

    PulseView view = build_pulse_view({}, 15'000, 75);
    view.range_seconds = 900;
    CHECK(effective_range_seconds(view) == 900);
    view.range_seconds = 0;
    CHECK(effective_range_seconds(view) == 1125);
}

TEST_CASE("top models: busiest four, busiest first") {
    PulseView view;
    for (auto [m, t] : {std::pair{"a", 10.0}, {"b", 0.0}, {"c", 50.0}, {"d", 30.0}, {"e", 40.0}, {"f", 20.0}})
        view.models.push_back(PulseModelStat{m, t});
    std::vector<std::string> ids;
    for (const auto* m : top_models(view)) ids.push_back(m->model);
    CHECK(ids == std::vector<std::string>{"c", "e", "d", "f"});
}

TEST_CASE("custom graph views crop the next longer grid") {
    auto series = [](std::size_t n) {
        std::vector<double> v(n);
        std::iota(v.begin(), v.end(), 1.0);
        return v;
    };
    auto model = [&](std::size_t n) { return UsagePulseModel{"m", series(n), series(n), series(n)}; };
    UsagePulseProvider p;
    p.provider = "x";
    p.models = {model(60)};
    p.views = {UsagePulseView{28'800'000, 480'000, 0, {model(60)}}};
    const auto five = select_pulse_view(p, 300);
    CHECK(five.buckets.size() == 20);
    CHECK(five.range_seconds == 300);
    CHECK(five.buckets[0].output == 41.0);
    const auto two_h = select_pulse_view(p, 7200);
    CHECK(two_h.buckets.size() == 15);
    CHECK(two_h.bucket_ms == 480'000);
    CHECK(two_h.buckets[14].cached == 60.0);
    CHECK(format_pulse_view(5400) == "90 min");
    CHECK(format_pulse_view(7200) == "2 hours");
    const auto half_day = select_pulse_view(p, 43'200);  // no 24-hour grid
    CHECK(half_day.buckets.size() == 30);
    CHECK(half_day.totals.total == 0.0);
}
