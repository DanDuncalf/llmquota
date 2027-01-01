// The dashboard data model and the display rules shared with the web UI and
// the egui client (src/lib/status.ts, src/lib/windows.ts, docs/dashboard.md).
// Nothing here draws; the UI layer only renders what these functions decide.
#pragma once

#include <array>
#include <cstdint>
#include <map>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include <nlohmann/json.hpp>

namespace lq {

using Json = nlohmann::json;

inline constexpr std::int64_t kExhaustedPriority = 999;
inline constexpr double kMinFreePct = 10.0;

using Rgb = std::array<std::uint8_t, 3>;
using Rgba = std::array<std::uint8_t, 4>;

struct Capacity {
    double used_pct = 0.0;
    std::int64_t reset_in_seconds = 0;
    std::optional<double> limit_window_hours;
    std::optional<std::string> resets_at;
    std::optional<double> balance_usd;
    std::optional<double> balance_credits;
    std::optional<double> spend_usd;
    std::optional<std::string> spend_period_label;
    std::optional<std::string> limit_label;
    std::optional<bool> backup_enabled;
    std::optional<double> balance_count;
    std::optional<std::string> balance_unit_label;
    std::optional<bool> reset_unknown;

    bool is_reset_unknown() const { return reset_unknown.value_or(false); }
};

struct UsageResetCredit {
    std::string id;
    std::optional<std::string> title, description, status, reset_type, granted_at, expires_at;
};

struct QuotaRenewal {
    std::string at;
    std::optional<std::string> cycle;
    std::optional<bool> auto_renew;
    std::optional<std::string> plan, source, note;
};

struct Bucket {
    std::string model_id;
    std::string provider;
    std::optional<std::string> account;
    std::string display_name;
    std::optional<std::string> window_label;
    std::string tier_type;
    Capacity capacity;
    std::string waste_risk;
    double waste_score = 0.0;
    std::int64_t routing_priority = 0;
    std::string last_updated;
    bool unavailable = false;
    std::optional<std::string> unavailable_reason;
    bool info_only = false;
    std::optional<std::string> notes;
    std::optional<QuotaRenewal> renewal;
    std::vector<UsageResetCredit> reset_credits;

    bool metered() const { return tier_type == "metered"; }
    std::string_view account_or_empty() const { return account ? std::string_view(*account) : std::string_view(); }
};

struct CardWindow {
    std::string id, label, kind;
    std::optional<std::string> tier;
    std::optional<double> hours;
    std::optional<bool> optional;
    std::string display = "percent";
    std::optional<std::string> limit_label;
};

struct CardBilling {
    std::string cycle, date;
    std::optional<std::string> note;
};

struct CardSpec {
    std::string id, label;
    std::optional<std::string> company;
    std::string palette;
    std::optional<std::string> url, website;
    bool shown = true;
    std::int64_t order = 0;
    std::optional<CardBilling> billing;
    std::vector<CardWindow> windows;
    std::optional<std::string> notes, source;
    std::vector<std::string> aliases;
    Json raw = Json::object();  // the spec as served, unknown fields included

    const CardWindow* window(std::string_view model_id) const;
};

struct TokenTally {
    double input = 0, output = 0, cache_read = 0, cache_write = 0, total = 0;
    std::uint64_t requests = 0;
};

struct ModelUsage {
    std::string model;
    std::optional<std::string> display_name;
    TokenTally h1, h5, h24;
    std::optional<std::string> last_seen;
    std::optional<bool> in_catalog;
};

struct MonthlyModelUsage {
    std::string model;
    double tokens = 0, cost_usd = 0;
};

struct MonthlyUsage {
    std::string period;
    double total_tokens = 0;
    std::vector<MonthlyModelUsage> models;
};

struct ProviderModels {
    std::string provider;
    std::optional<std::string> account;
    std::vector<std::string> catalog;
    std::map<std::string, std::string> catalog_labels;
    std::string catalog_source;
    std::vector<ModelUsage> usage;
    std::string usage_source;
    std::optional<std::string> last_activity;
    std::optional<MonthlyUsage> monthly;
    std::optional<std::string> note;
};

struct UsagePulseModel {
    std::string model;
    std::vector<double> cached, output, uncached;
};

struct UsagePulseView {
    std::uint64_t range_ms = 0, bucket_ms = 0, end_ms = 0;
    std::vector<UsagePulseModel> models;
};

struct UsagePulseProvider {
    std::string provider;
    std::optional<std::string> account;
    std::uint64_t end_ms = 0;
    std::optional<double> last_activity_ms;
    std::vector<UsagePulseModel> models;
    std::vector<UsagePulseView> views;
};

struct UsagePulse {
    std::uint64_t bucket_ms = 0;
    std::size_t buckets = 0;
    std::vector<UsagePulseProvider> providers;
};

// Per-card overrides: absent = no entry, nullopt = explicit null (use the default).
using CardOverrides = std::map<std::string, std::optional<std::int64_t>>;

struct AlertSettings {
    bool enabled = true;
    std::int64_t used_pct_threshold = 90;
    bool notify_unavailable = true;
    bool toast = true;
    CardOverrides cards;
};

// The daemon's log files (`logs` in the settings).
struct LogSettings {
    bool enabled = true;
    std::int64_t keep = 3;    // files, 1 to 100
    std::int64_t hours = 24;  // per file, 1 to 720
};

struct PulseSettings {
    std::int64_t refresh_seconds = 20;
    std::int64_t view_seconds = 900;
    bool smart_quiet = true;
    CardOverrides cards, card_views;
    AlertSettings alerts;
    // Display names: card id -> account ("" for none) -> alias.
    std::map<std::string, std::map<std::string, std::string>> account_aliases;
    LogSettings logs;

    // The account's alias, if one is set and not blank.
    std::optional<std::string> alias(std::string_view provider, const std::optional<std::string>& account) const;
};

struct PulseCardSchedule {
    std::int64_t configured_seconds = 0, effective_seconds = 0;
    bool quiet = false;
};

struct PulseSettingsView {
    PulseSettings settings;
    std::map<std::string, PulseCardSchedule> schedule;
};

struct StatusGroup {
    std::int64_t count = 0;
    std::vector<std::string> providers;
};

struct Summary {
    StatusGroup available, backup, critical, high, exhausted, unavailable, metered;
    std::optional<Bucket> top_recommendation;
};

struct AlertItem {
    std::string id, message;
};

struct QuotaState {
    std::string generated_at, source;
    std::vector<Bucket> buckets;
    std::vector<ProviderModels> provider_models;
    std::optional<UsagePulse> usage_pulse;
};

struct DashboardResponse {
    QuotaState state;
    Summary summary;
    std::vector<CardSpec> cards;
    std::vector<AlertItem> alerts;
    std::optional<PulseSettingsView> pulse_settings;

    const CardSpec* card(std::string_view id) const;
};

struct DetectedProvider {
    std::string id;
    std::string confidence;
    std::string reason;
    bool has_scraper = false;
    bool shown = false;
};

struct DiscoverResponse {
    bool needs_onboarding = false;
    std::vector<DetectedProvider> detected;
};

// Parse GET /api/quota-state?format=json. Missing fields take their
// defaults; a body that is not a JSON object yields nullopt.
std::optional<DashboardResponse> parse_dashboard(std::string_view body);
std::optional<DiscoverResponse> parse_discover(std::string_view body);
CardSpec parse_card(const Json& j);

enum class StatusKind { Unavailable, Cooldown, Metered, Info, Critical, High, Moderate, Low, None };

struct StatusMeta {
    enum class Icon { Dot, Square, Warning, Coin, Info, Bolt };
    Icon icon;
    const char* label;
    Rgba bg;
    Rgb text;
    Rgba border;
    Rgb accent;
    const char* description;
};

struct CardRow {
    Bucket bucket;
    std::string label;
};

struct CardGroup {
    std::string key, provider;
    std::optional<std::string> account;
    std::string title, sort_label, palette;
    std::optional<std::string> console_url;
    std::vector<CardRow> rows;
    std::vector<Bucket> all_buckets;
};

StatusKind status_kind(const Bucket& b);
const char* status_label(StatusKind s);
Rgb status_rgb(StatusKind s);
StatusMeta status_meta(StatusKind s);

std::pair<Rgb, Rgb> band_fill_stops(double used_pct);
Rgb bar_rgb(double used_pct);
Rgb marker_color(double used_pct);
// Capacity-bar stops for a window's status: the bar's color carries the status.
std::pair<Rgb, Rgb> status_bar_stops(StatusKind s);
// The elapsed marker for a bar drawn with these stops.
Rgb marker_color_for(const std::pair<Rgb, Rgb>& stops);

struct PaletteChipStyle {
    Rgba bg;
    Rgb text;
    Rgba border;
};
PaletteChipStyle palette_chip_style(std::string_view name);
Rgb palette_rgb(std::string_view name);

std::string_view classify_window(const CardSpec* spec, const Bucket& b);
std::string window_label(const CardSpec* spec, const Bucket& b);
std::optional<double> window_hours(const CardSpec* spec, const Bucket& b);
std::string_view display_of(const CardSpec* spec, const Bucket& b);
// Whether a window shows as a dial in the Dials style: a percent window with a
// reading. Balances, notes, informational and unavailable windows keep their rows.
bool is_dial_window(const CardSpec* spec, const Bucket& b);
std::string describe_window(const CardSpec* spec, const Bucket& b);
const Bucket* lead_bucket(const std::vector<Bucket>& buckets);
bool has_plan_buckets(const std::vector<Bucket>& buckets);
bool is_next_pick(const Bucket& b, const Bucket* top);
std::optional<double> bar_elapsed_pct(const CardSpec* spec, const Bucket& b, std::int64_t now_epoch);
std::optional<double> elapsed_pct_of(std::optional<double> hours, std::int64_t reset_in_seconds);

std::vector<CardGroup> build_groups(const std::vector<CardSpec>& cards, const std::vector<Bucket>& buckets);

enum class SortMode { Alpha, Availability, Underutilized, Expiring, Custom };
std::string_view sort_mode_str(SortMode m);
SortMode sort_mode_from(std::string_view s);
std::optional<std::vector<std::string>> move_key(const std::vector<std::string>& order, std::string_view source,
                                                 std::string_view target);
void sort_groups(std::vector<CardGroup>& groups, SortMode mode, const std::vector<std::string>& custom_order,
                 const std::vector<CardSpec>& cards, std::int64_t now);

std::string trim_num(double n);
std::string format_usd(double n);
std::string fmt_tokens(double n);
// fmt_tokens with at most three significant digits ("170M", not "170.03M").
std::string fmt_tokens_short(double n);
std::string format_credits(double n);
std::string fmt_pct(double n, int digits);
std::string host_of(const std::optional<std::string>& url);
std::string_view catalog_source_label(std::string_view source);
std::string tally_title(const TokenTally& t);
std::string row_value_text(const Bucket& b);
std::optional<std::string> row_note(const Bucket& b);

std::int64_t reset_seconds(const Capacity& cap, std::int64_t now_epoch);
enum class CountdownKind { Expired, Urgent, Normal };
CountdownKind countdown_kind(std::int64_t remaining_seconds);
std::string format_hms(std::int64_t total_seconds);
std::string format_duration(std::int64_t seconds);
std::string format_reset_label(const Capacity& cap, std::int64_t now_epoch);
std::int64_t now_epoch();

// PUT /api/cards/:id body that flips `shown`, keeping every other field.
std::optional<Json> build_card_shown_body(std::string_view provider, const CardSpec& card, bool shown);

}  // namespace lq
