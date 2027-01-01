#include "core/model.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <format>
#include <map>
#include <set>
#include <tuple>
#include <unordered_map>

#include "core/dates.hpp"

namespace lq {

// ---------------------------------------------------------------------------
// JSON: lenient readers. A missing field, a null or a value of another type
// takes the field's default, like serde's #[serde(default)] on every field.
namespace {

const Json* field(const Json& j, std::string_view key) {
    if (!j.is_object()) return nullptr;
    auto it = j.find(key);
    return it == j.end() ? nullptr : &*it;
}

std::string str(const Json& j, std::string_view key, std::string def = {}) {
    const Json* v = field(j, key);
    return v && v->is_string() ? v->get<std::string>() : def;
}

std::optional<std::string> opt_str(const Json& j, std::string_view key) {
    const Json* v = field(j, key);
    if (v && v->is_string()) return v->get<std::string>();
    return std::nullopt;
}

std::optional<double> opt_num(const Json& j, std::string_view key) {
    const Json* v = field(j, key);
    if (v && v->is_number()) return v->get<double>();
    return std::nullopt;
}

double num(const Json& j, std::string_view key, double def = 0.0) { return opt_num(j, key).value_or(def); }

std::optional<std::int64_t> opt_i64(const Json& j, std::string_view key) {
    const Json* v = field(j, key);
    if (!v) return std::nullopt;
    if (v->is_number_integer()) return v->get<std::int64_t>();
    if (v->is_number_float()) return static_cast<std::int64_t>(v->get<double>());
    return std::nullopt;
}

std::int64_t i64(const Json& j, std::string_view key, std::int64_t def = 0) { return opt_i64(j, key).value_or(def); }

std::uint64_t u64(const Json& j, std::string_view key) {
    auto v = opt_num(j, key);
    return v && *v > 0 ? static_cast<std::uint64_t>(*v) : 0;
}

std::optional<bool> opt_bool(const Json& j, std::string_view key) {
    const Json* v = field(j, key);
    if (v && v->is_boolean()) return v->get<bool>();
    return std::nullopt;
}

bool boolean(const Json& j, std::string_view key, bool def = false) { return opt_bool(j, key).value_or(def); }

template <class T, class F>
std::vector<T> list(const Json& j, std::string_view key, F parse) {
    std::vector<T> out;
    const Json* v = field(j, key);
    if (v && v->is_array()) {
        out.reserve(v->size());
        for (const Json& item : *v) out.push_back(parse(item));
    }
    return out;
}

std::vector<std::string> strings(const Json& j, std::string_view key) {
    std::vector<std::string> out;
    const Json* v = field(j, key);
    if (v && v->is_array())
        for (const Json& item : *v)
            if (item.is_string()) out.push_back(item.get<std::string>());
    return out;
}

std::vector<double> numbers(const Json& j, std::string_view key) {
    std::vector<double> out;
    const Json* v = field(j, key);
    if (v && v->is_array())
        for (const Json& item : *v) out.push_back(item.is_number() ? item.get<double>() : 0.0);
    return out;
}

const Json& object_or_empty(const Json& j, std::string_view key) {
    static const Json empty = Json::object();
    const Json* v = field(j, key);
    return v && v->is_object() ? *v : empty;
}

CardOverrides overrides(const Json& j, std::string_view key) {
    CardOverrides out;
    for (const auto& [k, v] : object_or_empty(j, key).items()) {
        if (v.is_number())
            out[k] = v.is_number_integer() ? v.get<std::int64_t>() : static_cast<std::int64_t>(v.get<double>());
        else if (v.is_null())
            out[k] = std::nullopt;
    }
    return out;
}

Capacity parse_capacity(const Json& j) {
    Capacity c;
    c.used_pct = num(j, "used_pct");
    c.reset_in_seconds = i64(j, "reset_in_seconds");
    c.limit_window_hours = opt_num(j, "limit_window_hours");
    c.resets_at = opt_str(j, "resets_at");
    c.balance_usd = opt_num(j, "balance_usd");
    c.balance_credits = opt_num(j, "balance_credits");
    c.spend_usd = opt_num(j, "spend_usd");
    c.spend_period_label = opt_str(j, "spend_period_label");
    c.limit_label = opt_str(j, "limit_label");
    c.backup_enabled = opt_bool(j, "backup_enabled");
    c.balance_count = opt_num(j, "balance_count");
    c.balance_unit_label = opt_str(j, "balance_unit_label");
    c.reset_unknown = opt_bool(j, "reset_unknown");
    return c;
}

Bucket parse_bucket(const Json& j) {
    Bucket b;
    b.model_id = str(j, "model_id");
    b.provider = str(j, "provider");
    b.account = opt_str(j, "account");
    b.display_name = str(j, "display_name");
    b.window_label = opt_str(j, "window_label");
    b.tier_type = str(j, "tier_type");
    b.capacity = parse_capacity(object_or_empty(j, "capacity"));
    b.waste_risk = str(j, "waste_risk");
    b.waste_score = num(j, "waste_score");
    b.routing_priority = i64(j, "routing_priority");
    b.last_updated = str(j, "last_updated");
    b.unavailable = boolean(j, "unavailable");
    b.unavailable_reason = opt_str(j, "unavailable_reason");
    b.info_only = boolean(j, "info_only");
    b.notes = opt_str(j, "notes");
    if (const Json* r = field(j, "renewal"); r && r->is_object()) {
        QuotaRenewal q;
        q.at = str(*r, "at");
        q.cycle = opt_str(*r, "cycle");
        q.auto_renew = opt_bool(*r, "auto_renew");
        q.plan = opt_str(*r, "plan");
        q.source = opt_str(*r, "source");
        q.note = opt_str(*r, "note");
        b.renewal = std::move(q);
    }
    b.reset_credits = list<UsageResetCredit>(j, "reset_credits", [](const Json& c) {
        UsageResetCredit u;
        u.id = str(c, "id");
        u.title = opt_str(c, "title");
        u.description = opt_str(c, "description");
        u.status = opt_str(c, "status");
        u.reset_type = opt_str(c, "reset_type");
        u.granted_at = opt_str(c, "granted_at");
        u.expires_at = opt_str(c, "expires_at");
        return u;
    });
    return b;
}

TokenTally parse_tally(const Json& j) {
    TokenTally t;
    t.input = num(j, "input");
    t.output = num(j, "output");
    t.cache_read = num(j, "cache_read");
    t.cache_write = num(j, "cache_write");
    t.total = num(j, "total");
    t.requests = u64(j, "requests");
    return t;
}

ProviderModels parse_provider_models(const Json& j) {
    ProviderModels m;
    m.provider = str(j, "provider");
    m.account = opt_str(j, "account");
    m.catalog = strings(j, "catalog");
    for (const auto& [k, v] : object_or_empty(j, "catalog_labels").items())
        if (v.is_string()) m.catalog_labels[k] = v.get<std::string>();
    m.catalog_source = str(j, "catalog_source");
    m.usage = list<ModelUsage>(j, "usage", [](const Json& u) {
        ModelUsage mu;
        mu.model = str(u, "model");
        mu.display_name = opt_str(u, "display_name");
        const Json& w = object_or_empty(u, "windows");
        mu.h1 = parse_tally(object_or_empty(w, "h1"));
        mu.h5 = parse_tally(object_or_empty(w, "h5"));
        mu.h24 = parse_tally(object_or_empty(w, "h24"));
        mu.last_seen = opt_str(u, "last_seen");
        mu.in_catalog = opt_bool(u, "in_catalog");
        return mu;
    });
    m.usage_source = str(j, "usage_source");
    m.last_activity = opt_str(j, "last_activity");
    if (const Json* mo = field(j, "monthly"); mo && mo->is_object()) {
        MonthlyUsage mu;
        mu.period = str(*mo, "period");
        mu.total_tokens = num(*mo, "total_tokens");
        mu.models = list<MonthlyModelUsage>(*mo, "models", [](const Json& x) {
            return MonthlyModelUsage{str(x, "model"), num(x, "tokens"), num(x, "cost_usd")};
        });
        m.monthly = std::move(mu);
    }
    m.note = opt_str(j, "note");
    return m;
}

UsagePulseModel parse_pulse_model(const Json& j) {
    return UsagePulseModel{str(j, "model"), numbers(j, "cached"), numbers(j, "output"), numbers(j, "uncached")};
}

UsagePulse parse_usage_pulse(const Json& j) {
    UsagePulse p;
    p.bucket_ms = u64(j, "bucket_ms");
    p.buckets = static_cast<std::size_t>(u64(j, "buckets"));
    p.providers = list<UsagePulseProvider>(j, "providers", [](const Json& x) {
        UsagePulseProvider pp;
        pp.provider = str(x, "provider");
        pp.account = opt_str(x, "account");
        pp.end_ms = u64(x, "end_ms");
        pp.last_activity_ms = opt_num(x, "last_activity_ms");
        pp.models = list<UsagePulseModel>(x, "models", parse_pulse_model);
        pp.views = list<UsagePulseView>(x, "views", [](const Json& v) {
            UsagePulseView pv;
            pv.range_ms = u64(v, "range_ms");
            pv.bucket_ms = u64(v, "bucket_ms");
            pv.end_ms = u64(v, "end_ms");
            pv.models = list<UsagePulseModel>(v, "models", parse_pulse_model);
            return pv;
        });
        return pp;
    });
    return p;
}

PulseSettingsView parse_pulse_settings(const Json& j) {
    PulseSettingsView v;
    const Json& s = object_or_empty(j, "settings");
    v.settings.refresh_seconds = i64(s, "refresh_seconds", 20);
    v.settings.view_seconds = i64(s, "view_seconds", 900);
    v.settings.smart_quiet = boolean(s, "smart_quiet", true);
    v.settings.cards = overrides(s, "cards");
    v.settings.card_views = overrides(s, "card_views");
    const Json& a = object_or_empty(s, "alerts");
    v.settings.alerts.enabled = boolean(a, "enabled", true);
    v.settings.alerts.used_pct_threshold = i64(a, "used_pct_threshold", 90);
    v.settings.alerts.notify_unavailable = boolean(a, "notify_unavailable", true);
    v.settings.alerts.toast = boolean(a, "toast", true);
    v.settings.alerts.cards = overrides(a, "cards");
    const Json& l = object_or_empty(s, "logs");
    v.settings.logs.enabled = boolean(l, "enabled", true);
    v.settings.logs.keep = i64(l, "keep", 3);
    v.settings.logs.hours = i64(l, "hours", 24);
    for (const auto& [id, accounts] : object_or_empty(s, "account_aliases").items()) {
        if (!accounts.is_object()) continue;
        for (const auto& [account, alias] : accounts.items())
            if (alias.is_string()) v.settings.account_aliases[id][account] = alias.get<std::string>();
    }
    for (const auto& [k, sched] : object_or_empty(j, "schedule").items())
        v.schedule[k] = PulseCardSchedule{i64(sched, "configured_seconds"), i64(sched, "effective_seconds"),
                                          boolean(sched, "quiet")};
    return v;
}

StatusGroup parse_status_group(const Json& j) { return StatusGroup{i64(j, "count"), strings(j, "providers")}; }

}  // namespace

CardSpec parse_card(const Json& j) {
    CardSpec c;
    c.raw = j.is_object() ? j : Json::object();
    c.id = str(j, "id");
    c.label = str(j, "label");
    c.company = opt_str(j, "company");
    c.palette = str(j, "palette");
    c.url = opt_str(j, "url");
    c.website = opt_str(j, "website");
    c.shown = boolean(j, "shown", true);
    c.order = i64(j, "order");
    if (const Json* b = field(j, "billing"); b && b->is_object())
        c.billing = CardBilling{str(*b, "cycle"), str(*b, "date"), opt_str(*b, "note")};
    c.windows = list<CardWindow>(j, "windows", [](const Json& w) {
        CardWindow cw;
        cw.id = str(w, "id");
        cw.label = str(w, "label");
        cw.kind = str(w, "kind");
        cw.tier = opt_str(w, "tier");
        cw.hours = opt_num(w, "hours");
        cw.optional = opt_bool(w, "optional");
        cw.display = str(w, "display", "percent");
        cw.limit_label = opt_str(w, "limit_label");
        return cw;
    });
    c.notes = opt_str(j, "notes");
    c.source = opt_str(j, "source");
    c.aliases = strings(j, "aliases");
    return c;
}

std::optional<DashboardResponse> parse_dashboard(std::string_view body) {
    Json j = Json::parse(body, nullptr, /*allow_exceptions=*/false);
    if (!j.is_object()) return std::nullopt;
    DashboardResponse d;
    const Json& st = object_or_empty(j, "state");
    d.state.generated_at = str(st, "generated_at");
    d.state.source = str(st, "source");
    d.state.buckets = list<Bucket>(st, "buckets", parse_bucket);
    d.state.provider_models = list<ProviderModels>(st, "provider_models", parse_provider_models);
    if (const Json* up = field(st, "usage_pulse"); up && up->is_object()) d.state.usage_pulse = parse_usage_pulse(*up);
    const Json& s = object_or_empty(j, "summary");
    d.summary.available = parse_status_group(object_or_empty(s, "available"));
    d.summary.backup = parse_status_group(object_or_empty(s, "backup"));
    d.summary.critical = parse_status_group(object_or_empty(s, "critical"));
    d.summary.high = parse_status_group(object_or_empty(s, "high"));
    d.summary.exhausted = parse_status_group(object_or_empty(s, "exhausted"));
    d.summary.unavailable = parse_status_group(object_or_empty(s, "unavailable"));
    d.summary.metered = parse_status_group(object_or_empty(s, "metered"));
    if (const Json* top = field(s, "top_recommendation"); top && top->is_object())
        d.summary.top_recommendation = parse_bucket(*top);
    d.cards = list<CardSpec>(j, "cards", parse_card);
    d.alerts = list<AlertItem>(j, "alerts", [](const Json& a) { return AlertItem{str(a, "id"), str(a, "message")}; });
    if (const Json* ps = field(j, "pulse_settings"); ps && ps->is_object()) d.pulse_settings = parse_pulse_settings(*ps);
    return d;
}

std::optional<DiscoverResponse> parse_discover(std::string_view body) {
    Json j = Json::parse(body, nullptr, false);
    if (!j.is_object()) return std::nullopt;
    DiscoverResponse r;
    r.needs_onboarding = boolean(j, "needs_onboarding", false);
    r.detected = list<DetectedProvider>(j, "detected", [](const Json& x) {
        return DetectedProvider{
            str(x, "id"),
            str(x, "confidence"),
            str(x, "reason"),
            boolean(x, "has_scraper", false),
            boolean(x, "shown", false),
        };
    });
    return r;
}

const CardWindow* CardSpec::window(std::string_view model_id) const {
    auto it = std::ranges::find(windows, model_id, &CardWindow::id);
    return it == windows.end() ? nullptr : &*it;
}

const CardSpec* DashboardResponse::card(std::string_view id) const {
    auto it = std::ranges::find(cards, id, &CardSpec::id);
    return it == cards.end() ? nullptr : &*it;
}

// ---------------------------------------------------------------------------
// Status and colours

StatusKind status_kind(const Bucket& b) {
    if (b.unavailable) return StatusKind::Unavailable;
    if (b.info_only) return StatusKind::Info;
    if (b.routing_priority == kExhaustedPriority) return StatusKind::Cooldown;
    if (b.metered()) return StatusKind::Metered;
    if (b.waste_risk == "CRITICAL") return StatusKind::Critical;
    if (b.waste_risk == "HIGH") return StatusKind::High;
    if (b.waste_risk == "MODERATE") return StatusKind::Moderate;
    if (b.waste_risk == "LOW") return StatusKind::Low;
    return StatusKind::None;
}

const char* status_label(StatusKind s) {
    switch (s) {
        case StatusKind::Unavailable: return "UNAVAILABLE";
        case StatusKind::Cooldown: return "COOLDOWN";
        case StatusKind::Metered: return "METERED";
        case StatusKind::Info: return "INFO";
        case StatusKind::Critical: return "CRITICAL";
        case StatusKind::High: return "HIGH";
        case StatusKind::Moderate: return "MODERATE";
        case StatusKind::Low: return "LOW";
        case StatusKind::None: return "NONE";
    }
    return "NONE";
}

Rgb status_rgb(StatusKind s) {
    switch (s) {
        case StatusKind::Unavailable: return {113, 113, 122};
        case StatusKind::Cooldown: return {239, 68, 68};
        case StatusKind::Metered: return {59, 130, 246};
        case StatusKind::Info: return {161, 161, 170};
        case StatusKind::Critical: return {245, 158, 11};
        case StatusKind::High: return {249, 115, 22};
        case StatusKind::Moderate: return {16, 185, 129};
        case StatusKind::Low: return {34, 197, 94};
        case StatusKind::None: return {161, 161, 170};
    }
    return {161, 161, 170};
}

StatusMeta status_meta(StatusKind s) {
    using I = StatusMeta::Icon;
    switch (s) {
        case StatusKind::Unavailable:
            return {I::Warning, "UNAVAILABLE", {82, 82, 91, 51}, {161, 161, 170}, {82, 82, 91, 128}, {82, 82, 91},
                    "Could not read this window \xE2\x80\x94 see the note"};
        case StatusKind::Cooldown:
            return {I::Dot, "COOLDOWN", {239, 68, 68, 51}, {252, 165, 165}, {239, 68, 68, 102}, {239, 68, 68},
                    "Quota exhausted \xE2\x80\x94 wait for reset"};
        case StatusKind::Metered:
            return {I::Coin, "METERED STANDBY", {59, 130, 246, 51}, {147, 197, 253}, {59, 130, 246, 102}, {59, 130, 246},
                    "Pay-as-you-go \xE2\x80\x94 last-resort fallback"};
        case StatusKind::Info:
            return {I::Info, "INFO", {113, 113, 122, 38}, {212, 212, 216}, {113, 113, 122, 102}, {113, 113, 122},
                    "Informational status \xE2\x80\x94 not quota capacity"};
        case StatusKind::Critical:
            return {I::Bolt, "HIGH PRIORITY", {245, 158, 11, 51}, {252, 211, 77}, {245, 158, 11, 128}, {245, 158, 11},
                    "Use now \xE2\x80\x94 expiring free capacity"};
        case StatusKind::High:
            return {I::Square, "HIGH", {249, 115, 22, 51}, {253, 186, 116}, {249, 115, 22, 102}, {249, 115, 22},
                    "Prefer over MODERATE buckets"};
        case StatusKind::Moderate:
            return {I::Dot, "ACTIVE", {16, 185, 129, 38}, {110, 231, 183}, {16, 185, 129, 102}, {16, 185, 129},
                    "Ready to accept requests"};
        case StatusKind::Low:
            return {I::Square, "LOW", {113, 113, 122, 38}, {212, 212, 216}, {113, 113, 122, 102}, {113, 113, 122},
                    "Mostly used \xE2\x80\x94 deprioritize"};
        case StatusKind::None:
            return {I::Dot, "UNAVAILABLE", {113, 113, 122, 38}, {212, 212, 216}, {113, 113, 122, 102}, {113, 113, 122},
                    "Not available right now"};
    }
    return status_meta(StatusKind::None);
}

namespace {
constexpr Rgb hex3(std::uint32_t h) {
    return {static_cast<std::uint8_t>((h >> 16) & 255), static_cast<std::uint8_t>((h >> 8) & 255),
            static_cast<std::uint8_t>(h & 255)};
}

double rgb_to_hue(double r, double g, double b) {
    const double rn = r / 255.0, gn = g / 255.0, bn = b / 255.0;
    const double mx = std::max({rn, gn, bn});
    const double d = mx - std::min({rn, gn, bn});
    if (d == 0.0) return 0.0;
    double h;
    if (mx == rn)
        h = std::fmod((gn - bn) / d, 6.0);
    else if (mx == gn)
        h = (bn - rn) / d + 2.0;
    else
        h = (rn - gn) / d + 4.0;
    h *= 60.0;
    return h < 0.0 ? h + 360.0 : h;
}

Rgb hsl_to_rgb(double h, double s, double l) {
    const double c = (1.0 - std::abs(2.0 * l - 1.0)) * s;
    const double hp = std::fmod(std::fmod(h, 360.0) + 360.0, 360.0) / 60.0;
    const double x = c * (1.0 - std::abs(std::fmod(hp, 2.0) - 1.0));
    double r1 = 0, g1 = 0, b1 = 0;
    if (hp < 1.0) { r1 = c; g1 = x; }
    else if (hp < 2.0) { r1 = x; g1 = c; }
    else if (hp < 3.0) { g1 = c; b1 = x; }
    else if (hp < 4.0) { g1 = x; b1 = c; }
    else if (hp < 5.0) { r1 = x; b1 = c; }
    else { r1 = c; b1 = x; }
    const double m = l - c / 2.0;
    auto to_u8 = [m](double v) { return static_cast<std::uint8_t>(std::clamp(std::round((v + m) * 255.0), 0.0, 255.0)); };
    return {to_u8(r1), to_u8(g1), to_u8(b1)};
}
}  // namespace

std::pair<Rgb, Rgb> band_fill_stops(double used_pct) {
    if (used_pct >= 95.0) return {hex3(0xdc2626), hex3(0xef4444)};
    if (used_pct >= 80.0) return {hex3(0xf97316), hex3(0xf59e0b)};
    if (used_pct >= 60.0) return {hex3(0xf59e0b), hex3(0xfacc15)};
    if (used_pct >= 40.0) return {hex3(0x0ea5e9), hex3(0x22d3ee)};
    if (used_pct >= 20.0) return {hex3(0x10b981), hex3(0x2dd4bf)};
    return {hex3(0x34d399), hex3(0x86efac)};
}

Rgb bar_rgb(double used_pct) { return band_fill_stops(used_pct).first; }

std::pair<Rgb, Rgb> status_bar_stops(StatusKind s) {
    switch (s) {
        case StatusKind::Cooldown: return {hex3(0xdc2626), hex3(0xef4444)};
        case StatusKind::Metered: return {hex3(0x2563eb), hex3(0x3b82f6)};
        case StatusKind::Info: return {hex3(0x71717a), hex3(0xa1a1aa)};
        case StatusKind::Critical: return {hex3(0xf59e0b), hex3(0xfbbf24)};
        case StatusKind::High: return {hex3(0xf97316), hex3(0xfb923c)};
        case StatusKind::Moderate: return {hex3(0x10b981), hex3(0x34d399)};
        case StatusKind::Low: return {hex3(0x64748b), hex3(0x94a3b8)};
        case StatusKind::Unavailable:
        case StatusKind::None: break;
    }
    return {hex3(0x52525b), hex3(0x71717a)};
}

// The elapsed-clock needle: the band's average hue turned by 120 degrees.
Rgb marker_color(double used_pct) { return marker_color_for(band_fill_stops(used_pct)); }

Rgb marker_color_for(const std::pair<Rgb, Rgb>& stops) {
    const auto& [s0, s1] = stops;
    const double hue = rgb_to_hue((s0[0] + s1[0]) / 2.0, (s0[1] + s1[1]) / 2.0, (s0[2] + s1[2]) / 2.0);
    return hsl_to_rgb(hue + 120.0, 1.0, 0.5);
}

namespace {
std::uint32_t palette_500(std::string_view name) {
    static const std::map<std::string_view, std::uint32_t> table = {
        {"orange", 0xf97316}, {"emerald", 0x10b981}, {"indigo", 0x6366f1}, {"sky", 0x0ea5e9},
        {"fuchsia", 0xd946ef}, {"blue", 0x3b82f6}, {"teal", 0x14b8a6}, {"violet", 0x8b5cf6},
        {"rose", 0xf43f5e}, {"amber", 0xf59e0b}};
    auto it = table.find(name);
    return it == table.end() ? 0x71717a : it->second;
}
}  // namespace

Rgb palette_rgb(std::string_view name) {
    static const std::map<std::string_view, std::uint32_t> table = {
        {"orange", 0xfdba74}, {"emerald", 0x6ee7b7}, {"indigo", 0xa5b4fc}, {"sky", 0x7dd3fc},
        {"fuchsia", 0xf0abfc}, {"blue", 0x93c5fd}, {"teal", 0x5eead4}, {"violet", 0xc4b5fd},
        {"rose", 0xfda4af}, {"amber", 0xfcd34d}};
    auto it = table.find(name);
    return hex3(it == table.end() ? 0xd4d4d8 : it->second);
}

PaletteChipStyle palette_chip_style(std::string_view name) {
    const Rgb b = hex3(palette_500(name));
    return {{b[0], b[1], b[2], 38}, palette_rgb(name), {b[0], b[1], b[2], 102}};
}

// ---------------------------------------------------------------------------
// Windows

namespace {
std::string lower(std::string_view s) {
    std::string out(s);
    std::ranges::transform(out, out.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
    return out;
}

bool contains(std::string_view hay, std::string_view needle) { return hay.find(needle) != std::string_view::npos; }

std::string window_text(const Bucket& b) { return lower(b.window_label.value_or("") + " " + b.display_name); }
}  // namespace

std::string_view classify_window(const CardSpec* spec, const Bucket& b) {
    const CardWindow* w = spec ? spec->window(b.model_id) : nullptr;
    if (w) {
        for (std::string_view k : {"five_hour", "weekly", "daily", "monthly", "metered", "other"})
            if (w->kind == k) return k;
    }
    const std::optional<double> hours = (w && w->hours) ? w->hours : b.capacity.limit_window_hours;
    const std::string label = window_text(b);
    if (hours == 5.0 || b.model_id.ends_with("-5h") || contains(label, "5h") || contains(label, "5-hour") ||
        contains(label, "5 hour"))
        return "five_hour";
    if (hours == 168.0 || contains(label, "weekly")) return "weekly";
    if (b.metered()) return "metered";
    return "other";
}

std::string window_label(const CardSpec* spec, const Bucket& b) {
    if (const CardWindow* w = spec ? spec->window(b.model_id) : nullptr; w && !w->label.empty()) return w->label;
    if (b.window_label && !b.window_label->empty()) return *b.window_label;
    return b.display_name.empty() ? b.model_id : b.display_name;
}

std::optional<double> window_hours(const CardSpec* spec, const Bucket& b) {
    if (const CardWindow* w = spec ? spec->window(b.model_id) : nullptr; w && w->hours) return w->hours;
    return b.capacity.limit_window_hours;
}

bool is_dial_window(const CardSpec* spec, const Bucket& b) {
    return !b.info_only && !b.unavailable && display_of(spec, b) == "percent";
}

std::string_view display_of(const CardSpec* spec, const Bucket& b) {
    if (const CardWindow* w = spec ? spec->window(b.model_id) : nullptr; w && !w->display.empty()) return w->display;
    return b.metered() ? "currency" : "percent";
}

std::string describe_window(const CardSpec* spec, const Bucket& b) {
    if (b.info_only) return "Informational status \xE2\x80\x94 not quota capacity and not used for routing.";
    const std::string_view kind = classify_window(spec, b);
    if (kind == "five_hour")
        return "Rolling session allowance: the clock starts with your first request and the full allowance returns "
               "when the session expires. Unused capacity does not carry over.";
    if (kind == "weekly")
        return "Seven-day cap on total plan usage. It refills when the week rolls over \xE2\x80\x94 using less early "
               "does not start a new window.";
    if (kind == "monthly")
        return "Monthly cap on total plan usage. It refills at the start of the next billing period \xE2\x80\x94 using "
               "less early does not start a new window.";
    if (kind == "metered")
        return "Pay-as-you-go balance used only after the plan's included quota is spent. It drains with usage and "
               "does not refill on a timer.";
    if (auto h = window_hours(spec, b); h && *h > 0.0 && std::isfinite(*h))
        return std::format("Rolling {0}-hour allowance: resets {0} hours after the window starts; unused capacity "
                           "does not carry over.",
                           trim_num(*h));
    return "Quota window reported by the provider; the card does not declare its length.";
}

namespace {
bool is_suppressed(const CardSpec* spec, const Bucket& b, const std::vector<Bucket>& group) {
    if (b.unavailable || classify_window(spec, b) != "five_hour" || b.capacity.used_pct > 0.0) return false;
    return std::ranges::any_of(group, [&](const Bucket& o) {
        return o.provider == b.provider && o.account == b.account && classify_window(spec, o) == "weekly" &&
               o.capacity.used_pct >= 100.0;
    });
}

// Antigravity: Gemini pool rows before Claude/3p pool rows (poolOrderRank).
int pool_order_rank(const Bucket& b) {
    if (b.provider != "gemini") return 0;
    const std::string label = window_text(b);
    return contains(label, "claude") || contains(label, "gpt") ? 1 : 0;
}

auto order_key(const CardSpec* spec, const Bucket& b) {
    const std::size_t n = spec ? spec->windows.size() : 0;
    std::size_t pos = n;
    if (spec)
        if (auto it = std::ranges::find(spec->windows, b.model_id, &CardWindow::id); it != spec->windows.end())
            pos = static_cast<std::size_t>(it - spec->windows.begin());
    // 1000x keeps one decimal of hours exact in an integer key.
    return std::tuple{pos, b.metered() ? 1 : 0, pool_order_rank(b),
                      std::llround(window_hours(spec, b).value_or(999.0) * 1000.0)};
}

struct CardMeta {
    std::string base_label, palette;
    std::optional<std::string> console_url;
};

CardMeta card_meta(const CardSpec* spec, const std::string& provider) {
    CardMeta m;
    m.base_label = spec && !spec->label.empty() ? spec->label : provider;
    m.palette = spec && !spec->palette.empty() ? spec->palette : "zinc";
    if (spec) {
        auto u = spec->url ? spec->url : spec->website;
        if (u && !u->empty()) m.console_url = u;
    }
    return m;
}
}  // namespace

const Bucket* lead_bucket(const std::vector<Bucket>& buckets) {
    const bool has_routable = std::ranges::any_of(buckets, [](const Bucket& b) { return !b.unavailable; });
    std::vector<const Bucket*> base;
    for (const Bucket& b : buckets)
        if (!has_routable || !b.unavailable) base.push_back(&b);
    const bool has_plan = std::ranges::any_of(base, [](const Bucket* b) { return !b->metered(); });
    const Bucket* best = nullptr;
    for (const Bucket* b : base) {
        if (has_plan && b->metered()) continue;
        if (!best || b->routing_priority < best->routing_priority) best = b;
    }
    return best;
}

bool has_plan_buckets(const std::vector<Bucket>& buckets) {
    return std::ranges::any_of(buckets, [](const Bucket& b) { return !b.info_only && !b.metered(); });
}

bool is_next_pick(const Bucket& b, const Bucket* top) {
    return top && b.provider == top->provider && b.account_or_empty() == top->account_or_empty() &&
           b.model_id == top->model_id;
}

std::optional<double> elapsed_pct_of(std::optional<double> hours, std::int64_t reset_in_seconds) {
    if (!hours || !std::isfinite(*hours) || *hours <= 0.0) return std::nullopt;
    const double elapsed = 1.0 - static_cast<double>(reset_in_seconds) / (*hours * 3600.0);
    return std::clamp(elapsed * 100.0, 0.0, 100.0);
}

std::optional<double> bar_elapsed_pct(const CardSpec* spec, const Bucket& b, std::int64_t now_epoch) {
    if (b.capacity.is_reset_unknown()) return std::nullopt;
    auto hours = window_hours(spec, b);
    if (!hours) return std::nullopt;
    return elapsed_pct_of(hours, reset_seconds(b.capacity, now_epoch));
}

std::vector<CardGroup> build_groups(const std::vector<CardSpec>& cards, const std::vector<Bucket>& buckets) {
    std::unordered_map<std::string_view, const CardSpec*> by_id;
    std::set<std::string_view> hidden;
    for (const CardSpec& c : cards) {
        by_id.emplace(c.id, &c);
        if (!c.shown) hidden.insert(c.id);
    }

    std::map<std::string, std::vector<Bucket>> raw;
    std::set<std::string> providers_with_group;
    for (const Bucket& b : buckets) {
        if (hidden.contains(b.provider)) continue;
        providers_with_group.insert(b.provider);
        raw[b.provider + ":" + std::string(b.account_or_empty())].push_back(b);
    }

    std::vector<CardGroup> out;
    out.reserve(raw.size());
    for (auto& [key, rows_in] : raw) {
        const Bucket& first = rows_in.front();
        const auto it = by_id.find(first.provider);
        const CardSpec* spec = it == by_id.end() ? nullptr : it->second;
        CardMeta meta = card_meta(spec, first.provider);
        CardGroup g;
        g.key = key;
        g.provider = first.provider;
        g.account = first.account;
        g.title = g.account && !g.account->empty() ? meta.base_label + " \xC2\xB7 " + *g.account : meta.base_label;
        g.sort_label = meta.base_label;
        g.palette = meta.palette;
        g.console_url = meta.console_url;

        std::vector<const Bucket*> visible;
        for (const Bucket& b : rows_in)
            if (!is_suppressed(spec, b, rows_in)) visible.push_back(&b);
        std::ranges::stable_sort(visible, [&](const Bucket* a, const Bucket* b) {
            const auto ka = order_key(spec, *a), kb = order_key(spec, *b);
            if (ka != kb) return ka < kb;
            return a->capacity.used_pct > b->capacity.used_pct;
        });
        for (const Bucket* b : visible) g.rows.push_back(CardRow{*b, window_label(spec, *b)});
        g.all_buckets = std::move(rows_in);
        out.push_back(std::move(g));
    }
    // Shown cards the scraper has not reported yet still get a (pending) card.
    for (const CardSpec& c : cards) {
        if (!c.shown || !providers_with_group.insert(c.id).second) continue;
        CardMeta meta = card_meta(&c, c.id);
        CardGroup g;
        g.key = c.id + ":";
        g.provider = c.id;
        g.title = meta.base_label;
        g.sort_label = meta.base_label;
        g.palette = meta.palette;
        g.console_url = meta.console_url;
        out.push_back(std::move(g));
    }
    std::ranges::stable_sort(out, [](const CardGroup& a, const CardGroup& b) {
        return std::tie(a.sort_label, a.account) < std::tie(b.sort_label, b.account);
    });
    return out;
}

// ---------------------------------------------------------------------------
// Sorting (src/lib/utilization.ts)

std::string_view sort_mode_str(SortMode m) {
    switch (m) {
        case SortMode::Alpha: return "alpha";
        case SortMode::Availability: return "availability";
        case SortMode::Underutilized: return "underutilized";
        case SortMode::Expiring: return "expiring";
        case SortMode::Custom: return "custom";
    }
    return "alpha";
}

SortMode sort_mode_from(std::string_view s) {
    if (s == "availability") return SortMode::Availability;
    if (s == "underutilized") return SortMode::Underutilized;
    if (s == "expiring") return SortMode::Expiring;
    if (s == "custom") return SortMode::Custom;
    return SortMode::Alpha;
}

std::optional<std::vector<std::string>> move_key(const std::vector<std::string>& order, std::string_view source,
                                                 std::string_view target) {
    auto from = std::ranges::find(order, source);
    auto to = std::ranges::find(order, target);
    if (from == order.end() || to == order.end() || from == to) return std::nullopt;
    std::vector<std::string> next = order;
    const auto fi = from - order.begin(), ti = to - order.begin();
    std::string item = std::move(next[static_cast<std::size_t>(fi)]);
    next.erase(next.begin() + fi);
    next.insert(next.begin() + ti, std::move(item));
    return next;
}

namespace {
constexpr double kExhaustedPct = 99.0;

struct UtilWin {
    double hours = 0;
    bool metered = false, unavailable = false;
    std::optional<double> used_pct, elapsed_pct, balance_usd;
    std::int64_t routing_priority = 0;
    std::optional<std::int64_t> reset_in_seconds;
    bool reset_unknown = false, info_only = false;
};

std::vector<UtilWin> util_windows_for(const CardSpec* spec, const std::vector<Bucket>& buckets, std::int64_t now) {
    std::vector<UtilWin> out;
    for (const Bucket& b : buckets) {
        UtilWin w;
        w.hours = window_hours(spec, b).value_or(0.0);
        w.reset_unknown = b.capacity.is_reset_unknown();
        if (!w.reset_unknown) w.reset_in_seconds = reset_seconds(b.capacity, now);
        if (w.reset_in_seconds && w.hours > 0.0) w.elapsed_pct = elapsed_pct_of(w.hours, *w.reset_in_seconds);
        w.metered = b.metered();
        w.unavailable = b.unavailable;
        if (std::isfinite(b.capacity.used_pct)) w.used_pct = b.capacity.used_pct;
        if (b.capacity.balance_usd && std::isfinite(*b.capacity.balance_usd)) w.balance_usd = b.capacity.balance_usd;
        w.routing_priority = b.routing_priority;
        w.info_only = b.info_only;
        out.push_back(w);
    }
    return out;
}

std::vector<UtilWin> highest_level_windows(const std::vector<UtilWin>& windows) {
    double max_h = 0.0;
    for (const UtilWin& w : windows) max_h = std::max(max_h, w.hours > 0.0 ? w.hours : 0.0);
    if (max_h <= 0.0) return windows;
    std::vector<UtilWin> out;
    for (const UtilWin& w : windows)
        if (w.hours == max_h) out.push_back(w);
    return out;
}

std::pair<std::vector<UtilWin>, std::vector<UtilWin>> plan_windows(const std::vector<UtilWin>& windows) {
    std::vector<UtilWin> plans;
    for (const UtilWin& w : windows)
        if (!w.metered && !w.unavailable && w.used_pct) plans.push_back(w);
    std::vector<UtilWin> top = highest_level_windows(plans), open;
    for (const UtilWin& w : top)
        if (w.used_pct.value_or(0.0) < kExhaustedPct && w.routing_priority < kExhaustedPriority) open.push_back(w);
    return {top, open};
}

std::optional<double> metered_score(const std::vector<UtilWin>& windows) {
    std::optional<double> best;
    for (const UtilWin& w : windows)
        if (w.metered && !w.unavailable) best = std::max(best.value_or(-INFINITY), w.balance_usd.value_or(-1.0));
    return best;
}

double window_util_score(const UtilWin& w) {
    const double used = w.used_pct.value_or(0.0);
    return w.elapsed_pct && std::isfinite(*w.elapsed_pct) ? *w.elapsed_pct - used : 100.0 - used;
}

template <class F>
double best_of(const std::vector<UtilWin>& ws, F f) {
    double best = -INFINITY;
    for (const UtilWin& w : ws) best = std::max(best, f(w));
    return best;
}

// Tiers: 0 plan, 1 metered, 2 exhausted, 3 unavailable.
std::tuple<int, double, double> rank_utilization(const std::vector<UtilWin>& windows) {
    auto [top, open] = plan_windows(windows);
    if (!open.empty()) return {0, best_of(open, window_util_score), 0.0};
    if (!top.empty()) return {2, best_of(top, window_util_score), 0.0};
    if (auto bal = metered_score(windows)) return {1, *bal, 0.0};
    return {3, 0.0, 0.0};
}

// Tiers: 0 plan, 1 metered, 2 unavailable.
std::tuple<int, double, double> rank_availability(const std::vector<UtilWin>& windows) {
    auto open = plan_windows(windows).second;
    if (!open.empty()) return {0, best_of(open, [](const UtilWin& w) { return 100.0 - w.used_pct.value_or(0.0); }), 0.0};
    if (auto bal = metered_score(windows)) return {1, *bal, 0.0};
    return {2, 0.0, 0.0};
}

std::tuple<int, double, double> rank_expiring(const std::vector<UtilWin>& windows) {
    std::vector<UtilWin> plans;
    for (const UtilWin& w : windows)
        if (!w.metered && !w.info_only && !w.unavailable && w.used_pct) plans.push_back(w);
    struct Best {
        double el, free;
        std::int64_t reset;
    };
    std::optional<Best> best;
    for (const UtilWin& w : plans) {
        const double used = w.used_pct.value_or(0.0);
        const double free = 100.0 - used;
        if (!w.reset_in_seconds) continue;
        const std::int64_t reset = *w.reset_in_seconds;
        if (used >= kExhaustedPct || w.routing_priority >= kExhaustedPriority || w.reset_unknown || reset < 0 ||
            free < kMinFreePct)
            continue;
        auto el = elapsed_pct_of(w.hours, reset);
        if (!el) continue;
        if (!best || *el > best->el ||
            (*el == best->el && (free > best->free || (free == best->free && reset < best->reset))))
            best = Best{*el, free, reset};
    }
    if (best) return {0, best->el, best->free};
    std::vector<UtilWin> non_info;
    for (const UtilWin& w : windows)
        if (!w.info_only) non_info.push_back(w);
    if (auto bal = metered_score(non_info)) return {1, *bal, 0.0};
    if (!plans.empty()) {
        double free = 0.0;
        for (const UtilWin& w : plans) free = std::max(free, std::max(0.0, 100.0 - w.used_pct.value_or(0.0)));
        return {2, free, free};
    }
    return {3, 0.0, 0.0};
}

bool label_less(const CardGroup& a, const CardGroup& b) {
    const std::string la = lower(a.title), lb = lower(b.title);
    if (la != lb) return la < lb;
    if (a.title != b.title) return a.title < b.title;
    return a.provider < b.provider;
}
}  // namespace

void sort_groups(std::vector<CardGroup>& groups, SortMode mode, const std::vector<std::string>& custom_order,
                 const std::vector<CardSpec>& cards, std::int64_t now) {
    if (mode == SortMode::Custom) {
        std::unordered_map<std::string_view, std::size_t> rank;
        for (std::size_t i = 0; i < custom_order.size(); ++i) rank.emplace(custom_order[i], i);
        std::ranges::stable_sort(groups, [&](const CardGroup& a, const CardGroup& b) {
            auto ra = rank.find(a.key), rb = rank.find(b.key);
            const bool ha = ra != rank.end(), hb = rb != rank.end();
            if (ha && hb) return ra->second < rb->second;
            if (ha != hb) return ha;
            return label_less(a, b);
        });
        return;
    }
    if (mode == SortMode::Alpha) {
        std::ranges::stable_sort(groups, label_less);
        return;
    }
    auto ranker = mode == SortMode::Availability    ? rank_availability
                  : mode == SortMode::Underutilized ? rank_utilization
                                                    : rank_expiring;
    std::unordered_map<std::string, std::tuple<int, double, double>> ranks;
    for (const CardGroup& g : groups) {
        auto it = std::ranges::find(cards, g.provider, &CardSpec::id);
        ranks[g.key] = ranker(util_windows_for(it == cards.end() ? nullptr : &*it, g.all_buckets, now));
    }
    std::ranges::stable_sort(groups, [&](const CardGroup& a, const CardGroup& b) {
        const auto& [ta, sa, fa] = ranks.at(a.key);
        const auto& [tb, sb, fb] = ranks.at(b.key);
        if (ta != tb) return ta < tb;
        if (sa != sb) return sa > sb;
        if (fa != fb) return fa > fb;
        return label_less(a, b);
    });
}

// ---------------------------------------------------------------------------
// Text

std::string trim_num(double n) {
    if (!std::isfinite(n)) return "0";
    if (std::abs(n - std::round(n)) < 1e-6) return std::format("{}", std::llround(n));
    return std::format("{:.1f}", n);
}

std::string format_usd(double n) {
    if (n == 0.0) return "$0.00";
    if (n < 0.01) return std::format("${:.4f}", n);
    return std::format("${:.2f}", n);
}

std::string fmt_tokens(double n) {
    if (!std::isfinite(n) || n <= 0.0) return "\xE2\x80\x94";
    if (n < 1000.0) return std::format("{}", std::llround(n));
    if (n < 1'000'000.0) return n < 10'000.0 ? std::format("{:.1f}k", n / 1000.0) : std::format("{:.0f}k", n / 1000.0);
    if (n < 1'000'000'000.0) return std::format("{:.2f}M", n / 1'000'000.0);
    return std::format("{:.2f}B", n / 1'000'000'000.0);
}

std::string fmt_tokens_short(double n) {
    if (!std::isfinite(n) || n < 1'000'000.0) return fmt_tokens(n);
    const bool billions = n >= 1'000'000'000.0;
    const double v = billions ? n / 1'000'000'000.0 : n / 1'000'000.0;
    const char* unit = billions ? "B" : "M";
    if (v >= 100.0) return std::format("{}{}", std::llround(v), unit);
    if (v >= 10.0) return std::format("{:.1f}{}", v, unit);
    return std::format("{:.2f}{}", v, unit);
}

std::optional<std::string> PulseSettings::alias(std::string_view provider, const std::optional<std::string>& account) const {
    const auto it = account_aliases.find(std::string(provider));
    if (it == account_aliases.end()) return std::nullopt;
    const auto a = it->second.find(account.value_or(""));
    if (a == it->second.end() || a->second.find_first_not_of(" \t\r\n") == std::string::npos) return std::nullopt;
    return a->second;
}

std::string format_credits(double n) {
    if (!std::isfinite(n)) return "\xE2\x80\x94";
    if (n == std::trunc(n) && std::abs(n) <= 9.2e18) {
        const auto v = static_cast<std::int64_t>(n);
        std::string digits = std::to_string(v < 0 ? -v : v);
        std::string grouped;
        for (std::size_t i = 0; i < digits.size(); ++i) {
            if (i > 0 && (digits.size() - i) % 3 == 0) grouped += ',';
            grouped += digits[i];
        }
        return (v < 0 ? "-" : "") + grouped;
    }
    return std::format("{:.2f}", n);
}

std::string fmt_pct(double n, int digits) {
    if (!std::isfinite(n)) return "\xE2\x80\x94";
    return std::format("{:.{}f}%", n, digits);
}

std::string host_of(const std::optional<std::string>& url) {
    if (!url || url->empty()) return {};
    const std::string& raw = *url;
    const auto scheme_end = raw.find("://");
    if (scheme_end == std::string::npos || scheme_end == 0) return raw;
    std::string_view rest = std::string_view(raw).substr(scheme_end + 3);
    rest = rest.substr(0, rest.find_first_of("/?#"));
    if (auto at = rest.rfind('@'); at != std::string_view::npos) rest = rest.substr(at + 1);
    if (rest.starts_with('[')) {
        auto close = rest.find(']');
        rest = close == std::string_view::npos ? rest : rest.substr(0, close + 1);
    } else if (auto colon = rest.find(':'); colon != std::string_view::npos) {
        rest = rest.substr(0, colon);
    }
    if (rest.empty()) return raw;
    std::string host = lower(rest);
    if (host.starts_with("www.")) host.erase(0, 4);
    return host;
}

std::string_view catalog_source_label(std::string_view source) {
    if (source == "provider_api") return "provider API";
    if (source == "local_config") return "local config";
    if (source == "mixed") return "API + observed";
    if (source == "observed") return "observed";
    return "no catalog";
}

std::string tally_title(const TokenTally& t) {
    return std::format("input {}\noutput {}\ncache read {}\ncache write {}\ntotal {}\n{} records",
                       format_credits(std::round(t.input)), format_credits(std::round(t.output)),
                       format_credits(std::round(t.cache_read)), format_credits(std::round(t.cache_write)),
                       format_credits(std::round(t.total)), t.requests);
}

std::string row_value_text(const Bucket& b) {
    if (b.unavailable) return b.unavailable_reason.value_or(b.notes.value_or("unavailable"));
    if (b.info_only) {
        if (b.capacity.balance_count) {
            std::string s = trim_num(*b.capacity.balance_count) + " " + b.capacity.balance_unit_label.value_or("");
            while (!s.empty() && s.back() == ' ') s.pop_back();
            return s;
        }
        return b.notes.value_or("info");
    }
    if (b.metered()) {
        if (b.capacity.balance_usd) return format_usd(*b.capacity.balance_usd);
        if (b.capacity.balance_credits) return trim_num(*b.capacity.balance_credits) + " credits";
        if (b.capacity.spend_usd) return format_usd(*b.capacity.spend_usd) + " spend";
    }
    return trim_num(b.capacity.used_pct) + "% used";
}

std::optional<std::string> row_note(const Bucket& b) {
    if ((b.unavailable && !b.unavailable_reason) || (b.info_only && !b.capacity.balance_count)) return std::nullopt;
    if (!b.notes || b.notes->find_first_not_of(" \t\r\n") == std::string::npos) return std::nullopt;
    return b.notes;
}

std::int64_t reset_seconds(const Capacity& cap, std::int64_t now_epoch) {
    if (cap.resets_at)
        if (auto t = parse_rfc3339(*cap.resets_at)) return std::max<std::int64_t>(*t - now_epoch, 0);
    return cap.reset_in_seconds;
}

CountdownKind countdown_kind(std::int64_t remaining) {
    if (remaining <= 0) return CountdownKind::Expired;
    return remaining < 3600 ? CountdownKind::Urgent : CountdownKind::Normal;
}

std::string format_hms(std::int64_t s) {
    if (s <= 0) return "resetting\xE2\x80\xA6";
    const auto d = s / 86'400, h = (s % 86'400) / 3'600, m = (s % 3'600) / 60, sec = s % 60;
    if (d > 0) return std::format("{}d {:02}:{:02}:{:02}", d, h, m, sec);
    if (h > 0) return std::format("{:02}:{:02}:{:02}", h, m, sec);
    return std::format("{:02}:{:02}", m, sec);
}

std::string format_duration(std::int64_t s) {
    if (s <= 0) return "now";
    const auto d = s / 86'400, h = (s % 86'400) / 3'600, m = (s % 3'600) / 60;
    if (d > 0) return std::format("{}d {}h", d, h);
    if (h > 0) return std::format("{}h {}m", h, m);
    if (m > 0) return std::format("{}m", m);
    return std::format("{}s", s);
}

std::string format_reset_label(const Capacity& cap, std::int64_t now_epoch) {
    return cap.is_reset_unknown() ? "unknown" : format_duration(reset_seconds(cap, now_epoch));
}

std::int64_t now_epoch() {
    using namespace std::chrono;
    return duration_cast<seconds>(system_clock::now().time_since_epoch()).count();
}

std::optional<Json> build_card_shown_body(std::string_view provider, const CardSpec& card, bool shown) {
    auto blank = [](std::string_view s) { return s.find_first_not_of(" \t\r\n") == std::string_view::npos; };
    if (blank(provider) || blank(card.label)) return std::nullopt;
    Json body = card.raw.is_object() ? card.raw : Json::object();
    body["id"] = provider;
    body["label"] = card.label;
    body["shown"] = shown;
    body.erase("enabled");
    if (!body.contains("windows") || !body["windows"].is_array()) body["windows"] = Json::array();
    // CardSpecSchema wants a palette and a kind/display on every window.
    if (!body.contains("palette") || !body["palette"].is_string() || body["palette"].get<std::string>().empty())
        body["palette"] = "zinc";
    if (auto it = body.find("windows"); it != body.end() && it->is_array()) {
        for (Json& w : *it) {
            if (!w.is_object()) continue;
            for (auto [key, def] : {std::pair{"kind", "other"}, std::pair{"display", "percent"}})
                if (!w.contains(key) || !w[key].is_string() || w[key].get<std::string>().empty()) w[key] = def;
        }
    }
    return body;
}

}  // namespace lq
