#include "core/dates.hpp"

#include <algorithm>
#include <array>
#include <cctype>
#include <ctime>
#include <format>

namespace lq {

namespace {
using namespace std::chrono;

bool digits(std::string_view s, std::size_t pos, std::size_t n, int& out) {
    if (pos + n > s.size()) return false;
    int v = 0;
    for (std::size_t i = pos; i < pos + n; ++i) {
        if (!std::isdigit(static_cast<unsigned char>(s[i]))) return false;
        v = v * 10 + (s[i] - '0');
    }
    out = v;
    return true;
}

std::int64_t epoch_of(const year_month_day& d) { return sys_days(d).time_since_epoch().count() * 86'400LL; }
}  // namespace

std::optional<std::int64_t> parse_rfc3339(std::string_view s) {
    int y, mo, d, h, mi, sec;
    if (!digits(s, 0, 4, y) || s.size() < 19 || s[4] != '-' || !digits(s, 5, 2, mo) || s[7] != '-' ||
        !digits(s, 8, 2, d) || (s[10] != 'T' && s[10] != 't' && s[10] != ' ') || !digits(s, 11, 2, h) ||
        s[13] != ':' || !digits(s, 14, 2, mi) || s[16] != ':' || !digits(s, 17, 2, sec))
        return std::nullopt;
    const year_month_day date{year{y}, month{static_cast<unsigned>(mo)}, day{static_cast<unsigned>(d)}};
    if (!date.ok() || h > 23 || mi > 59 || sec > 60) return std::nullopt;
    std::size_t pos = 19;
    if (pos < s.size() && s[pos] == '.') {
        const std::size_t start = ++pos;
        while (pos < s.size() && std::isdigit(static_cast<unsigned char>(s[pos]))) ++pos;
        if (pos == start) return std::nullopt;
    }
    if (pos >= s.size()) return std::nullopt;
    std::int64_t offset = 0;
    if (s[pos] == 'Z' || s[pos] == 'z') {
        ++pos;
    } else if (s[pos] == '+' || s[pos] == '-') {
        const int sign = s[pos] == '-' ? -1 : 1;
        int oh, om;
        if (!digits(s, pos + 1, 2, oh)) return std::nullopt;
        std::size_t mpos = pos + 3;
        if (mpos < s.size() && s[mpos] == ':') ++mpos;
        if (!digits(s, mpos, 2, om) || oh > 23 || om > 59) return std::nullopt;
        offset = sign * (oh * 3600LL + om * 60LL);
        pos = mpos + 2;
    } else {
        return std::nullopt;
    }
    if (pos != s.size()) return std::nullopt;
    return epoch_of(date) + h * 3600LL + mi * 60LL + sec - offset;
}

Zone Zone::local() {
    return Zone{[](std::int64_t epoch) {
        const std::time_t t = static_cast<std::time_t>(epoch);
        std::tm tm{};
#ifdef _WIN32
        localtime_s(&tm, &t);
#else
        localtime_r(&t, &tm);
#endif
        const year_month_day d{year{tm.tm_year + 1900}, month{static_cast<unsigned>(tm.tm_mon + 1)},
                               day{static_cast<unsigned>(tm.tm_mday)}};
        return epoch_of(d) + tm.tm_hour * 3600LL + tm.tm_min * 60LL + tm.tm_sec - epoch;
    }};
}

Zone Zone::fixed(std::int64_t offset_seconds) {
    return Zone{[offset_seconds](std::int64_t) { return offset_seconds; }};
}

namespace {
std::int64_t floor_div(std::int64_t a, std::int64_t b) { return a / b - ((a % b != 0) && ((a < 0) != (b < 0))); }
}  // namespace

Date Zone::date_of(std::int64_t epoch) const {
    const std::int64_t local = epoch + offset_seconds(epoch);
    return Date{sys_days{days{floor_div(local, 86'400)}}};
}

std::string Zone::datetime_of(std::int64_t epoch) const {
    const std::int64_t local = epoch + offset_seconds(epoch);
    const Date d = date_of(epoch);
    const std::int64_t secs = local - floor_div(local, 86'400) * 86'400;
    return std::format("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", static_cast<int>(d.year()),
                       static_cast<unsigned>(d.month()), static_cast<unsigned>(d.day()), secs / 3600,
                       (secs % 3600) / 60, secs % 60);
}

Date today_local() {
    return Zone::local().date_of(duration_cast<seconds>(system_clock::now().time_since_epoch()).count());
}

std::optional<Date> parse_ymd(std::string_view raw) {
    std::string_view s = raw;
    while (!s.empty() && std::isspace(static_cast<unsigned char>(s.front()))) s.remove_prefix(1);
    while (!s.empty() && std::isspace(static_cast<unsigned char>(s.back()))) s.remove_suffix(1);
    int y, m, d;
    if (s.size() != 10 || s[4] != '-' || s[7] != '-' || !digits(s, 0, 4, y) || !digits(s, 5, 2, m) ||
        !digits(s, 8, 2, d))
        return std::nullopt;
    const Date date{year{y}, month{static_cast<unsigned>(m)}, day{static_cast<unsigned>(d)}};
    return date.ok() ? std::optional(date) : std::nullopt;
}

std::int64_t days_between(Date from, Date to) { return (sys_days(to) - sys_days(from)).count(); }

std::string month_abbrev(Date d) {
    static constexpr std::array<const char*, 12> names = {"Jan", "Feb", "Mar", "Apr", "May", "Jun",
                                                          "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"};
    return names[(static_cast<unsigned>(d.month()) + 11) % 12];
}

std::string weekday_abbrev(Date d) {
    static constexpr std::array<const char*, 7> names = {"Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"};
    return names[weekday{sys_days(d)}.c_encoding()];
}

std::string short_date(Date date, Date today) {
    const unsigned dd = static_cast<unsigned>(date.day());
    if (date.year() == today.year()) return std::format("{} {}", month_abbrev(date), dd);
    return std::format("{} {}, {}", month_abbrev(date), dd, static_cast<int>(date.year()));
}

std::string full_date(Date date) {
    return std::format("{}, {} {}, {}", weekday_abbrev(date), month_abbrev(date), static_cast<unsigned>(date.day()),
                       static_cast<int>(date.year()));
}

namespace {
std::optional<Date> add_months(Date base, int months_to_add) {
    const year_month ym = year_month{base.year(), base.month()} + months{months_to_add};
    const day last_day = year_month_day_last{ym.year(), month_day_last{ym.month()}}.day();
    const Date out{ym.year(), ym.month(), std::min(base.day(), last_day)};
    return out.ok() ? std::optional(out) : std::nullopt;
}
}  // namespace

std::optional<Date> next_renewal(std::string_view cycle, std::string_view date, Date today) {
    const auto anchor = parse_ymd(date);
    if (!anchor) return std::nullopt;
    if (sys_days(*anchor) >= sys_days(today)) return anchor;
    if (cycle == "weekly") {
        const std::int64_t diff = days_between(*anchor, today);
        const std::int64_t weeks = (diff + 6) / 7;
        return Date{sys_days(*anchor) + days{weeks * 7}};
    }
    const int step = cycle == "annual" ? 12 : 1;
    for (int k = 1; k <= 1200; ++k) {
        const auto candidate = add_months(*anchor, k * step);
        if (!candidate) return std::nullopt;
        if (sys_days(*candidate) >= sys_days(today)) return candidate;
    }
    return std::nullopt;
}

std::optional<ResolvedRenewal> resolve_renewal(const std::vector<Bucket>& buckets, const CardBilling* billing,
                                               Date today, const Zone& zone) {
    std::vector<std::pair<const QuotaRenewal*, Date>> reported;
    for (const Bucket& b : buckets)
        if (b.renewal)
            if (auto t = parse_rfc3339(b.renewal->at)) reported.emplace_back(&*b.renewal, zone.date_of(*t));

    for (const auto& [r, date] : reported)
        if (r->source == "provider_api")
            return ResolvedRenewal{date, r->cycle, r->auto_renew, r->plan, "provider_api", r->note};

    if (billing)
        if (auto next = next_renewal(billing->cycle, billing->date, today))
            return ResolvedRenewal{*next, billing->cycle, std::nullopt, std::nullopt, "declared", billing->note};

    if (reported.empty()) return std::nullopt;
    const auto& [est, date] = reported.front();
    const std::string_view source = est->source == "declared"       ? "declared"
                                    : est->source == "provider_api" ? "provider_api"
                                                                    : "derived";
    return ResolvedRenewal{date, est->cycle, est->auto_renew, est->plan, source, est->note};
}

}  // namespace lq
