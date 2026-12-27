#include <doctest.h>

#include "core/dates.hpp"
#include "fixture.hpp"

using namespace lq;
using std::chrono::day;
using std::chrono::month;
using std::chrono::year;

namespace {
Date ymd(int y, unsigned m, unsigned d) { return Date{year{y}, month{m}, day{d}}; }
}  // namespace

TEST_CASE("RFC 3339 parser") {
    CHECK(parse_rfc3339("1970-01-01T00:00:00Z") == 0);
    CHECK(parse_rfc3339("2026-01-02T03:04:05Z") == 1'767'323'045);
    CHECK(parse_rfc3339("2026-01-02T05:04:05+02:00") == 1'767'323'045);
    CHECK(parse_rfc3339("2026-01-02T05:04:05+0200") == 1'767'323'045);
    CHECK(parse_rfc3339("2026-01-02T03:04:05.123Z") == 1'767'323'045);
    CHECK(parse_rfc3339("2026-01-02 03:04:05z") == 1'767'323'045);
    CHECK(parse_rfc3339("2026-01-01T22:04:05-05:00") == 1'767'323'045);
    CHECK_FALSE(parse_rfc3339("not-a-date"));
    CHECK_FALSE(parse_rfc3339("2026-01-02T03:04:05"));       // no offset
    CHECK_FALSE(parse_rfc3339("2026-02-30T03:04:05Z"));      // no such day
    CHECK_FALSE(parse_rfc3339("2026-01-02T03:04:05Zjunk"));
}

TEST_CASE("zones, dates and formatting") {
    const std::int64_t early = *parse_rfc3339("2026-03-20T02:00:00Z");
    CHECK(Zone::fixed(0).date_of(early) == ymd(2026, 3, 20));
    CHECK(Zone::fixed(-5 * 3600).date_of(early) == ymd(2026, 3, 19));
    const std::int64_t late = *parse_rfc3339("2026-03-20T22:00:00Z");
    CHECK(Zone::fixed(3 * 3600).date_of(late) == ymd(2026, 3, 21));
    CHECK(Zone::fixed(0).datetime_of(1'767'323'045) == "2026-01-02 03:04:05");
    CHECK(static_cast<int>(today_local().year()) >= 1970);

    const Date today = ymd(2026, 3, 15);
    CHECK(short_date(ymd(2026, 12, 8), today) == "Dec 8");
    CHECK(short_date(ymd(2027, 1, 5), today) == "Jan 5, 2027");
    CHECK(full_date(ymd(2026, 3, 20)) == "Fri, Mar 20, 2026");
    CHECK(days_between(today, ymd(2026, 3, 18)) == 3);
    CHECK(parse_ymd(" 2026-02-28 ") == ymd(2026, 2, 28));
    CHECK_FALSE(parse_ymd("2026-2-28"));
}

TEST_CASE("next renewal rolls the declared anchor forward") {
    const Date today = ymd(2026, 3, 15);
    CHECK(next_renewal("monthly", "2026-01-31", today) == ymd(2026, 3, 31));
    CHECK(next_renewal("weekly", "2026-03-01", today) == ymd(2026, 3, 15));
    CHECK(next_renewal("annual", "2025-02-28", today) == ymd(2027, 2, 28));
    CHECK(next_renewal("monthly", "2026-04-02", today) == ymd(2026, 4, 2));
    CHECK_FALSE(next_renewal("monthly", "2026-02-31", today));
}

TEST_CASE("renewal precedence: provider date, then declared billing, then estimate") {
    const Date today = ymd(2026, 3, 15);
    Bucket derived = test::mk_bucket("w", "claude");
    derived.renewal = QuotaRenewal{"2026-04-01T00:00:00Z", std::nullopt, std::nullopt, std::nullopt, "derived", std::nullopt};
    const CardBilling bill{"monthly", "2026-02-10", "Max"};
    auto dec = resolve_renewal({derived}, &bill, today, Zone::fixed(0));
    REQUIRE(dec);
    CHECK(dec->source == "declared");
    CHECK(dec->date == ymd(2026, 4, 10));
    CHECK(dec->note == "Max");

    Bucket exact = derived;
    exact.renewal = QuotaRenewal{"2026-03-20T00:00:00Z", "monthly", std::nullopt, std::nullopt, "provider_api", std::nullopt};
    auto r = resolve_renewal({exact}, &bill, today, Zone::fixed(0));
    REQUIRE(r);
    CHECK(r->source == "provider_api");
    CHECK(r->date == ymd(2026, 3, 20));

    auto est = resolve_renewal({derived}, nullptr, today, Zone::fixed(0));
    REQUIRE(est);
    CHECK(est->source == "derived");
    CHECK_FALSE(resolve_renewal({test::mk_bucket("x", "y")}, nullptr, today));
}

TEST_CASE("renewal dates follow the local zone") {
    const Date today = ymd(2026, 3, 15);
    Bucket pos = test::mk_bucket("w", "claude");
    pos.renewal = QuotaRenewal{"2026-03-20T01:30:00+02:00", std::nullopt, std::nullopt, std::nullopt, "provider_api", std::nullopt};
    CHECK(resolve_renewal({pos}, nullptr, today, Zone::fixed(-5 * 3600))->date == ymd(2026, 3, 19));
    CHECK(resolve_renewal({pos}, nullptr, today, Zone::fixed(3 * 3600))->date == ymd(2026, 3, 20));
    Bucket neg = test::mk_bucket("w", "claude");
    neg.renewal = QuotaRenewal{"2026-03-20T22:00:00-05:00", std::nullopt, std::nullopt, std::nullopt, "provider_api", std::nullopt};
    CHECK(resolve_renewal({neg}, nullptr, today, Zone::fixed(2 * 3600))->date == ymd(2026, 3, 21));
    CHECK(resolve_renewal({neg}, nullptr, today, Zone::fixed(-5 * 3600))->date == ymd(2026, 3, 20));
}
