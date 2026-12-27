#include <doctest.h>

#include "core/model.hpp"
#include "fixture.hpp"

using namespace lq;
using lq::test::mk_bucket;

TEST_CASE("fixture: groups, visibility, suppression and order") {
    auto d = parse_dashboard(test::kFixture);
    REQUIRE(d);
    CHECK(d->summary.available.count == 1);
    CHECK(d->alerts.size() == 1);
    REQUIRE(d->summary.top_recommendation);
    CHECK(d->summary.top_recommendation->model_id == "claude-5h");
    auto groups = build_groups(d->cards, d->state.buckets);
    REQUIRE(groups.size() == 3);
    CHECK(groups[0].title == "Claude");
    CHECK(groups[0].console_url == "https://claude.ai");
    REQUIRE(groups[0].rows.size() == 3);
    CHECK(groups[0].rows[0].bucket.model_id == "claude-5h");
    CHECK(groups[0].rows[0].label == "5h session");
    CHECK(groups[0].rows[1].bucket.model_id == "claude-weekly");
    CHECK(groups[0].rows[1].label == "Weekly");
    CHECK(groups[0].rows[2].bucket.model_id == "claude-backup");
    CHECK(groups[1].provider == "gemini");
    CHECK(groups[1].account == "a@example.com");
    CHECK(groups[1].title == "Gemini \xC2\xB7 a@example.com");
    REQUIRE(groups[1].rows.size() == 1);
    CHECK(groups[1].rows[0].bucket.model_id == "gemini-weekly");
    CHECK(groups[2].provider == "orphan");
    CHECK(groups[2].title == "orphan");
    CHECK_FALSE(groups[2].console_url);
    REQUIRE(groups[2].rows.size() == 1);
    CHECK(status_kind(groups[2].rows[0].bucket) == StatusKind::Unavailable);
    CHECK(row_value_text(groups[2].rows[0].bucket) == "no credential");
}

TEST_CASE("parse: empty, partial and invalid bodies") {
    auto empty = parse_dashboard("{}");
    REQUIRE(empty);
    CHECK(empty->cards.empty());
    CHECK_FALSE(empty->pulse_settings);
    CHECK_FALSE(parse_dashboard("<html>bad</html>"));
    CHECK_FALSE(parse_dashboard("[1,2]"));
    auto frac = parse_dashboard(R"({"state":{"usage_pulse":{"providers":[{"provider":"gemini",
        "end_ms":1762000005000,"last_activity_ms":1762000000000.5}]}}})");
    REQUIRE(frac);
    REQUIRE(frac->state.usage_pulse);
    CHECK(frac->state.usage_pulse->providers[0].last_activity_ms == doctest::Approx(1762000000000.5));
}

TEST_CASE("antigravity claude pools sort after gemini pools") {
    const CardSpec spec = test::card_from(
        R"({"id":"gemini","label":"Antigravity","palette":"indigo","order":30,"url":"https://antigravity.google.com","shown":true,"windows":[]})");
    auto mk = [](const char* id, const char* label, double hours) {
        Bucket b = mk_bucket(id, "gemini");
        b.account = "p@example.com";
        b.window_label = label;
        b.display_name = std::string("Antigravity \xC2\xB7 ") + label;
        b.tier_type = "rolling_window";
        b.capacity.limit_window_hours = hours;
        return b;
    };
    const std::vector<Bucket> buckets = {mk("c5", "Claude \xC2\xB7 5h session", 5), mk("cw", "Claude \xC2\xB7 Weekly", 168),
                                         mk("gw", "Gemini \xC2\xB7 Weekly", 168), mk("g5", "Gemini \xC2\xB7 5h session", 5)};
    auto groups = build_groups({spec}, buckets);
    REQUIRE(groups.size() == 1);
    std::vector<std::string> ids;
    for (const auto& r : groups[0].rows) ids.push_back(r.bucket.model_id);
    CHECK(ids == std::vector<std::string>{"g5", "gw", "c5", "cw"});
}

TEST_CASE("build_groups adds pending cards for shown specs without buckets") {
    const auto j = Json::parse(R"([
      {"id":"deepseek","label":"DeepSeek","palette":"sky","url":"https://platform.deepseek.com","shown":true,"windows":[]},
      {"id":"gemini","label":"Gemini","palette":"blue","shown":true,"windows":[]},
      {"id":"hidden-card","label":"Hidden","palette":"zinc","shown":false,"windows":[]}])");
    std::vector<CardSpec> cards;
    for (const auto& c : j) cards.push_back(parse_card(c));
    Bucket g = mk_bucket("gemini-5h", "gemini");
    g.account = "a@example.com";
    auto groups = build_groups(cards, {g});
    REQUIRE(groups.size() == 2);
    CHECK(groups[0].key == "deepseek:");
    CHECK(groups[1].key == "gemini:a@example.com");
    CHECK(groups[0].rows.empty());
    CHECK(groups[0].all_buckets.empty());
    CHECK(groups[0].title == "DeepSeek");
    CHECK(groups[0].palette == "sky");
    CHECK(groups[0].console_url == "https://platform.deepseek.com");
}

TEST_CASE("status precedence and labels") {
    Bucket b = mk_bucket("x-5h", "x");
    CHECK(status_kind(b) == StatusKind::Moderate);
    CHECK(std::string(status_label(status_kind(b))) == "MODERATE");
    b.waste_risk = "CRITICAL";
    CHECK(std::string(status_label(status_kind(b))) == "CRITICAL");
    b.tier_type = "metered";
    CHECK(status_kind(b) == StatusKind::Metered);
    b.info_only = true;
    CHECK(status_kind(b) == StatusKind::Info);
    b.info_only = false;
    b.tier_type = "periodic_fixed";
    b.routing_priority = 999;
    CHECK(status_kind(b) == StatusKind::Cooldown);
    b.unavailable = true;
    CHECK(status_kind(b) == StatusKind::Unavailable);
    Bucket n = mk_bucket("n", "n");
    n.waste_risk = "SOMETHING_NEW";
    CHECK(status_kind(n) == StatusKind::None);
    CHECK(std::string(status_label(StatusKind::None)) == "NONE");
}

TEST_CASE("colours and palette fallback") {
    CHECK(bar_rgb(95.0) == Rgb{220, 38, 38});
    CHECK(bar_rgb(80.0) == Rgb{249, 115, 22});
    CHECK(bar_rgb(60.0) == Rgb{245, 158, 11});
    CHECK(bar_rgb(40.0) == Rgb{14, 165, 233});
    CHECK(bar_rgb(20.0) == Rgb{16, 185, 129});
    CHECK(bar_rgb(0.0) == Rgb{52, 211, 153});
    CHECK(palette_rgb("orange") == Rgb{253, 186, 116});
    CHECK(palette_rgb("blue") == Rgb{147, 197, 253});
    CHECK(palette_rgb("not-a-palette") == Rgb{212, 212, 216});
    CHECK(status_rgb(StatusKind::Critical) == Rgb{245, 158, 11});
    CHECK(status_rgb(StatusKind::Cooldown) == Rgb{239, 68, 68});
    const auto chip = palette_chip_style("orange");
    CHECK(chip.text == Rgb{253, 186, 116});
    CHECK(chip.bg == Rgba{249, 115, 22, 38});
    CHECK(chip.border == Rgba{249, 115, 22, 102});
    const auto m = status_meta(StatusKind::Critical);
    CHECK(std::string(m.label) == "HIGH PRIORITY");
    CHECK(m.accent == Rgb{245, 158, 11});
    CHECK(std::string(status_meta(StatusKind::Moderate).label) == "ACTIVE");
    CHECK(std::string(status_meta(StatusKind::Metered).label) == "METERED STANDBY");
    // The needle turns the band's hue by 120 degrees: green/teal becomes purple.
    const Rgb mc = marker_color(0.0);
    CHECK(mc[2] > mc[1]);
    CHECK(mc[0] > mc[1]);
}

TEST_CASE("classify fallback and value text rules") {
    Bucket b = mk_bucket("foo-5h", "foo");
    CHECK(classify_window(nullptr, b) == "five_hour");
    CHECK(window_label(nullptr, b) == "foo-5h");
    b.window_label = "custom";
    CHECK(window_label(nullptr, b) == "custom");

    Bucket info = mk_bucket("p", "perplexity");
    info.tier_type = "metered";
    info.info_only = true;
    info.notes = "ready";
    info.capacity.balance_count = 25.0;
    info.capacity.balance_unit_label = "queries";
    CHECK(row_value_text(info) == "25 queries");
    CHECK(row_note(info) == "ready");
    info.capacity.balance_count.reset();
    CHECK(row_value_text(info) == "ready");
    CHECK_FALSE(row_note(info));

    Bucket m = mk_bucket("m", "m");
    m.tier_type = "metered";
    m.capacity.balance_usd = 12.34;
    CHECK(row_value_text(m) == "$12.34");
    CHECK(format_usd(0.0) == "$0.00");
    CHECK(format_usd(0.005) == "$0.0050");
    m.capacity.balance_usd.reset();
    m.capacity.balance_credits = 100.0;
    CHECK(row_value_text(m) == "100 credits");
    m.capacity.balance_credits.reset();
    m.capacity.spend_usd = 3.5;
    CHECK(row_value_text(m) == "$3.50 spend");
    CHECK(trim_num(20.0) == "20");
    CHECK(trim_num(20.25) == "20.2");
}

TEST_CASE("countdowns: unknown reset and RFC 3339 offsets") {
    CHECK(format_duration(0) == "now");
    CHECK(format_duration(45) == "45s");
    CHECK(format_duration(600) == "10m");
    CHECK(format_duration(3661) == "1h 1m");
    CHECK(format_duration(90000) == "1d 1h");
    Capacity c;
    c.reset_in_seconds = 10;
    CHECK(format_reset_label(c, 0) == "10s");
    c.reset_unknown = true;
    CHECK(format_reset_label(c, 0) == "unknown");
    c.reset_unknown = false;
    c.resets_at = "2026-01-02T03:04:05Z";
    CHECK(reset_seconds(c, 1'767'323'045 - 3661) == 3661);
    CHECK(format_reset_label(c, 1'767'323'045 - 3661) == "1h 1m");
    c.resets_at = "2026-01-02T05:04:05+02:00";
    CHECK(reset_seconds(c, 1'767'323'045 - 3661) == 3661);
    c.resets_at = "not-a-date";
    CHECK(reset_seconds(c, 0) == 10);

    CHECK(format_hms(0) == "resetting\xE2\x80\xA6");
    CHECK(format_hms(45) == "00:45");
    CHECK(format_hms(3661) == "01:01:01");
    CHECK(format_hms(90'061) == "1d 01:01:01");
    CHECK(countdown_kind(0) == CountdownKind::Expired);
    CHECK(countdown_kind(3599) == CountdownKind::Urgent);
    CHECK(countdown_kind(3600) == CountdownKind::Normal);
}

TEST_CASE("number formatting") {
    CHECK(fmt_tokens(0.0) == "\xE2\x80\x94");
    CHECK(fmt_tokens(500.0) == "500");
    CHECK(fmt_tokens(1234.0) == "1.2k");
    CHECK(fmt_tokens(12'340.0) == "12k");
    CHECK(fmt_tokens(1'234'567.0) == "1.23M");
    CHECK(fmt_tokens(2'500'000'000.0) == "2.50B");
    CHECK(format_credits(1250.0) == "1,250");
    CHECK(format_credits(-1'234'567.0) == "-1,234,567");
    CHECK(format_credits(12.5) == "12.50");
    CHECK(fmt_pct(7.0, 1) == "7.0%");
    CHECK(host_of(std::string("https://www.claude.ai/settings/usage")) == "claude.ai");
    CHECK(host_of(std::string("https://user@Example.COM:8080/x")) == "example.com");
    CHECK(host_of(std::nullopt).empty());
    CHECK(catalog_source_label("mixed") == "API + observed");
    const TokenTally t{1200, 300, 0, 0, 1500, 4};
    const std::string tt = tally_title(t);
    CHECK(tt.find("input 1,200") != std::string::npos);
    CHECK(tt.find("4 records") != std::string::npos);
}

TEST_CASE("sort modes and move_key match the dashboard rules") {
    Bucket plan = mk_bucket("p-w", "plan");
    plan.capacity.used_pct = 20.0;
    plan.capacity.limit_window_hours = 168.0;
    plan.capacity.reset_in_seconds = 168 * 3600 / 4;  // 75% elapsed, 20% used
    Bucket exp = mk_bucket("e-5h", "exp");
    exp.capacity.used_pct = 40.0;
    exp.capacity.limit_window_hours = 5.0;
    exp.capacity.reset_in_seconds = 900;  // 95% elapsed, 60% free
    Bucket met = mk_bucket("m-bal", "met");
    met.tier_type = "metered";
    met.routing_priority = 99;
    met.capacity.balance_usd = 12.0;
    Bucket un = mk_bucket("u-1", "unavail");
    un.unavailable = true;
    un.routing_priority = 999;

    auto groups = build_groups({}, {un, met, plan, exp});
    auto order = [&] {
        std::vector<std::string> out;
        for (const auto& g : groups) out.push_back(g.provider);
        return out;
    };
    sort_groups(groups, SortMode::Availability, {}, {}, 0);
    CHECK(order() == std::vector<std::string>{"plan", "exp", "met", "unavail"});
    sort_groups(groups, SortMode::Underutilized, {}, {}, 0);
    CHECK(order() == std::vector<std::string>{"exp", "plan", "met", "unavail"});
    sort_groups(groups, SortMode::Expiring, {}, {}, 0);
    CHECK(order() == std::vector<std::string>{"exp", "plan", "met", "unavail"});
    sort_groups(groups, SortMode::Custom, {"unavail:", "met:"}, {}, 0);
    CHECK(order() == std::vector<std::string>{"unavail", "met", "exp", "plan"});

    const std::vector<std::string> keys = {"a:", "b:", "c:"};
    CHECK(move_key(keys, "c:", "a:") == std::vector<std::string>{"c:", "a:", "b:"});
    CHECK(move_key(keys, "a:", "c:") == std::vector<std::string>{"b:", "c:", "a:"});
    CHECK_FALSE(move_key(keys, "a:", "a:"));
    CHECK_FALSE(move_key(keys, "missing:", "a:"));
    CHECK(sort_mode_from("expiring") == SortMode::Expiring);
    CHECK(sort_mode_from("bogus") == SortMode::Alpha);
}

TEST_CASE("window display, lead bucket, next pick and elapsed clock") {
    const CardSpec spec = test::card_from(R"({
      "id": "claude", "label": "Claude", "palette": "orange", "url": "https://www.claude.ai/settings/usage",
      "aliases": ["sonnet"],
      "windows": [
        {"id": "c-5h", "label": "5h session", "kind": "five_hour", "tier": "rolling_window", "hours": 5, "display": "percent"},
        {"id": "c-extra", "label": "Extra", "kind": "metered", "tier": "metered", "display": "currency"},
        {"id": "c-monthly", "label": "Plan allowance", "kind": "monthly", "optional": true, "display": "percent"}
      ],
      "usage": {"logs": "claude"}})");
    CHECK(spec.aliases == std::vector<std::string>{"sonnet"});
    CHECK(spec.windows[1].tier == "metered");
    CHECK_FALSE(spec.windows[1].hours);
    CHECK(spec.windows[2].optional == true);
    CHECK(spec.raw["usage"]["logs"] == "claude");

    Bucket b5 = mk_bucket("c-5h", "claude");
    b5.routing_priority = 999;
    b5.capacity.reset_in_seconds = 9000;
    Bucket bm = mk_bucket("c-extra", "claude");
    bm.tier_type = "metered";
    bm.routing_priority = 99;
    CHECK(display_of(&spec, b5) == "percent");
    CHECK(display_of(&spec, bm) == "currency");
    CHECK(describe_window(&spec, b5).find("Rolling session allowance") != std::string::npos);
    CHECK(*bar_elapsed_pct(&spec, b5, 0) == doctest::Approx(50.0));
    const std::vector<Bucket> buckets = {bm, b5};
    CHECK(has_plan_buckets(buckets));
    CHECK(lead_bucket(buckets)->model_id == "c-5h");
    CHECK(is_next_pick(b5, &b5));
    CHECK_FALSE(is_next_pick(bm, &b5));
    CHECK_FALSE(is_next_pick(b5, nullptr));
}

TEST_CASE("card shown body keeps the full spec") {
    const CardSpec card = test::card_from(R"({
      "id": "claude", "label": "Claude", "company": "Anthropic",
      "url": "https://claude.ai/settings/usage", "website": "https://anthropic.com",
      "palette": "orange", "order": 10, "aliases": ["sonnet", "opus"], "shown": true, "enabled": true,
      "billing": { "cycle": "monthly", "date": "2026-01-15", "note": "Max" },
      "windows": [
        { "id": "c-5h", "label": "5h session", "kind": "five_hour", "tier": "rolling_window", "hours": 5, "display": "percent" },
        { "id": "c-extra", "label": "Extra", "display": "" }
      ],
      "usage": { "logs": "claude", "catalog": "observed" },
      "agent": { "harness": "claude-code", "serves": ["claude-sonnet"] },
      "notes": "Primary subscription"})");
    auto body = build_card_shown_body("claude", card, false);
    REQUIRE(body);
    CHECK((*body)["id"] == "claude");
    CHECK((*body)["shown"] == false);
    CHECK_FALSE(body->contains("enabled"));
    CHECK((*body)["order"] == 10);
    CHECK((*body)["aliases"] == Json::array({"sonnet", "opus"}));
    CHECK((*body)["billing"]["note"] == "Max");
    CHECK((*body)["windows"][0]["kind"] == "five_hour");
    CHECK((*body)["windows"][1]["kind"] == "other");
    CHECK((*body)["windows"][1]["display"] == "percent");
    CHECK((*body)["agent"]["harness"] == "claude-code");

    CardSpec blank = test::card_from(R"({"id":"x","label":"X"})");
    auto sanitized = build_card_shown_body("x", blank, false);
    REQUIRE(sanitized);
    CHECK((*sanitized)["palette"] == "zinc");
    CHECK((*sanitized)["windows"].is_array());
    blank.label.clear();
    CHECK_FALSE(build_card_shown_body("x", blank, false));
}

TEST_CASE("short token counts, aliases and status bar colors") {
    CHECK(fmt_tokens_short(170'030'000.0) == "170M");
    CHECK(fmt_tokens_short(18'970'000.0) == "19.0M");
    CHECK(fmt_tokens_short(1'210'000.0) == "1.21M");
    CHECK(fmt_tokens_short(483'000.0) == fmt_tokens(483'000.0));
    auto ps = parse_dashboard(R"({"state":{"generated_at":"2026-01-02T03:00:00Z","buckets":[]},"pulse_settings":{"settings":
        {"account_aliases":{"gemini":{"you@example.com":"Work","x":5},"deepseek":{"":"  "}}},"schedule":{}}})");
    REQUIRE(ps);
    REQUIRE(ps->pulse_settings);
    CHECK(ps->pulse_settings->settings.alias("gemini", std::string("you@example.com")) == "Work");
    CHECK_FALSE(ps->pulse_settings->settings.alias("gemini", std::string("x")));
    CHECK_FALSE(ps->pulse_settings->settings.alias("deepseek", std::nullopt));
    CHECK(status_bar_stops(StatusKind::Cooldown).first == status_bar_stops(StatusKind::Cooldown).first);
    CHECK(status_bar_stops(StatusKind::Metered) != status_bar_stops(StatusKind::Moderate));
}
