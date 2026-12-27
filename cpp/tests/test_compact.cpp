#include <doctest.h>

#include "core/compact.hpp"

using namespace lq;

namespace {
Bucket bucket(const char* provider, const char* id, const char* label, double hours, double used) {
    Bucket b;
    b.model_id = id;
    b.provider = provider;
    b.display_name = label;
    b.window_label = label;
    b.tier_type = "rolling_window";
    b.capacity.used_pct = used;
    b.capacity.reset_in_seconds = 3600;
    b.capacity.limit_window_hours = hours;
    return b;
}
}  // namespace

TEST_CASE("compact row: 5h and weekly with tones") {
    const auto groups = build_groups({}, {bucket("p", "p-wk", "Weekly", 168, 95), bucket("p", "p-5h", "5h session", 5, 71)});
    const RowSummary s = row_summary(nullptr, groups.at(0), 0);
    REQUIRE(s.values.size() == 2);
    CHECK(s.values[0].tag == "5h");
    CHECK(s.values[0].text == "71%");
    CHECK(s.values[0].tone == RowTone::Warn);
    CHECK(s.values[1].tag == "wk");
    CHECK(s.values[1].tone == RowTone::Danger);
}

TEST_CASE("compact row: pools, metered balance and unavailable") {
    const auto pools = build_groups({}, {bucket("g", "g-pro", "Gemini 2.5 Pro", 24, 10), bucket("g", "g-flash", "Gemini 2.5 Flash", 24, 20)});
    const RowSummary s = row_summary(nullptr, pools.at(0), 0);
    REQUIRE(s.values.size() == 2);
    CHECK(((s.values[0].tag == "Pro" && s.values[1].tag == "Flash") || (s.values[0].tag == "Flash" && s.values[1].tag == "Pro")));

    Bucket m = bucket("d", "d-bal", "Balance", 0, 0);
    m.tier_type = "metered";
    m.capacity.balance_usd = 3.18;
    const RowSummary ms = row_summary(nullptr, build_groups({}, {m}).at(0), 0);
    REQUIRE(ms.values.size() == 1);
    CHECK(ms.values[0].text == "$3.18");
    CHECK(ms.values[0].tone == RowTone::Money);

    Bucket dead = bucket("x", "x-5h", "5h", 5, 0);
    dead.unavailable = true;
    const auto dg = build_groups({}, {dead});
    CHECK(row_summary(nullptr, dg.at(0), 0).unavailable);
    CHECK(fully_unavailable(dg.at(0)));
}

TEST_CASE("compact row: distinct words") {
    CHECK(distinct_words("Gemini \xC2\xB7 Gemini 2.5 Pro", "Gemini \xC2\xB7 Gemini 2.5 Flash") == std::pair<std::string, std::string>{"Pro", "Flash"});
    CHECK(distinct_words("Same", "Same") == std::pair<std::string, std::string>{});
}
