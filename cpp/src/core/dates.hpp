// Timestamps and calendar dates: RFC 3339 parsing, local dates and the
// renewal rules of src/lib/renewal.ts (exact provider date, declared billing
// anchor rolled forward, or an estimate).
#pragma once

#include <chrono>
#include <cstdint>
#include <functional>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "core/model.hpp"

namespace lq {

using Date = std::chrono::year_month_day;

// Epoch seconds of an RFC 3339 timestamp (`T`, `t` or space; fraction
// optional; `Z`, `z`, `±HH:MM` or `±HHMM`). Nullopt when it does not parse.
std::optional<std::int64_t> parse_rfc3339(std::string_view s);

// Maps epoch seconds to the calendar date (and time) shown to the user.
struct Zone {
    std::function<std::int64_t(std::int64_t epoch)> offset_seconds;

    static Zone local();
    static Zone fixed(std::int64_t offset_seconds);

    Date date_of(std::int64_t epoch) const;
    // "YYYY-MM-DD HH:MM:SS" in this zone.
    std::string datetime_of(std::int64_t epoch) const;
};

Date today_local();
std::optional<Date> parse_ymd(std::string_view s);  // strict YYYY-MM-DD
std::int64_t days_between(Date from, Date to);       // to - from
std::string month_abbrev(Date d);
std::string weekday_abbrev(Date d);
// "Dec 8" this year, "Jan 5, 2027" otherwise.
std::string short_date(Date date, Date today);
// "Tue, Mar 20, 2026"
std::string full_date(Date date);

std::optional<Date> next_renewal(std::string_view cycle, std::string_view date, Date today);

struct ResolvedRenewal {
    Date date;
    std::optional<std::string> cycle;
    std::optional<bool> auto_renew;
    std::optional<std::string> plan;
    std::string_view source;  // "provider_api", "declared" or "derived"
    std::optional<std::string> note;

    bool operator==(const ResolvedRenewal&) const = default;
};

std::optional<ResolvedRenewal> resolve_renewal(const std::vector<Bucket>& buckets, const CardBilling* billing,
                                               Date today, const Zone& zone = Zone::local());

}  // namespace lq
