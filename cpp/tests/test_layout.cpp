#include <doctest.h>

#include <cmath>

#include "core/dates.hpp"
#include "core/layout.hpp"
#include "fixture.hpp"

using namespace lq;

TEST_CASE("column counts") {
    CHECK(column_count(100.0f) == 1);
    CHECK(column_count(720.0f) == 2);
    CHECK(column_count(1080.0f) == 3);
    CHECK(column_count(5000.0f) == 4);
    CHECK(column_count(NAN) == 1);
    CHECK(grid_column_count(1312.0f, false) == 3);
    CHECK(grid_column_count(1312.0f, true) == 5);
    CHECK(grid_column_count(200.0f, true) == 1);
}

TEST_CASE("time since and version labels") {
    CHECK(format_time_since_secs(std::nullopt) == "\xE2\x80\x94");
    CHECK(format_time_since_secs(-3) == "0s ago");
    CHECK(format_time_since_secs(45) == "45s ago");
    CHECK(format_time_since_secs(125) == "2m ago");
    CHECK(format_time_since_secs(7200) == "2h ago");
    const std::int64_t now = 1'767'323'100;  // 2026-01-02T03:05:00Z
    CHECK(time_since_rfc3339("2026-01-02T03:00:00Z", now) == "5m ago");
    CHECK_FALSE(time_since_rfc3339("", now));
    CHECK_FALSE(time_since_rfc3339("bad", now));
    CHECK(version_label("0.13.0") == "v0.13.0");
    CHECK(version_label("v1.2.3") == "v1.2.3");
    CHECK(version_label(LLMQUOTA_VERSION).starts_with('v'));
}

TEST_CASE("cards view helpers") {
    const CardSpec card = test::card_from(
        R"({"id":"claude","label":"CLAUDE","company":"Acme","palette":"orange","shown":true,"aliases":["sonnet","opus"],"windows":[]})");
    CHECK(card_matches_filter(card, ""));
    CHECK(card_matches_filter(card, "cla"));
    CHECK(card_matches_filter(card, "ACME"));
    CHECK(card_matches_filter(card, "OPUS"));
    CHECK_FALSE(card_matches_filter(card, "deepseek"));

    CardSpec off = card;
    off.shown = false;
    Bucket ok = test::mk_bucket("claude-5h", "claude");
    Bucket un = ok;
    un.unavailable = true;
    CHECK(card_data_cell(off, {}) == CardData{"No scraper", false, std::string("hidden")});
    CHECK(card_data_cell(card, {&ok}) == CardData{"No scraper", false, std::nullopt});
    CardSpec keyed = card;
    keyed.raw["data_method"] = "API key";
    CHECK(card_data_cell(keyed, {}) == CardData{"API key", true, std::string("waiting for data")});
    CHECK(card_data_cell(keyed, {&ok, &un}) == CardData{"API key", true, std::nullopt});
    CHECK(card_data_cell(keyed, {&un}).problem.has_value());
    CHECK(card_updated_cell({}, 0) == "\xE2\x80\x94");

    CHECK(orphan_provider_ids({card}, {ok, test::mk_bucket("z", "zeta"), test::mk_bucket("a", "alpha")}) ==
          std::vector<std::string>{"alpha", "zeta"});
    CHECK(available_sort_modes(false).size() == 4);
    CHECK(available_sort_modes(true).size() == 5);
}

TEST_CASE("pulse view range and refresh note") {
    PulseSettingsView ps;
    ps.settings.refresh_seconds = 20;
    ps.settings.view_seconds = 900;
    ps.settings.card_views["claude"] = 3600;
    ps.schedule["claude"] = PulseCardSchedule{60, 300, true};
    CHECK(pulse_view_and_note("claude", &ps) == PulseViewNote{3600, "quiet \xC2\xB7 every 5 min"});
    CHECK(pulse_view_and_note("openai", &ps) == PulseViewNote{900, "refreshing every 20s"});
    CHECK(pulse_view_and_note("openai", nullptr) == PulseViewNote{900, "refreshing every 20s"});
}

TEST_CASE("provider card helpers") {
    Capacity cap;
    cap.spend_usd = 2.5;
    cap.balance_credits = 100.0;
    cap.balance_usd = 4.73;
    CHECK(metered_headline(cap) == MeteredHeadline{MeteredHeadline::Kind::BalanceUsd, 4.73});
    cap.balance_usd.reset();
    CHECK(metered_headline(cap) == MeteredHeadline{MeteredHeadline::Kind::Credits, 100.0});
    cap.balance_credits.reset();
    CHECK(metered_headline(cap) == MeteredHeadline{MeteredHeadline::Kind::SpendUsd, 2.5});
    cap.spend_usd.reset();
    CHECK(metered_headline(cap).kind == MeteredHeadline::Kind::None);
    CHECK(short_model_id("kimi-code/k3") == "k3");
    CHECK(format_short_duration(0) == "0m");
    CHECK(format_short_duration(90'000) == "1d 1h");
    CHECK(format_short_duration(7200) == "2h");
    CHECK(days_ago_label("2026-01-01T00:00:00Z", 1'767'225'600 + 3 * 86'400) == "3d ago");

    auto credit = [](const char* id, std::optional<std::string> exp) {
        UsageResetCredit c;
        c.id = id;
        c.title = id;
        c.expires_at = std::move(exp);
        return c;
    };
    Bucket b1 = test::mk_bucket("w1", "openai");
    b1.reset_credits = {credit("later", "2026-05-01T00:00:00Z"), credit("noexp", std::nullopt)};
    Bucket b2 = b1;
    b2.model_id = "w2";
    b2.reset_credits = {credit("later", "2026-05-01T00:00:00Z"), credit("soon", "2026-04-01T00:00:00Z")};
    const std::vector<Bucket> buckets = {b1, b2};
    std::vector<std::string> ids;
    for (const auto* c : reset_credits_of(buckets)) ids.push_back(c->id);
    CHECK(ids == std::vector<std::string>{"soon", "later", "noexp"});

    const auto cols = table_col_widths(160.0f, true);
    CHECK(cols.total == 160.0f);
    CHECK(cols.model + cols.h1 + cols.h5 + cols.h24 == doctest::Approx(cols.total));
    CHECK(cols.model >= 48.0f);
}

TEST_CASE("pulse popup hover grace and Esc") {
    HoverState s;
    s.step(1.000, true, false, false);
    CHECK(s.open);
    CHECK_FALSE(s.close_at);
    s.step(1.050, false, false, false);
    CHECK(s.open);
    CHECK(*s.close_at == doctest::Approx(1.050 + kLeaveGraceSecs));
    s.step(1.150, false, false, false);
    CHECK(s.open);
    s.step(1.180, true, false, false);
    CHECK_FALSE(s.close_at);
    s.step(2.000, false, false, false);
    CHECK(s.open);
    s.step(2.150, false, false, false);
    CHECK_FALSE(s.open);

    HoverState f;
    f.step(1.0, false, true, false);
    CHECK(f.open);
    f.step(1.1, false, true, true);
    CHECK_FALSE(f.open);
    f.step(1.2, false, true, false);
    CHECK_FALSE(f.open);
    f.step(1.3, false, false, false);
    f.step(1.4, false, true, false);
    CHECK(f.open);

    const auto pos = clamp_pulse_popup_pos(Rect{320, 360, 392, 380}, Rect{0, 0, 400, 400});
    CHECK(pos.x == 400.0f - kPulsePopupWidth - 8.0f);
    CHECK(pos.y == 400.0f - kPulsePopupReserve);
}

TEST_CASE("stale age: only cached or 5+ minute old readings, oldest first") {
    const std::int64_t now = *parse_rfc3339("2026-01-02T03:10:00Z");
    Bucket fresh, old, cached, dead;
    fresh.last_updated = "2026-01-02T03:09:30Z";
    old.last_updated = "2026-01-02T03:02:00Z";
    cached.last_updated = "2026-01-02T03:09:00Z";
    cached.notes = "cached (5 min)";
    dead.last_updated = "2026-01-01T00:00:00Z";
    dead.unavailable = true;
    CHECK_FALSE(stale_age({fresh}, now));
    CHECK(stale_age({fresh, old}, now) == "8m ago");
    CHECK(stale_age({fresh, cached}, now) == "cached \xC2\xB7 1m ago");
    CHECK_FALSE(stale_age({fresh, dead}, now));
}

TEST_CASE("the server's version shows only when it differs") {
    CHECK_FALSE(lq::server_version_mismatch("v0.14.3", std::string("0.14.3")));
    CHECK_FALSE(lq::server_version_mismatch("v0.14.3", std::nullopt));
    CHECK(lq::server_version_mismatch("v0.14.3", std::string("0.14.4")) == "v0.14.4");
}

#include "core/dial.hpp"

TEST_CASE("dials: the arc runs clockwise from the lower left to the lower right") {
    CHECK(lq::dial::angle_at(0.0) == doctest::Approx(135.0));
    CHECK(lq::dial::angle_at(0.5) == doctest::Approx(270.0));  // the top
    CHECK(lq::dial::angle_at(1.0) == doctest::Approx(405.0));
    CHECK(lq::dial::card_columns(1312.0f) == 4);
    CHECK(lq::dial::card_columns(200.0f) == 1);
    CHECK(lq::dial::columns(lq::dial::kCardMinW - 24.0f) == 2);  // two dials side by side
    CHECK(lq::dial::used_pct(22.0) == doctest::Approx(22.0));
    CHECK(lq::dial::used_pct(130.0) == doctest::Approx(100.0));
    CHECK(lq::dial::columns(256.0f) == 2);
    CHECK(lq::dial::columns(60.0f) == 1);
}
