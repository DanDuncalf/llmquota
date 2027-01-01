use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const EXHAUSTED_PRIORITY: i64 = 999;
pub const MIN_FREE_PCT: f64 = 10.0;
const EXHAUSTED_PCT: f64 = 99.0;

fn default_true() -> bool {
    true
}

fn default_display_percent() -> String {
    "percent".to_string()
}

fn default_alert_threshold() -> i64 {
    90
}

fn default_refresh_seconds() -> i64 {
    20
}

fn default_view_seconds() -> i64 {
    900
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Capacity {
    #[serde(default)]
    pub used_pct: f64,
    #[serde(default)]
    pub reset_in_seconds: i64,
    #[serde(default)]
    pub limit_window_hours: Option<f64>,
    #[serde(default)]
    pub resets_at: Option<String>,
    #[serde(default)]
    pub balance_usd: Option<f64>,
    #[serde(default)]
    pub balance_credits: Option<f64>,
    #[serde(default)]
    pub spend_usd: Option<f64>,
    #[serde(default)]
    pub spend_period_label: Option<String>,
    #[serde(default)]
    pub limit_label: Option<String>,
    #[serde(default)]
    pub backup_enabled: Option<bool>,
    #[serde(default)]
    pub balance_count: Option<f64>,
    #[serde(default)]
    pub balance_unit_label: Option<String>,
    #[serde(default)]
    pub reset_unknown: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default, PartialEq, Eq)]
pub struct UsageResetCredit {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub reset_type: Option<String>,
    #[serde(default)]
    pub granted_at: Option<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default, PartialEq, Eq)]
pub struct QuotaRenewal {
    #[serde(default)]
    pub at: String,
    #[serde(default)]
    pub cycle: Option<String>,
    #[serde(default)]
    pub auto_renew: Option<bool>,
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Bucket {
    pub model_id: String,
    pub provider: String,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub window_label: Option<String>,
    #[serde(default)]
    pub tier_type: String,
    #[serde(default)]
    pub capacity: Capacity,
    #[serde(default)]
    pub waste_risk: String,
    #[serde(default)]
    pub waste_score: f64,
    #[serde(default)]
    pub routing_priority: i64,
    #[serde(default)]
    pub last_updated: String,
    #[serde(default)]
    pub unavailable: bool,
    #[serde(default)]
    pub unavailable_reason: Option<String>,
    #[serde(default)]
    pub info_only: bool,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub renewal: Option<QuotaRenewal>,
    #[serde(default)]
    pub reset_credits: Vec<UsageResetCredit>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct CardWindow {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hours: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,
    #[serde(default = "default_display_percent")]
    pub display: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_label: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default, PartialEq, Eq)]
pub struct CardBilling {
    #[serde(default)]
    pub cycle: String,
    #[serde(default)]
    pub date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CardSpec {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
    #[serde(default)]
    pub palette: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    #[serde(default = "default_true")]
    pub shown: bool,
    #[serde(default)]
    pub order: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub billing: Option<CardBilling>,
    #[serde(default)]
    pub windows: Vec<CardWindow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TokenTally {
    #[serde(default)]
    pub input: f64,
    #[serde(default)]
    pub output: f64,
    #[serde(default)]
    pub cache_read: f64,
    #[serde(default)]
    pub cache_write: f64,
    #[serde(default)]
    pub total: f64,
    #[serde(default)]
    pub requests: u64,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ModelUsageWindows {
    #[serde(default)]
    pub h1: TokenTally,
    #[serde(default)]
    pub h5: TokenTally,
    #[serde(default)]
    pub h24: TokenTally,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ModelUsage {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub windows: ModelUsageWindows,
    #[serde(default)]
    pub last_seen: Option<String>,
    #[serde(default)]
    pub in_catalog: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct MonthlyModelUsage {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub tokens: f64,
    #[serde(default)]
    pub cost_usd: f64,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct MonthlyUsage {
    #[serde(default)]
    pub period: String,
    #[serde(default)]
    pub total_tokens: f64,
    #[serde(default)]
    pub models: Vec<MonthlyModelUsage>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ProviderModels {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub catalog: Vec<String>,
    #[serde(default)]
    pub catalog_labels: HashMap<String, String>,
    #[serde(default)]
    pub catalog_source: String,
    #[serde(default)]
    pub usage: Vec<ModelUsage>,
    #[serde(default)]
    pub usage_source: String,
    #[serde(default)]
    pub last_activity: Option<String>,
    #[serde(default)]
    pub monthly: Option<MonthlyUsage>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct UsagePulseModel {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub cached: Vec<f64>,
    #[serde(default)]
    pub output: Vec<f64>,
    #[serde(default)]
    pub uncached: Vec<f64>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct UsagePulseView {
    #[serde(default)]
    pub range_ms: u64,
    #[serde(default)]
    pub bucket_ms: u64,
    #[serde(default)]
    pub end_ms: u64,
    #[serde(default)]
    pub models: Vec<UsagePulseModel>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct UsagePulseProvider {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub end_ms: u64,
    #[serde(default)]
    pub last_activity_ms: Option<f64>,
    #[serde(default)]
    pub models: Vec<UsagePulseModel>,
    #[serde(default)]
    pub views: Vec<UsagePulseView>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct UsagePulse {
    #[serde(default)]
    pub bucket_ms: u64,
    #[serde(default)]
    pub buckets: usize,
    #[serde(default)]
    pub providers: Vec<UsagePulseProvider>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct AlertSettings {
    pub enabled: bool,
    pub used_pct_threshold: i64,
    pub notify_unavailable: bool,
    pub toast: bool,
    pub cards: HashMap<String, Option<i64>>,
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            used_pct_threshold: default_alert_threshold(),
            notify_unavailable: true,
            toast: true,
            cards: HashMap::new(),
        }
    }
}

/// The daemon's log files (`logs` in the settings).
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default)]
pub struct LogSettings {
    pub enabled: bool,
    /// How many log files to keep (1 to 100).
    pub keep: i64,
    /// Hours per log file (1 to 720).
    pub hours: i64,
}

impl Default for LogSettings {
    fn default() -> Self {
        Self { enabled: true, keep: 3, hours: 24 }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct PulseSettings {
    pub refresh_seconds: i64,
    pub view_seconds: i64,
    pub smart_quiet: bool,
    pub cards: HashMap<String, Option<i64>>,
    pub card_views: HashMap<String, Option<i64>>,
    pub alerts: AlertSettings,
    /// Display names: card id -> account ("" for none) -> alias.
    pub account_aliases: HashMap<String, HashMap<String, String>>,
    pub logs: LogSettings,
}

impl PulseSettings {
    /// The account's alias, if one is set and not blank.
    pub fn alias(&self, provider: &str, account: Option<&str>) -> Option<&str> {
        self.account_aliases
            .get(provider)
            .and_then(|m| m.get(account.unwrap_or("")))
            .map(String::as_str)
            .filter(|a| !a.trim().is_empty())
    }
}

impl Default for PulseSettings {
    fn default() -> Self {
        Self {
            refresh_seconds: default_refresh_seconds(),
            view_seconds: default_view_seconds(),
            smart_quiet: true,
            cards: HashMap::new(),
            card_views: HashMap::new(),
            alerts: AlertSettings::default(),
            account_aliases: HashMap::new(),
            logs: LogSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct PulseCardSchedule {
    #[serde(default)]
    pub configured_seconds: i64,
    #[serde(default)]
    pub effective_seconds: i64,
    #[serde(default)]
    pub quiet: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct PulseSettingsView {
    #[serde(default)]
    pub settings: PulseSettings,
    #[serde(default)]
    pub schedule: HashMap<String, PulseCardSchedule>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct StatusGroup {
    #[serde(default)]
    pub count: i64,
    #[serde(default)]
    pub providers: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Summary {
    #[serde(default)]
    pub available: StatusGroup,
    #[serde(default)]
    pub backup: StatusGroup,
    #[serde(default)]
    pub critical: StatusGroup,
    #[serde(default)]
    pub high: StatusGroup,
    #[serde(default)]
    pub exhausted: StatusGroup,
    #[serde(default)]
    pub unavailable: StatusGroup,
    #[serde(default)]
    pub metered: StatusGroup,
    #[serde(default)]
    pub top_recommendation: Option<Bucket>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct AlertItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct QuotaState {
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub buckets: Vec<Bucket>,
    #[serde(default)]
    pub provider_models: Vec<ProviderModels>,
    #[serde(default)]
    pub usage_pulse: Option<UsagePulse>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct DashboardResponse {
    #[serde(default)]
    pub state: QuotaState,
    #[serde(default)]
    pub summary: Summary,
    #[serde(default)]
    pub cards: Vec<CardSpec>,
    #[serde(default)]
    pub alerts: Vec<AlertItem>,
    #[serde(default)]
    pub pulse_settings: Option<PulseSettingsView>,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq, Eq)]
pub struct DetectedProvider {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub confidence: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub has_scraper: bool,
    #[serde(default)]
    pub shown: bool,
}

#[derive(Debug, Clone, Deserialize, Default, PartialEq, Eq)]
pub struct DiscoverResponse {
    #[serde(default)]
    pub needs_onboarding: bool,
    #[serde(default)]
    pub detected: Vec<DetectedProvider>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Unavailable,
    Cooldown,
    Metered,
    Info,
    Critical,
    High,
    Moderate,
    Low,
    None,
}

#[derive(Debug, Clone)]
pub struct CardRow {
    pub bucket: Bucket,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct CardGroup {
    pub key: String,
    pub provider: String,
    pub account: Option<String>,
    pub title: String,
    pub sort_label: String,
    pub palette: String,
    pub console_url: Option<String>,
    pub rows: Vec<CardRow>,
    pub all_buckets: Vec<Bucket>,
}

pub fn status_kind(b: &Bucket) -> StatusKind {
    if b.unavailable {
        StatusKind::Unavailable
    } else if b.info_only {
        StatusKind::Info
    } else if b.routing_priority == EXHAUSTED_PRIORITY {
        StatusKind::Cooldown
    } else if b.tier_type == "metered" {
        StatusKind::Metered
    } else {
        match b.waste_risk.as_str() {
            "CRITICAL" => StatusKind::Critical,
            "HIGH" => StatusKind::High,
            "MODERATE" => StatusKind::Moderate,
            "LOW" => StatusKind::Low,
            _ => StatusKind::None,
        }
    }
}

pub fn status_label(s: StatusKind) -> &'static str {
    match s {
        StatusKind::Unavailable => "UNAVAILABLE",
        StatusKind::Cooldown => "COOLDOWN",
        StatusKind::Metered => "METERED",
        StatusKind::Info => "INFO",
        StatusKind::Critical => "CRITICAL",
        StatusKind::High => "HIGH",
        StatusKind::Moderate => "MODERATE",
        StatusKind::Low => "LOW",
        StatusKind::None => "NONE",
    }
}

fn hex3(h: u32) -> [u8; 3] {
    [((h >> 16) & 255) as u8, ((h >> 8) & 255) as u8, (h & 255) as u8]
}

pub fn status_rgb(s: StatusKind) -> [u8; 3] {
    match s {
        StatusKind::Unavailable => [113, 113, 122],
        StatusKind::Cooldown => [239, 68, 68],
        StatusKind::Metered => [59, 130, 246],
        StatusKind::Info => [161, 161, 170],
        StatusKind::Critical => [245, 158, 11],
        StatusKind::High => [249, 115, 22],
        StatusKind::Moderate => [16, 185, 129],
        StatusKind::Low => [34, 197, 94],
        StatusKind::None => [161, 161, 170],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusMetaView {
    pub emoji: &'static str,
    pub label: &'static str,
    pub bg_rgba: [u8; 4],
    pub text_rgb: [u8; 3],
    pub border_rgba: [u8; 4],
    pub accent_rgb: [u8; 3],
    pub description: &'static str,
}

pub fn status_meta(s: StatusKind) -> StatusMetaView {
    match s {
        StatusKind::Unavailable => StatusMetaView {
            emoji: "⚠️",
            label: "UNAVAILABLE",
            bg_rgba: [82, 82, 91, 51],
            text_rgb: [161, 161, 170],
            border_rgba: [82, 82, 91, 128],
            accent_rgb: [82, 82, 91],
            description: "Could not read this window — see the note",
        },
        StatusKind::Cooldown => StatusMetaView {
            emoji: "🔴",
            label: "COOLDOWN",
            bg_rgba: [239, 68, 68, 51],
            text_rgb: [252, 165, 165],
            border_rgba: [239, 68, 68, 102],
            accent_rgb: [239, 68, 68],
            description: "Quota exhausted — wait for reset",
        },
        StatusKind::Metered => StatusMetaView {
            emoji: "🪙",
            label: "METERED STANDBY",
            bg_rgba: [59, 130, 246, 51],
            text_rgb: [147, 197, 253],
            border_rgba: [59, 130, 246, 102],
            accent_rgb: [59, 130, 246],
            description: "Pay-as-you-go — last-resort fallback",
        },
        StatusKind::Info => StatusMetaView {
            emoji: "ℹ️",
            label: "INFO",
            bg_rgba: [113, 113, 122, 38],
            text_rgb: [212, 212, 216],
            border_rgba: [113, 113, 122, 102],
            accent_rgb: [113, 113, 122],
            description: "Informational status — not quota capacity",
        },
        StatusKind::Critical => StatusMetaView {
            emoji: "⚡",
            label: "HIGH PRIORITY",
            bg_rgba: [245, 158, 11, 51],
            text_rgb: [252, 211, 77],
            border_rgba: [245, 158, 11, 128],
            accent_rgb: [245, 158, 11],
            description: "Use now — expiring free capacity",
        },
        StatusKind::High => StatusMetaView {
            emoji: "🟧",
            label: "HIGH",
            bg_rgba: [249, 115, 22, 51],
            text_rgb: [253, 186, 116],
            border_rgba: [249, 115, 22, 102],
            accent_rgb: [249, 115, 22],
            description: "Prefer over MODERATE buckets",
        },
        StatusKind::Moderate => StatusMetaView {
            emoji: "🟢",
            label: "ACTIVE",
            bg_rgba: [16, 185, 129, 38],
            text_rgb: [110, 231, 183],
            border_rgba: [16, 185, 129, 102],
            accent_rgb: [16, 185, 129],
            description: "Ready to accept requests",
        },
        StatusKind::Low => StatusMetaView {
            emoji: "🟦",
            label: "LOW",
            bg_rgba: [113, 113, 122, 38],
            text_rgb: [212, 212, 216],
            border_rgba: [113, 113, 122, 102],
            accent_rgb: [113, 113, 122],
            description: "Mostly used — deprioritize",
        },
        StatusKind::None => StatusMetaView {
            emoji: "⚪",
            label: "UNAVAILABLE",
            bg_rgba: [113, 113, 122, 38],
            text_rgb: [212, 212, 216],
            border_rgba: [113, 113, 122, 102],
            accent_rgb: [113, 113, 122],
            description: "Not available right now",
        },
    }
}

pub fn band_fill_stops(used_pct: f64) -> ([u8; 3], [u8; 3]) {
    if used_pct >= 95.0 {
        (hex3(0xdc2626), hex3(0xef4444))
    } else if used_pct >= 80.0 {
        (hex3(0xf97316), hex3(0xf59e0b))
    } else if used_pct >= 60.0 {
        (hex3(0xf59e0b), hex3(0xfacc15))
    } else if used_pct >= 40.0 {
        (hex3(0x0ea5e9), hex3(0x22d3ee))
    } else if used_pct >= 20.0 {
        (hex3(0x10b981), hex3(0x2dd4bf))
    } else {
        (hex3(0x34d399), hex3(0x86efac))
    }
}

pub fn bar_rgb(used_pct: f64) -> [u8; 3] {
    band_fill_stops(used_pct).0
}

fn rgb_to_hue([r, g, b]: [f64; 3]) -> f64 {
    let (rn, gn, bn) = (r / 255.0, g / 255.0, b / 255.0);
    let max = rn.max(gn).max(bn);
    let d = max - rn.min(gn).min(bn);
    if d == 0.0 {
        return 0.0;
    }
    let mut h = if max == rn {
        ((gn - bn) / d) % 6.0
    } else if max == gn {
        (bn - rn) / d + 2.0
    } else {
        (rn - gn) / d + 4.0
    };
    h *= 60.0;
    if h < 0.0 { h + 360.0 } else { h }
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> [u8; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = ((h % 360.0) + 360.0) % 360.0 / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r1, g1, b1) = if hp < 1.0 {
        (c, x, 0.0)
    } else if hp < 2.0 {
        (x, c, 0.0)
    } else if hp < 3.0 {
        (0.0, c, x)
    } else if hp < 4.0 {
        (0.0, x, c)
    } else if hp < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - c / 2.0;
    let to_u8 = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [to_u8(r1), to_u8(g1), to_u8(b1)]
}

/// Capacity-bar stops for a window's status (`StatusMeta.bar` in
/// src/ui/lib/meta.ts): the bar's color carries the status.
pub fn status_bar_stops(s: StatusKind) -> ([u8; 3], [u8; 3]) {
    match s {
        StatusKind::Cooldown => (hex3(0xdc2626), hex3(0xef4444)),
        StatusKind::Metered => (hex3(0x2563eb), hex3(0x3b82f6)),
        StatusKind::Info => (hex3(0x71717a), hex3(0xa1a1aa)),
        StatusKind::Critical => (hex3(0xf59e0b), hex3(0xfbbf24)),
        StatusKind::High => (hex3(0xf97316), hex3(0xfb923c)),
        StatusKind::Moderate => (hex3(0x10b981), hex3(0x34d399)),
        StatusKind::Low => (hex3(0x64748b), hex3(0x94a3b8)),
        StatusKind::Unavailable | StatusKind::None => (hex3(0x52525b), hex3(0x71717a)),
    }
}

pub fn marker_color(used_pct: f64) -> [u8; 3] {
    marker_color_for(band_fill_stops(used_pct))
}

/// The elapsed marker: the bar's average color turned a third of the wheel.
pub fn marker_color_for((s0, s1): ([u8; 3], [u8; 3])) -> [u8; 3] {
    let avg = [
        (s0[0] as f64 + s1[0] as f64) / 2.0,
        (s0[1] as f64 + s1[1] as f64) / 2.0,
        (s0[2] as f64 + s1[2] as f64) / 2.0,
    ];
    hsl_to_rgb(rgb_to_hue(avg) + 120.0, 1.0, 0.5)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaletteChipStyle {
    pub bg_rgba: [u8; 4],
    pub text_rgb: [u8; 3],
    pub border_rgba: [u8; 4],
}

pub fn palette_chip_style(name: &str) -> PaletteChipStyle {
    let base500 = hex3(match name {
        "orange" => 0xf97316,
        "emerald" => 0x10b981,
        "indigo" => 0x6366f1,
        "sky" => 0x0ea5e9,
        "fuchsia" => 0xd946ef,
        "blue" => 0x3b82f6,
        "teal" => 0x14b8a6,
        "violet" => 0x8b5cf6,
        "rose" => 0xf43f5e,
        "amber" => 0xf59e0b,
        _ => 0x71717a,
    });
    PaletteChipStyle {
        bg_rgba: [base500[0], base500[1], base500[2], 38],
        text_rgb: palette_rgb(name),
        border_rgba: [base500[0], base500[1], base500[2], 102],
    }
}

pub fn palette_rgb(name: &str) -> [u8; 3] {
    let h = match name {
        "orange" => 0xfdba74,
        "emerald" => 0x6ee7b7,
        "indigo" => 0xa5b4fc,
        "sky" => 0x7dd3fc,
        "fuchsia" => 0xf0abfc,
        "blue" => 0x93c5fd,
        "teal" => 0x5eead4,
        "violet" => 0xc4b5fd,
        "rose" => 0xfda4af,
        "amber" => 0xfcd34d,
        _ => 0xd4d4d8,
    };
    hex3(h)
}

fn spec_window<'a>(spec: Option<&'a CardSpec>, b: &Bucket) -> Option<&'a CardWindow> {
    spec?.windows.iter().find(|w| w.id == b.model_id)
}

pub fn classify_window(spec: Option<&CardSpec>, b: &Bucket) -> &'static str {
    if let Some(w) = spec_window(spec, b) {
        match w.kind.as_str() {
            "five_hour" => return "five_hour",
            "weekly" => return "weekly",
            "daily" => return "daily",
            "monthly" => return "monthly",
            "metered" => return "metered",
            "other" => return "other",
            _ => {}
        }
    }
    let hours = spec_window(spec, b)
        .and_then(|w| w.hours)
        .or(b.capacity.limit_window_hours);
    let label = format!(
        "{} {}",
        b.window_label.as_deref().unwrap_or(""),
        b.display_name
    )
    .to_lowercase();
    if hours == Some(5.0)
        || b.model_id.ends_with("-5h")
        || label.contains("5h")
        || label.contains("5-hour")
        || label.contains("5 hour")
    {
        "five_hour"
    } else if hours == Some(168.0) || label.contains("weekly") {
        "weekly"
    } else if b.tier_type == "metered" {
        "metered"
    } else {
        "other"
    }
}

pub fn window_label(spec: Option<&CardSpec>, b: &Bucket) -> String {
    if let Some(w) = spec_window(spec, b) {
        if !w.label.is_empty() {
            return w.label.clone();
        }
    }
    b.window_label
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if !b.display_name.is_empty() {
                b.display_name.clone()
            } else {
                b.model_id.clone()
            }
        })
}

fn is_suppressed(spec: Option<&CardSpec>, b: &Bucket, group: &[Bucket]) -> bool {
    if b.unavailable || classify_window(spec, b) != "five_hour" || b.capacity.used_pct > 0.0 {
        return false;
    }
    group.iter().any(|o| {
        o.provider == b.provider
            && o.account == b.account
            && classify_window(spec, o) == "weekly"
            && o.capacity.used_pct >= 100.0
    })
}

pub fn window_hours(spec: Option<&CardSpec>, b: &Bucket) -> Option<f64> {
    spec_window(spec, b)
        .and_then(|w| w.hours)
        .or(b.capacity.limit_window_hours)
}

pub fn display_of<'a>(spec: Option<&'a CardSpec>, b: &Bucket) -> &'a str {
    if let Some(w) = spec_window(spec, b) {
        if !w.display.is_empty() {
            return w.display.as_str();
        }
    }
    if b.tier_type == "metered" { "currency" } else { "percent" }
}

pub fn describe_window(spec: Option<&CardSpec>, b: &Bucket) -> String {
    if b.info_only {
        return "Informational status — not quota capacity and not used for routing.".into();
    }
    match classify_window(spec, b) {
        "five_hour" => "Rolling session allowance: the clock starts with your first request and the full allowance returns when the session expires. Unused capacity does not carry over.".into(),
        "weekly" => "Seven-day cap on total plan usage. It refills when the week rolls over — using less early does not start a new window.".into(),
        "monthly" => "Monthly cap on total plan usage. It refills at the start of the next billing period — using less early does not start a new window.".into(),
        "metered" => "Pay-as-you-go balance used only after the plan's included quota is spent. It drains with usage and does not refill on a timer.".into(),
        _ => match window_hours(spec, b) {
            Some(h) if h > 0.0 && h.is_finite() => format!(
                "Rolling {}-hour allowance: resets {} hours after the window starts; unused capacity does not carry over.",
                trim_num(h),
                trim_num(h)
            ),
            _ => "Quota window reported by the provider; the card does not declare its length.".into(),
        },
    }
}

pub fn lead_bucket(buckets: &[Bucket]) -> Option<&Bucket> {
    let has_routable = buckets.iter().any(|b| !b.unavailable);
    let base: Vec<&Bucket> = if has_routable {
        buckets.iter().filter(|b| !b.unavailable).collect()
    } else {
        buckets.iter().collect()
    };
    let has_plan = base.iter().any(|b| b.tier_type != "metered");
    let pool = if has_plan {
        base.into_iter().filter(|b| b.tier_type != "metered").collect()
    } else {
        base
    };
    pool.into_iter().min_by_key(|b| b.routing_priority)
}

pub fn has_plan_buckets(buckets: &[Bucket]) -> bool {
    buckets.iter().any(|b| !b.info_only && b.tier_type != "metered")
}

pub fn is_next_pick(b: &Bucket, top: Option<&Bucket>) -> bool {
    let Some(t) = top else {
        return false;
    };
    b.provider == t.provider
        && b.account.as_deref().unwrap_or("") == t.account.as_deref().unwrap_or("")
        && b.model_id == t.model_id
}

pub fn bar_elapsed_pct(spec: Option<&CardSpec>, b: &Bucket, now_epoch: i64) -> Option<f64> {
    if b.capacity.reset_unknown.unwrap_or(false) {
        return None;
    }
    let hours = window_hours(spec, b)?;
    elapsed_pct_of(Some(hours), reset_seconds(&b.capacity, now_epoch))
}

pub fn elapsed_pct_of(hours: Option<f64>, reset_in_seconds: i64) -> Option<f64> {
    let h = hours.filter(|v| v.is_finite() && *v > 0.0)?;
    let elapsed = 1.0 - (reset_in_seconds as f64) / (h * 3600.0);
    Some((elapsed * 100.0).clamp(0.0, 100.0))
}

/// Dynamic Antigravity rows: Gemini pool rows first, Claude/3p pool rows last.
/// Mirrors `poolOrderRank` in `src/lib/windows.ts`.
fn pool_order_rank(b: &Bucket) -> u8 {
    if b.provider != "gemini" {
        return 0;
    }
    let label = format!("{} {}", b.window_label.as_deref().unwrap_or(""), b.display_name).to_lowercase();
    if label.contains("claude") || label.contains("gpt") { 1 } else { 0 }
}

fn order_key(spec: Option<&CardSpec>, b: &Bucket) -> (usize, u8, u8, i64) {
    let windows = spec.map(|s| s.windows.as_slice()).unwrap_or(&[]);
    let oa = windows
        .iter()
        .position(|w| w.id == b.model_id)
        .unwrap_or(windows.len());
    let am = if b.tier_type == "metered" { 1u8 } else { 0u8 };
    let pr = pool_order_rank(b);
    let hours = window_hours(spec, b).unwrap_or(999.0);
    // 1000x preserves 1-decimal hour precision while fitting an integer sort tuple.
    (oa, am, pr, (hours * 1000.0).round() as i64)
}

fn card_meta(spec: Option<&CardSpec>, provider: &str) -> (String, String, Option<String>) {
    let base_label = match spec {
        Some(c) if !c.label.is_empty() => c.label.clone(),
        _ => provider.to_string(),
    };
    let palette = spec
        .map(|c| c.palette.clone())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "zinc".into());
    let console_url = spec
        .and_then(|c| c.url.clone().or_else(|| c.website.clone()))
        .filter(|u| !u.is_empty());
    (base_label, palette, console_url)
}

pub fn build_groups(cards: &[CardSpec], buckets: &[Bucket]) -> Vec<CardGroup> {
    let card_by_id: HashMap<&str, &CardSpec> = cards.iter().map(|c| (c.id.as_str(), c)).collect();
    let hidden: HashSet<&str> = cards
        .iter()
        .filter(|c| !c.shown)
        .map(|c| c.id.as_str())
        .collect();

    let mut raw: BTreeMap<String, Vec<Bucket>> = BTreeMap::new();
    let mut providers_with_group: HashSet<&str> = HashSet::new();
    for b in buckets {
        if hidden.contains(b.provider.as_str()) {
            continue;
        }
        providers_with_group.insert(b.provider.as_str());
        let key = format!("{}:{}", b.provider, b.account.as_deref().unwrap_or(""));
        raw.entry(key).or_default().push(b.clone());
    }

    let mut out: Vec<CardGroup> = Vec::with_capacity(raw.len());
    for (key, group_rows) in raw {
        let first = &group_rows[0];
        let provider = first.provider.clone();
        let account = first.account.clone();
        let spec = card_by_id.get(provider.as_str()).copied();
        let (base_label, palette, console_url) = card_meta(spec, &provider);
        let title = match &account {
            Some(a) if !a.is_empty() => format!("{base_label} · {a}"),
            _ => base_label.clone(),
        };
        let mut sorted: Vec<&Bucket> = group_rows
            .iter()
            .filter(|b| !is_suppressed(spec, b, &group_rows))
            .collect();
        sorted.sort_by(|a, b| {
            order_key(spec, a)
                .cmp(&order_key(spec, b))
                .then_with(|| {
                    b.capacity
                        .used_pct
                        .partial_cmp(&a.capacity.used_pct)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });
        let rows = sorted
            .into_iter()
            .map(|b| CardRow {
                label: window_label(spec, b),
                bucket: b.clone(),
            })
            .collect();
        out.push(CardGroup {
            key,
            provider,
            account,
            title,
            sort_label: base_label,
            palette,
            console_url,
            rows,
            all_buckets: group_rows,
        });
    }
    for card in cards {
        if card.shown && providers_with_group.insert(card.id.as_str()) {
            let (base_label, palette, console_url) = card_meta(Some(card), &card.id);
            out.push(CardGroup {
                key: format!("{}:", card.id),
                provider: card.id.clone(),
                account: None,
                title: base_label.clone(),
                sort_label: base_label,
                palette,
                console_url,
                rows: Vec::new(),
                all_buckets: Vec::new(),
            });
        }
    }
    out.sort_by(|a, b| a.sort_label.cmp(&b.sort_label).then_with(|| a.account.cmp(&b.account)));
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortMode {
    Alpha,
    Availability,
    Underutilized,
    Expiring,
    Custom,
}

impl SortMode {
    pub fn as_str(self) -> &'static str {
        match self {
            SortMode::Alpha => "alpha",
            SortMode::Availability => "availability",
            SortMode::Underutilized => "underutilized",
            SortMode::Expiring => "expiring",
            SortMode::Custom => "custom",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "availability" => SortMode::Availability,
            "underutilized" => SortMode::Underutilized,
            "expiring" => SortMode::Expiring,
            "custom" => SortMode::Custom,
            _ => SortMode::Alpha,
        }
    }
}

pub fn move_key(order: &[String], source_key: &str, target_key: &str) -> Option<Vec<String>> {
    let from = order.iter().position(|k| k == source_key)?;
    let to = order.iter().position(|k| k == target_key)?;
    if from == to {
        return None;
    }
    let mut next = order.to_vec();
    let item = next.remove(from);
    next.insert(to, item);
    Some(next)
}

#[derive(Debug, Clone, Copy)]
struct UtilWin {
    hours: f64,
    metered: bool,
    unavailable: bool,
    used_pct: Option<f64>,
    elapsed_pct: Option<f64>,
    balance_usd: Option<f64>,
    routing_priority: i64,
    reset_in_seconds: Option<i64>,
    reset_unknown: bool,
    info_only: bool,
}

fn util_windows_for(spec: Option<&CardSpec>, buckets: &[Bucket], now: i64) -> Vec<UtilWin> {
    buckets
        .iter()
        .map(|b| {
            let hours = window_hours(spec, b).unwrap_or(0.0);
            let unk = b.capacity.reset_unknown.unwrap_or(false);
            let reset_sec = if unk {
                None
            } else {
                Some(reset_seconds(&b.capacity, now))
            };
            let elapsed_pct = match reset_sec {
                Some(r) if hours > 0.0 => elapsed_pct_of(Some(hours), r),
                _ => None,
            };
            UtilWin {
                hours,
                metered: b.tier_type == "metered",
                unavailable: b.unavailable,
                used_pct: b.capacity.used_pct.is_finite().then_some(b.capacity.used_pct),
                elapsed_pct,
                balance_usd: b.capacity.balance_usd.filter(|v| v.is_finite()),
                routing_priority: b.routing_priority,
                reset_in_seconds: reset_sec,
                reset_unknown: unk,
                info_only: b.info_only,
            }
        })
        .collect()
}

fn highest_level_windows(windows: &[&UtilWin]) -> Vec<UtilWin> {
    let max_h = windows
        .iter()
        .map(|w| if w.hours > 0.0 { w.hours } else { 0.0 })
        .fold(0.0_f64, f64::max);
    if max_h > 0.0 {
        windows
            .iter()
            .filter(|w| w.hours == max_h)
            .map(|w| **w)
            .collect()
    } else {
        windows.iter().map(|w| **w).collect()
    }
}

fn plan_windows(windows: &[UtilWin]) -> (Vec<UtilWin>, Vec<UtilWin>) {
    let plans: Vec<&UtilWin> = windows
        .iter()
        .filter(|w| !w.metered && !w.unavailable && w.used_pct.is_some())
        .collect();
    let top = highest_level_windows(&plans);
    let open = top
        .iter()
        .copied()
        .filter(|w| {
            w.used_pct.unwrap_or(0.0) < EXHAUSTED_PCT
                && w.routing_priority < EXHAUSTED_PRIORITY
        })
        .collect();
    (top, open)
}

fn metered_score(windows: &[UtilWin]) -> Option<f64> {
    let metered: Vec<&UtilWin> = windows
        .iter()
        .filter(|w| w.metered && !w.unavailable)
        .collect();
    if metered.is_empty() {
        return None;
    }
    Some(
        metered
            .into_iter()
            .map(|w| w.balance_usd.unwrap_or(-1.0))
            .fold(f64::NEG_INFINITY, f64::max),
    )
}

fn window_util_score(w: &UtilWin) -> f64 {
    let used = w.used_pct.unwrap_or(0.0);
    match w.elapsed_pct {
        Some(el) if el.is_finite() => el - used,
        _ => 100.0 - used,
    }
}

// Tier ranks: 0=plan, 1=metered, 2=exhausted, 3=unavailable.
fn rank_utilization(windows: &[UtilWin]) -> (u8, f64) {
    let (top, open) = plan_windows(windows);
    if !open.is_empty() {
        let best = open.iter().map(window_util_score).fold(f64::NEG_INFINITY, f64::max);
        return (0, best);
    }
    if !top.is_empty() {
        let best = top.iter().map(window_util_score).fold(f64::NEG_INFINITY, f64::max);
        return (2, best);
    }
    if let Some(bal) = metered_score(windows) {
        return (1, bal);
    }
    (3, 0.0)
}

// Availability tiers: 0=plan, 1=metered, 2=unavailable.
fn rank_availability(windows: &[UtilWin]) -> (u8, f64) {
    let (_, open) = plan_windows(windows);
    if !open.is_empty() {
        let best = open
            .iter()
            .map(|w| 100.0 - w.used_pct.unwrap_or(0.0))
            .fold(f64::NEG_INFINITY, f64::max);
        return (0, best);
    }
    if let Some(bal) = metered_score(windows) {
        return (1, bal);
    }
    (2, 0.0)
}

fn rank_expiring(windows: &[UtilWin]) -> (u8, f64, f64) {
    let plans: Vec<&UtilWin> = windows
        .iter()
        .filter(|w| !w.metered && !w.info_only && !w.unavailable && w.used_pct.is_some())
        .collect();
    let mut best: Option<(f64, f64, i64)> = None;
    for w in &plans {
        let used = w.used_pct.unwrap_or(0.0);
        let free = 100.0 - used;
        let Some(reset) = w.reset_in_seconds else {
            continue;
        };
        if used >= EXHAUSTED_PCT
            || w.routing_priority >= EXHAUSTED_PRIORITY
            || w.reset_unknown
            || reset < 0
            || free < MIN_FREE_PCT
        {
            continue;
        }
        let Some(el) = elapsed_pct_of(Some(w.hours), reset) else {
            continue;
        };
        let replace = match best {
            None => true,
            Some((bel, bfree, breset)) => {
                el > bel || (el == bel && (free > bfree || (free == bfree && reset < breset)))
            }
        };
        if replace {
            best = Some((el, free, reset));
        }
    }
    if let Some((el, free, _)) = best {
        return (0, el, free);
    }
    let non_info: Vec<UtilWin> = windows.iter().copied().filter(|w| !w.info_only).collect();
    if let Some(bal) = metered_score(&non_info) {
        return (1, bal, 0.0);
    }
    if !plans.is_empty() {
        let free = plans
            .iter()
            .map(|w| (100.0 - w.used_pct.unwrap_or(0.0)).max(0.0))
            .fold(0.0_f64, f64::max);
        return (2, free, free);
    }
    (3, 0.0, 0.0)
}

fn cmp_desc_f64(a: f64, b: f64) -> std::cmp::Ordering {
    b.partial_cmp(&a).unwrap_or(std::cmp::Ordering::Equal)
}

fn cmp_by_label(a: &CardGroup, b: &CardGroup) -> std::cmp::Ordering {
    a.title
        .to_lowercase()
        .cmp(&b.title.to_lowercase())
        .then_with(|| a.title.cmp(&b.title))
        .then_with(|| a.provider.cmp(&b.provider))
}

pub fn sort_groups(
    groups: &mut [CardGroup],
    mode: SortMode,
    custom_order: &[String],
    cards: &[CardSpec],
    now: i64,
) {
    if mode == SortMode::Custom {
        let rank: HashMap<&str, usize> = custom_order
            .iter()
            .enumerate()
            .map(|(i, k)| (k.as_str(), i))
            .collect();
        groups.sort_by(|a, b| match (rank.get(a.key.as_str()), rank.get(b.key.as_str())) {
            (Some(ra), Some(rb)) => ra.cmp(rb),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => cmp_by_label(a, b),
        });
        return;
    }

    if mode == SortMode::Alpha {
        groups.sort_by(cmp_by_label);
        return;
    }

    let card_by_id: HashMap<&str, &CardSpec> = cards.iter().map(|c| (c.id.as_str(), c)).collect();
    match mode {
        SortMode::Availability => {
            let ranks: HashMap<String, (u8, f64)> = groups
                .iter()
                .map(|g| {
                    let wins = util_windows_for(
                        card_by_id.get(g.provider.as_str()).copied(),
                        &g.all_buckets,
                        now,
                    );
                    (g.key.clone(), rank_availability(&wins))
                })
                .collect();
            groups.sort_by(|a, b| {
                let (ta, sa) = ranks[&a.key];
                let (tb, sb) = ranks[&b.key];
                ta.cmp(&tb)
                    .then_with(|| cmp_desc_f64(sa, sb))
                    .then_with(|| cmp_by_label(a, b))
            });
        }
        SortMode::Underutilized => {
            let ranks: HashMap<String, (u8, f64)> = groups
                .iter()
                .map(|g| {
                    let wins = util_windows_for(
                        card_by_id.get(g.provider.as_str()).copied(),
                        &g.all_buckets,
                        now,
                    );
                    (g.key.clone(), rank_utilization(&wins))
                })
                .collect();
            groups.sort_by(|a, b| {
                let (ta, sa) = ranks[&a.key];
                let (tb, sb) = ranks[&b.key];
                ta.cmp(&tb)
                    .then_with(|| cmp_desc_f64(sa, sb))
                    .then_with(|| cmp_by_label(a, b))
            });
        }
        SortMode::Expiring => {
            let ranks: HashMap<String, (u8, f64, f64)> = groups
                .iter()
                .map(|g| {
                    let wins = util_windows_for(
                        card_by_id.get(g.provider.as_str()).copied(),
                        &g.all_buckets,
                        now,
                    );
                    (g.key.clone(), rank_expiring(&wins))
                })
                .collect();
            groups.sort_by(|a, b| {
                let (ta, sa, fa) = ranks[&a.key];
                let (tb, sb, fb) = ranks[&b.key];
                ta.cmp(&tb)
                    .then_with(|| cmp_desc_f64(sa, sb))
                    .then_with(|| cmp_desc_f64(fa, fb))
                    .then_with(|| cmp_by_label(a, b))
            });
        }
        SortMode::Alpha | SortMode::Custom => {}
    }
}

pub fn trim_num(n: f64) -> String {
    if !n.is_finite() {
        return "0".into();
    }
    if (n - n.round()).abs() < 1e-6 {
        format!("{}", n.round() as i64)
    } else {
        format!("{:.1}", n)
    }
}

pub fn format_usd(n: f64) -> String {
    if n == 0.0 {
        "$0.00".into()
    } else if n < 0.01 {
        format!("${n:.4}")
    } else {
        format!("${n:.2}")
    }
}

/// `fmtTokensShort` (src/ui/lib/meta.ts): at most three significant digits
/// ("170M", not "170.03M") so narrow token columns never run together.
pub fn fmt_tokens_short(n: f64) -> String {
    if !n.is_finite() || n < 1_000_000.0 {
        return fmt_tokens(n);
    }
    let (v, unit) = if n < 1_000_000_000.0 { (n / 1_000_000.0, "M") } else { (n / 1_000_000_000.0, "B") };
    if v >= 100.0 {
        format!("{}{unit}", v.round() as i64)
    } else if v >= 10.0 {
        format!("{v:.1}{unit}")
    } else {
        format!("{v:.2}{unit}")
    }
}

pub fn fmt_tokens(n: f64) -> String {
    if !n.is_finite() || n <= 0.0 {
        return "—".into();
    }
    if n < 1000.0 {
        return format!("{}", n.round() as i64);
    }
    if n < 1_000_000.0 {
        return if n < 10_000.0 {
            format!("{:.1}k", n / 1000.0)
        } else {
            format!("{:.0}k", n / 1000.0)
        };
    }
    if n < 1_000_000_000.0 {
        return format!("{:.2}M", n / 1_000_000.0);
    }
    format!("{:.2}B", n / 1_000_000_000.0)
}

pub fn format_credits(n: f64) -> String {
    if !n.is_finite() {
        return "—".into();
    }
    if n.fract() == 0.0 && n.abs() <= i64::MAX as f64 {
        let int = n as i64;
        let sign = if int < 0 { "-" } else { "" };
        let digits = int.unsigned_abs().to_string();
        let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
        for (i, ch) in digits.chars().rev().enumerate() {
            if i > 0 && i % 3 == 0 {
                grouped.push(',');
            }
            grouped.push(ch);
        }
        let rev: String = grouped.chars().rev().collect();
        return format!("{sign}{rev}");
    }
    format!("{n:.2}")
}

pub fn fmt_pct(n: f64, digits: usize) -> String {
    if !n.is_finite() {
        return "—".into();
    }
    format!("{n:.digits$}%")
}

pub fn host_of(url: Option<&str>) -> String {
    let Some(raw) = url.filter(|s| !s.is_empty()) else {
        return String::new();
    };
    match url::Url::parse(raw) {
        Ok(u) => u
            .host_str()
            .map(|h| h.strip_prefix("www.").unwrap_or(h).to_string())
            .unwrap_or_else(|| raw.to_string()),
        Err(_) => raw.to_string(),
    }
}

pub fn catalog_source_label(source: &str) -> &'static str {
    match source {
        "provider_api" => "provider API",
        "local_config" => "local config",
        "mixed" => "API + observed",
        "observed" => "observed",
        _ => "no catalog",
    }
}

pub fn tally_title(t: &TokenTally) -> String {
    format!(
        "input {}\noutput {}\ncache read {}\ncache write {}\ntotal {}\n{} records",
        format_credits(t.input.round()),
        format_credits(t.output.round()),
        format_credits(t.cache_read.round()),
        format_credits(t.cache_write.round()),
        format_credits(t.total.round()),
        t.requests
    )
}

pub fn row_value_text(b: &Bucket) -> String {
    if b.unavailable {
        return b
            .unavailable_reason
            .clone()
            .or_else(|| b.notes.clone())
            .unwrap_or_else(|| "unavailable".into());
    }
    if b.info_only {
        if let Some(n) = b.capacity.balance_count {
            let unit = b.capacity.balance_unit_label.as_deref().unwrap_or("");
            return format!("{} {}", trim_num(n), unit).trim_end().to_string();
        }
        return b.notes.clone().unwrap_or_else(|| "info".into());
    }
    if b.tier_type == "metered" {
        if let Some(usd) = b.capacity.balance_usd {
            return format_usd(usd);
        }
        if let Some(cr) = b.capacity.balance_credits {
            return format!("{} credits", trim_num(cr));
        }
        if let Some(sp) = b.capacity.spend_usd {
            return format!("{} spend", format_usd(sp));
        }
    }
    format!("{}% used", trim_num(b.capacity.used_pct))
}

pub fn row_note(b: &Bucket) -> Option<String> {
    let skip = (b.unavailable && b.unavailable_reason.is_none())
        || (b.info_only && b.capacity.balance_count.is_none());
    if skip {
        return None;
    }
    b.notes.clone().filter(|s| !s.trim().is_empty())
}

pub fn reset_seconds(cap: &Capacity, now_epoch: i64) -> i64 {
    if let Some(r) = &cap.resets_at {
        if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(r) {
            return (dt.timestamp() - now_epoch).max(0);
        }
    }
    cap.reset_in_seconds
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountdownKind {
    Expired,
    Urgent,
    Normal,
}

pub fn countdown_kind(remaining_seconds: i64) -> CountdownKind {
    if remaining_seconds <= 0 {
        CountdownKind::Expired
    } else if remaining_seconds < 3600 {
        CountdownKind::Urgent
    } else {
        CountdownKind::Normal
    }
}

pub fn format_hms(total_seconds: i64) -> String {
    if total_seconds <= 0 {
        return "resetting…".into();
    }
    let s = total_seconds;
    let d = s / 86_400;
    let h = (s % 86_400) / 3_600;
    let m = (s % 3_600) / 60;
    let sec = s % 60;
    if d > 0 {
        format!("{d}d {h:02}:{m:02}:{sec:02}")
    } else if h > 0 {
        format!("{h:02}:{m:02}:{sec:02}")
    } else {
        format!("{m:02}:{sec:02}")
    }
}

pub fn format_duration(seconds: i64) -> String {
    if seconds <= 0 {
        return "now".into();
    }
    let s = seconds;
    let d = s / 86_400;
    let h = (s % 86_400) / 3_600;
    let m = (s % 3_600) / 60;
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m")
    } else {
        format!("{s}s")
    }
}

pub fn format_reset_label(cap: &Capacity, now_epoch: i64) -> String {
    if cap.reset_unknown.unwrap_or(false) {
        "unknown".into()
    } else {
        format_duration(reset_seconds(cap, now_epoch))
    }
}

pub fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn naive_date_in<Tz: chrono::TimeZone>(
    now: std::time::SystemTime,
    tz: &Tz,
) -> NaiveDate {
    chrono::DateTime::<chrono::Utc>::from(now)
        .with_timezone(tz)
        .date_naive()
}

pub fn today_naive_date() -> NaiveDate {
    naive_date_in(std::time::SystemTime::now(), &chrono::Local)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRenewal {
    pub date: NaiveDate,
    pub cycle: Option<String>,
    pub auto_renew: Option<bool>,
    pub plan: Option<String>,
    pub source: &'static str,
    pub note: Option<String>,
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    NaiveDate::from_ymd_opt(ny, nm, 1)
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(28)
}

fn add_months(base: NaiveDate, months: i32) -> Option<NaiveDate> {
    let total_months = base.year() * 12 + (base.month() as i32 - 1) + months;
    let target_year = total_months.div_euclid(12);
    let target_month = (total_months.rem_euclid(12) + 1) as u32;
    let clamped_day = base.day().min(days_in_month(target_year, target_month));
    NaiveDate::from_ymd_opt(target_year, target_month, clamped_day)
}

fn parse_strict_ymd(date: &str) -> Option<NaiveDate> {
    let trimmed = date.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return None;
    }
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").ok()
}

pub fn next_renewal(cycle: &str, date: &str, today: NaiveDate) -> Option<NaiveDate> {
    let anchor = parse_strict_ymd(date)?;
    if anchor >= today {
        return Some(anchor);
    }
    if cycle == "weekly" {
        let diff = (today - anchor).num_days();
        let weeks = (diff + 6) / 7;
        return Some(anchor + Duration::days(weeks * 7));
    }
    let step = if cycle == "annual" { 12 } else { 1 };
    for k in 1..=1_200 {
        let candidate = add_months(anchor, k * step)?;
        if candidate >= today {
            return Some(candidate);
        }
    }
    None
}

pub fn resolve_renewal_in<Tz: chrono::TimeZone>(
    buckets: &[Bucket],
    billing: Option<&CardBilling>,
    today: NaiveDate,
    tz: &Tz,
) -> Option<ResolvedRenewal> {
    let mut reported: Vec<(&QuotaRenewal, NaiveDate)> = Vec::new();
    for b in buckets {
        if let Some(r) = &b.renewal {
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&r.at) {
                reported.push((r, dt.with_timezone(tz).date_naive()));
            }
        }
    }

    if let Some((exact, date)) = reported
        .iter()
        .find(|(r, _)| r.source.as_deref() == Some("provider_api"))
    {
        return Some(ResolvedRenewal {
            date: *date,
            cycle: exact.cycle.clone(),
            auto_renew: exact.auto_renew,
            plan: exact.plan.clone(),
            source: "provider_api",
            note: exact.note.clone(),
        });
    }

    if let Some(bill) = billing {
        if let Some(next) = next_renewal(&bill.cycle, &bill.date, today) {
            return Some(ResolvedRenewal {
                date: next,
                cycle: Some(bill.cycle.clone()),
                auto_renew: None,
                plan: None,
                source: "declared",
                note: bill.note.clone(),
            });
        }
    }

    reported.first().map(|(est, date)| ResolvedRenewal {
        date: *date,
        cycle: est.cycle.clone(),
        auto_renew: est.auto_renew,
        plan: est.plan.clone(),
        source: match est.source.as_deref() {
            Some("declared") => "declared",
            Some("provider_api") => "provider_api",
            _ => "derived",
        },
        note: est.note.clone(),
    })
}

pub fn resolve_renewal(
    buckets: &[Bucket],
    billing: Option<&CardBilling>,
    today: NaiveDate,
) -> Option<ResolvedRenewal> {
    resolve_renewal_in(buckets, billing, today, &chrono::Local)
}

pub fn build_card_shown_body(
    provider: &str,
    card: &CardSpec,
    shown: bool,
) -> Option<serde_json::Value> {
    if provider.trim().is_empty() || card.label.trim().is_empty() {
        return None;
    }
    let serde_json::Value::Object(mut map) = serde_json::to_value(card).ok()? else {
        return None;
    };
    map.insert("id".into(), serde_json::Value::String(provider.to_string()));
    map.insert("shown".into(), serde_json::Value::Bool(shown));
    map.remove("enabled");
    // CardSpecSchema requires a valid palette and window kind/display on PUT /api/cards/:id.
    let has_palette = map
        .get("palette")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|s| !s.is_empty());
    if !has_palette {
        map.insert("palette".into(), serde_json::Value::String("zinc".into()));
    }
    if let Some(serde_json::Value::Array(windows)) = map.get_mut("windows") {
        for w in windows {
            if let serde_json::Value::Object(wobj) = w {
                if wobj
                    .get("kind")
                    .and_then(serde_json::Value::as_str)
                    .is_none_or(str::is_empty)
                {
                    wobj.insert("kind".into(), serde_json::Value::String("other".into()));
                }
                if wobj
                    .get("display")
                    .and_then(serde_json::Value::as_str)
                    .is_none_or(str::is_empty)
                {
                    wobj.insert("display".into(), serde_json::Value::String("percent".into()));
                }
            }
        }
    }
    Some(serde_json::Value::Object(map))
}

#[cfg(test)]
pub fn fixture_json() -> &'static str {
    r##"{
  "state": {
    "generated_at": "2026-01-02T03:00:00Z",
    "source": "real",
    "buckets": [
      {"model_id":"claude-5h","provider":"claude","display_name":"Claude 5h","window_label":"scraper label","tier_type":"periodic_fixed","waste_risk":"MODERATE","routing_priority":10,"capacity":{"used_pct":20,"reset_in_seconds":3600}},
      {"model_id":"claude-weekly","provider":"claude","display_name":"Claude weekly","tier_type":"periodic_fixed","waste_risk":"LOW","routing_priority":20,"capacity":{"used_pct":50,"reset_in_seconds":86400}},
      {"model_id":"claude-backup","provider":"claude","display_name":"Claude extra","tier_type":"metered","waste_risk":"NONE","routing_priority":99,"capacity":{"used_pct":0,"reset_in_seconds":0,"balance_usd":12.34,"backup_enabled":true}},
      {"model_id":"gemini-5h","provider":"gemini","account":"a@example.com","display_name":"Gemini 5h","tier_type":"rolling_window","waste_risk":"NONE","routing_priority":999,"capacity":{"used_pct":0,"reset_in_seconds":100}},
      {"model_id":"gemini-weekly","provider":"gemini","account":"a@example.com","display_name":"Gemini weekly","tier_type":"periodic_fixed","waste_risk":"NONE","routing_priority":999,"capacity":{"used_pct":100,"reset_in_seconds":5000}},
      {"model_id":"hidden-1","provider":"hidden-tool","display_name":"Hidden row","tier_type":"metered","waste_risk":"NONE","routing_priority":99,"capacity":{"used_pct":0,"reset_in_seconds":0}},
      {"model_id":"orphan-1","provider":"orphan","display_name":"Orphan win","tier_type":"metered","unavailable":true,"unavailable_reason":"no credential","waste_risk":"NONE","routing_priority":999,"capacity":{"used_pct":0,"reset_in_seconds":0}}
    ]
  },
  "cards": [
    {"id":"claude","label":"Claude","palette":"orange","order":10,"url":"https://claude.ai","windows":[{"id":"claude-5h","label":"5h session","kind":"five_hour","hours":5},{"id":"claude-weekly","label":"Weekly","kind":"weekly","hours":168},{"id":"claude-backup","label":"Extra usage","kind":"metered","hours":0,"display":"currency"}]},
    {"id":"gemini","label":"Gemini","palette":"blue","order":20,"url":"https://gemini.google.com","windows":[{"id":"gemini-5h","label":"5h","kind":"five_hour","hours":5},{"id":"gemini-weekly","label":"Weekly","kind":"weekly","hours":168}]},
    {"id":"hidden-tool","label":"Hidden","palette":"zinc","shown":false,"windows":[]}
  ],
  "summary": {
    "available":{"count":1,"providers":["claude"]},
    "critical":{"count":0,"providers":[]},
    "unavailable":{"count":0,"providers":[]},
    "top_recommendation":{"model_id":"claude-5h","provider":"claude","display_name":"Claude 5h","tier_type":"periodic_fixed","waste_risk":"MODERATE","routing_priority":10,"capacity":{"used_pct":20,"reset_in_seconds":3600}}
  },
  "alerts": [{"id":"threshold:claude-weekly","kind":"threshold","provider":"claude","message":"Claude weekly at 50%"}]
}"##
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_tokens_keep_three_digits_and_aliases_ignore_blanks() {
        assert_eq!(fmt_tokens_short(170_030_000.0), "170M");
        assert_eq!(fmt_tokens_short(18_970_000.0), "19.0M");
        assert_eq!(fmt_tokens_short(1_210_000.0), "1.21M");
        assert_eq!(fmt_tokens_short(483_000.0), fmt_tokens(483_000.0));
        let mut s = PulseSettings::default();
        s.account_aliases.entry("gemini".into()).or_default().insert("you@example.com".into(), "Work".into());
        s.account_aliases.entry("deepseek".into()).or_default().insert("".into(), "  ".into());
        assert_eq!(s.alias("gemini", Some("you@example.com")), Some("Work"));
        assert_eq!(s.alias("gemini", Some("other@example.com")), None);
        assert_eq!(s.alias("deepseek", None), None);
    }

    fn parse_fixture() -> DashboardResponse {
        serde_json::from_str(fixture_json()).expect("fixture parses")
    }

    fn mk_bucket(model_id: &str, provider: &str) -> Bucket {
        Bucket {
            model_id: model_id.into(),
            provider: provider.into(),
            account: None,
            display_name: model_id.into(),
            window_label: None,
            tier_type: "periodic_fixed".into(),
            capacity: Capacity::default(),
            waste_risk: "MODERATE".into(),
            waste_score: 0.0,
            routing_priority: 10,
            last_updated: String::new(),
            unavailable: false,
            unavailable_reason: None,
            info_only: false,
            notes: None,
            renewal: None,
            reset_credits: Vec::new(),
        }
    }

    #[test]
    fn fixture_groups_visibility_suppression_and_order() {
        let d = parse_fixture();
        assert_eq!(d.summary.available.count, 1);
        assert_eq!(d.alerts.len(), 1);
        assert_eq!(d.summary.top_recommendation.as_ref().unwrap().model_id, "claude-5h");
        let groups = build_groups(&d.cards, &d.state.buckets);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].title, "Claude");
        assert_eq!(groups[0].console_url.as_deref(), Some("https://claude.ai"));
        assert_eq!(groups[0].rows.len(), 3);
        assert_eq!(groups[0].rows[0].bucket.model_id, "claude-5h");
        assert_eq!(groups[0].rows[0].label, "5h session");
        assert_eq!(groups[0].rows[1].bucket.model_id, "claude-weekly");
        assert_eq!(groups[0].rows[1].label, "Weekly");
        assert_eq!(groups[0].rows[2].bucket.model_id, "claude-backup");
        assert_eq!(groups[1].provider, "gemini");
        assert_eq!(groups[1].account.as_deref(), Some("a@example.com"));
        assert_eq!(groups[1].title, "Gemini · a@example.com");
        assert_eq!(groups[1].rows.len(), 1);
        assert_eq!(groups[1].rows[0].bucket.model_id, "gemini-weekly");
        assert_eq!(groups[2].provider, "orphan");
        assert_eq!(groups[2].title, "orphan");
        assert_eq!(groups[2].console_url, None);
        assert_eq!(groups[2].rows.len(), 1);
        assert_eq!(status_kind(&groups[2].rows[0].bucket), StatusKind::Unavailable);
        assert_eq!(row_value_text(&groups[2].rows[0].bucket), "no credential");
    }

    #[test]
    fn antigravity_claude_pools_sort_after_gemini_pools() {
        let spec: CardSpec = serde_json::from_value(serde_json::json!({
            "id": "gemini",
            "label": "Antigravity",
            "palette": "indigo",
            "order": 30,
            "url": "https://antigravity.google.com",
            "shown": true,
            "windows": []
        }))
        .unwrap();
        let mk = |id: &str, label: &str, hours: f64| {
            let mut b = mk_bucket(id, "gemini");
            b.account = Some("p@example.com".into());
            b.window_label = Some(label.into());
            b.display_name = format!("Antigravity · {label}");
            b.tier_type = "rolling_window".into();
            b.capacity.limit_window_hours = Some(hours);
            b
        };
        let buckets = vec![
            mk("c5", "Claude · 5h session", 5.0),
            mk("cw", "Claude · Weekly", 168.0),
            mk("gw", "Gemini · Weekly", 168.0),
            mk("g5", "Gemini · 5h session", 5.0),
        ];
        let groups = build_groups(&[spec], &buckets);
        assert_eq!(groups.len(), 1);
        let ids: Vec<&str> = groups[0].rows.iter().map(|r| r.bucket.model_id.as_str()).collect();
        assert_eq!(ids, vec!["g5", "gw", "c5", "cw"]);
    }

    #[test]
    fn build_groups_adds_pending_cards_for_shown_specs_without_buckets() {
        let cards: Vec<CardSpec> = serde_json::from_str(
            r#"[
              {"id":"deepseek","label":"DeepSeek","palette":"sky","url":"https://platform.deepseek.com","shown":true,"windows":[]},
              {"id":"gemini","label":"Gemini","palette":"blue","shown":true,"windows":[]},
              {"id":"hidden-card","label":"Hidden","palette":"zinc","shown":false,"windows":[]}
            ]"#,
        )
        .unwrap();
        let mut g_acct = mk_bucket("gemini-5h", "gemini");
        g_acct.account = Some("a@example.com".into());
        let groups = build_groups(&cards, &[g_acct]);
        let keys: Vec<&str> = groups.iter().map(|g| g.key.as_str()).collect();
        assert_eq!(keys, vec!["deepseek:", "gemini:a@example.com"]);
        assert!(groups[0].rows.is_empty());
        assert!(groups[0].all_buckets.is_empty());
        assert_eq!(groups[0].title, "DeepSeek");
        assert_eq!(groups[0].palette, "sky");
        assert_eq!(groups[0].console_url.as_deref(), Some("https://platform.deepseek.com"));
    }

    #[test]
    fn status_precedence_and_labels() {
        let mut b = mk_bucket("x-5h", "x");
        assert_eq!(status_kind(&b), StatusKind::Moderate);
        assert_eq!(status_label(status_kind(&b)), "MODERATE");
        b.waste_risk = "CRITICAL".into();
        assert_eq!(status_label(status_kind(&b)), "CRITICAL");
        b.tier_type = "metered".into();
        assert_eq!(status_kind(&b), StatusKind::Metered);
        assert_eq!(status_label(status_kind(&b)), "METERED");
        b.info_only = true;
        assert_eq!(status_kind(&b), StatusKind::Info);
        assert_eq!(status_label(status_kind(&b)), "INFO");
        b.info_only = false;
        b.tier_type = "periodic_fixed".into();
        b.routing_priority = 999;
        assert_eq!(status_kind(&b), StatusKind::Cooldown);
        assert_eq!(status_label(status_kind(&b)), "COOLDOWN");
        b.unavailable = true;
        assert_eq!(status_kind(&b), StatusKind::Unavailable);
        assert_eq!(status_label(status_kind(&b)), "UNAVAILABLE");
        let mut n = mk_bucket("n", "n");
        n.waste_risk = "SOMETHING_NEW".into();
        assert_eq!(status_kind(&n), StatusKind::None);
        assert_eq!(status_label(status_kind(&n)), "NONE");
    }

    #[test]
    fn colors_and_palette_fallback() {
        assert_eq!(bar_rgb(95.0), [220, 38, 38]);
        assert_eq!(bar_rgb(80.0), [249, 115, 22]);
        assert_eq!(bar_rgb(60.0), [245, 158, 11]);
        assert_eq!(bar_rgb(40.0), [14, 165, 233]);
        assert_eq!(bar_rgb(20.0), [16, 185, 129]);
        assert_eq!(bar_rgb(0.0), [52, 211, 153]);
        assert_eq!(palette_rgb("orange"), [253, 186, 116]);
        assert_eq!(palette_rgb("blue"), [147, 197, 253]);
        assert_eq!(palette_rgb("not-a-palette"), [212, 212, 216]);
        assert_eq!(status_rgb(StatusKind::Critical), [245, 158, 11]);
        assert_eq!(status_rgb(StatusKind::Cooldown), [239, 68, 68]);
    }

    #[test]
    fn classify_fallback_and_value_text_rules() {
        let mut b = mk_bucket("foo-5h", "foo");
        assert_eq!(classify_window(None, &b), "five_hour");
        assert_eq!(window_label(None, &b), "foo-5h");
        b.window_label = Some("custom".into());
        assert_eq!(window_label(None, &b), "custom");

        let mut info = mk_bucket("p", "perplexity");
        info.tier_type = "metered".into();
        info.info_only = true;
        info.notes = Some("ready".into());
        info.capacity.balance_count = Some(25.0);
        info.capacity.balance_unit_label = Some("queries".into());
        assert_eq!(row_value_text(&info), "25 queries");
        assert_eq!(row_note(&info).as_deref(), Some("ready"));
        info.capacity.balance_count = None;
        assert_eq!(row_value_text(&info), "ready");
        assert_eq!(row_note(&info), None);

        let mut m = mk_bucket("m", "m");
        m.tier_type = "metered".into();
        m.capacity.balance_usd = Some(12.34);
        assert_eq!(row_value_text(&m), "$12.34");
        assert_eq!(format_usd(0.0), "$0.00");
        assert_eq!(format_usd(0.005), "$0.0050");
        m.capacity.balance_usd = None;
        m.capacity.balance_credits = Some(100.0);
        assert_eq!(row_value_text(&m), "100 credits");
        m.capacity.balance_credits = None;
        m.capacity.spend_usd = Some(3.5);
        assert_eq!(row_value_text(&m), "$3.50 spend");
        assert_eq!(trim_num(20.0), "20");
        assert_eq!(trim_num(20.25), "20.2");
    }

    #[test]
    fn reset_countdown_unknown_and_rfc3339_offset() {
        assert_eq!(format_duration(0), "now");
        assert_eq!(format_duration(45), "45s");
        assert_eq!(format_duration(600), "10m");
        assert_eq!(format_duration(3661), "1h 1m");
        assert_eq!(format_duration(90000), "1d 1h");

        let mut c = Capacity { reset_in_seconds: 10, ..Default::default() };
        assert_eq!(format_reset_label(&c, 0), "10s");
        c.reset_unknown = Some(true);
        assert_eq!(format_reset_label(&c, 0), "unknown");
        c.reset_unknown = Some(false);
        c.resets_at = Some("2026-01-02T03:04:05Z".into());
        assert_eq!(reset_seconds(&c, 1_767_323_045 - 3661), 3661);
        assert_eq!(format_reset_label(&c, 1_767_323_045 - 3661), "1h 1m");
        c.resets_at = Some("2026-01-02T05:04:05+02:00".into());
        assert_eq!(reset_seconds(&c, 1_767_323_045 - 3661), 3661);
        c.resets_at = Some("not-a-date".into());
        assert_eq!(reset_seconds(&c, 0), 10);
    }

    #[test]
    fn status_meta_and_palette_chip_style_match_web() {
        let m = status_meta(StatusKind::Critical);
        assert_eq!(m.emoji, "⚡");
        assert_eq!(m.label, "HIGH PRIORITY");
        assert_eq!(m.accent_rgb, [245, 158, 11]);

        let act = status_meta(StatusKind::Moderate);
        assert_eq!(act.emoji, "🟢");
        assert_eq!(act.label, "ACTIVE");

        let met = status_meta(StatusKind::Metered);
        assert_eq!(met.label, "METERED STANDBY");

        let chip = palette_chip_style("orange");
        assert_eq!(chip.text_rgb, [253, 186, 116]);
        assert_eq!(chip.bg_rgba, [249, 115, 22, 38]);
        assert_eq!(chip.border_rgba, [249, 115, 22, 102]);
    }

    #[test]
    fn sort_modes_and_move_key_match_dashboard_rules() {
        let mut g_plan = mk_bucket("p-w", "plan");
        g_plan.capacity.used_pct = 20.0;
        g_plan.capacity.limit_window_hours = Some(168.0);
        g_plan.capacity.reset_in_seconds = 168 * 3600 / 4; // 75% elapsed, 20% used -> gap 55

        let mut g_exp = mk_bucket("e-5h", "exp");
        g_exp.capacity.used_pct = 40.0;
        g_exp.capacity.limit_window_hours = Some(5.0);
        g_exp.capacity.reset_in_seconds = 900; // 95% elapsed, 60% free

        let mut g_met = mk_bucket("m-bal", "met");
        g_met.tier_type = "metered".into();
        g_met.routing_priority = 99;
        g_met.capacity.balance_usd = Some(12.0);

        let mut g_unavail = mk_bucket("u-1", "unavail");
        g_unavail.unavailable = true;
        g_unavail.routing_priority = 999;

        let buckets = vec![g_unavail, g_met, g_plan, g_exp];
        let mut groups = build_groups(&[], &buckets);

        sort_groups(&mut groups, SortMode::Availability, &[], &[], 0);
        let avail_order: Vec<&str> = groups.iter().map(|g| g.provider.as_str()).collect();
        assert_eq!(avail_order, vec!["plan", "exp", "met", "unavail"]);

        sort_groups(&mut groups, SortMode::Underutilized, &[], &[], 0);
        let util_order: Vec<&str> = groups.iter().map(|g| g.provider.as_str()).collect();
        assert_eq!(util_order, vec!["exp", "plan", "met", "unavail"]);

        sort_groups(&mut groups, SortMode::Expiring, &[], &[], 0);
        let exp_order: Vec<&str> = groups.iter().map(|g| g.provider.as_str()).collect();
        assert_eq!(exp_order, vec!["exp", "plan", "met", "unavail"]);

        let custom = vec!["unavail:".into(), "met:".into()];
        sort_groups(&mut groups, SortMode::Custom, &custom, &[], 0);
        let custom_order: Vec<&str> = groups.iter().map(|g| g.provider.as_str()).collect();
        assert_eq!(custom_order, vec!["unavail", "met", "exp", "plan"]);

        let keys = vec!["a:".into(), "b:".into(), "c:".into()];
        assert_eq!(
            move_key(&keys, "c:", "a:"),
            Some(vec!["c:".into(), "a:".into(), "b:".into()])
        );
        assert_eq!(move_key(&keys, "a:", "a:"), None);
        assert_eq!(move_key(&keys, "missing:", "a:"), None);
    }

    #[test]
    fn display_formatting_marker_and_renewal_helpers() {
        assert_eq!(format_hms(0), "resetting…");
        assert_eq!(format_hms(45), "00:45");
        assert_eq!(format_hms(3661), "01:01:01");
        assert_eq!(format_hms(90_061), "1d 01:01:01");
        assert_eq!(countdown_kind(0), CountdownKind::Expired);
        assert_eq!(countdown_kind(3599), CountdownKind::Urgent);
        assert_eq!(countdown_kind(3600), CountdownKind::Normal);

        assert_eq!(fmt_tokens(0.0), "—");
        assert_eq!(fmt_tokens(500.0), "500");
        assert_eq!(fmt_tokens(1234.0), "1.2k");
        assert_eq!(fmt_tokens(12_340.0), "12k");
        assert_eq!(fmt_tokens(1_234_567.0), "1.23M");
        assert_eq!(fmt_tokens(2_500_000_000.0), "2.50B");
        assert_eq!(format_credits(1250.0), "1,250");
        assert_eq!(format_credits(12.5), "12.50");
        assert_eq!(fmt_pct(7.0, 1), "7.0%");

        // marker_color rotates average band hue by +120 deg at S=1, L=0.5.
        let mc = marker_color(0.0);
        assert_ne!(mc, [0, 0, 0]);
        assert!(mc[2] > mc[1] && mc[0] > mc[1]); // green/teal avg (~155 deg) + 120 -> purple/magenta

        let today = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();
        assert_eq!(
            next_renewal("monthly", "2026-01-31", today),
            NaiveDate::from_ymd_opt(2026, 3, 31)
        );
        assert_eq!(
            next_renewal("weekly", "2026-03-01", today),
            NaiveDate::from_ymd_opt(2026, 3, 15)
        );
        assert_eq!(
            next_renewal("annual", "2025-02-28", today),
            NaiveDate::from_ymd_opt(2027, 2, 28)
        );
        assert_eq!(next_renewal("monthly", "2026-02-31", today), None);

        let mut b_derived = mk_bucket("w", "claude");
        b_derived.renewal = Some(QuotaRenewal {
            at: "2026-04-01T00:00:00Z".into(),
            source: Some("derived".into()),
            ..Default::default()
        });
        let bill = CardBilling {
            cycle: "monthly".into(),
            date: "2026-02-10".into(),
            note: Some("Max".into()),
        };
        let dec = resolve_renewal_in(&[b_derived.clone()], Some(&bill), today, &chrono::Utc).unwrap();
        assert_eq!(dec.source, "declared");
        assert_eq!(dec.date, NaiveDate::from_ymd_opt(2026, 4, 10).unwrap());

        let mut b_exact = b_derived;
        b_exact.renewal = Some(QuotaRenewal {
            at: "2026-03-20T00:00:00Z".into(),
            source: Some("provider_api".into()),
            cycle: Some("monthly".into()),
            ..Default::default()
        });
        let exact = resolve_renewal_in(&[b_exact], Some(&bill), today, &chrono::Utc).unwrap();
        assert_eq!(exact.source, "provider_api");
        assert_eq!(exact.date, NaiveDate::from_ymd_opt(2026, 3, 20).unwrap());

        // Partial/empty response parses backward-compatibly.
        let empty: DashboardResponse = serde_json::from_str("{}").expect("empty object parses");
        assert!(empty.cards.is_empty());
        assert!(empty.pulse_settings.is_none());
    }

    #[test]
    fn window_display_lead_next_pick_and_spec_round_trip() {
        let spec: CardSpec = serde_json::from_str(
            r#"{
              "id": "claude",
              "label": "Claude",
              "palette": "orange",
              "url": "https://www.claude.ai/settings/usage",
              "aliases": ["sonnet"],
              "windows": [
                {"id": "c-5h", "label": "5h session", "kind": "five_hour", "tier": "rolling_window", "hours": 5, "display": "percent"},
                {"id": "c-extra", "label": "Extra", "kind": "metered", "tier": "metered", "display": "currency"},
                {"id": "c-monthly", "label": "Plan allowance", "kind": "monthly", "tier": "periodic_fixed", "optional": true, "display": "percent", "custom_meta": {"nested": 1}}
              ],
              "usage": {"logs": "claude"}
            }"#,
        )
        .expect("card spec parses");

        let val = serde_json::to_value(&spec).expect("serializes");
        assert_eq!(val["aliases"][0], "sonnet");
        assert_eq!(val["usage"]["logs"], "claude");
        assert_eq!(val["windows"][1]["tier"], "metered");
        assert!(val["windows"][1].get("hours").is_none());
        assert_eq!(val["windows"][2]["tier"], "periodic_fixed");
        assert!(val["windows"][2].get("hours").is_none());
        assert_eq!(val["windows"][2]["custom_meta"]["nested"], 1);
        let reparsed: CardSpec = serde_json::from_value(val).expect("round-trips");
        assert_eq!(reparsed.windows[1].tier.as_deref(), Some("metered"));
        assert_eq!(reparsed.windows[1].hours, None);
        assert_eq!(reparsed.windows[2].tier.as_deref(), Some("periodic_fixed"));
        assert_eq!(reparsed.windows[2].hours, None);
        assert_eq!(reparsed.windows[2].optional, Some(true));
        assert_eq!(host_of(spec.url.as_deref()), "claude.ai");
        assert_eq!(catalog_source_label("mixed"), "API + observed");

        let mut b_5h = mk_bucket("c-5h", "claude");
        b_5h.routing_priority = 999;
        b_5h.capacity.reset_in_seconds = 9000;
        let mut b_met = mk_bucket("c-extra", "claude");
        b_met.tier_type = "metered".into();
        b_met.routing_priority = 99;

        assert_eq!(display_of(Some(&spec), &b_5h), "percent");
        assert_eq!(display_of(Some(&spec), &b_met), "currency");
        assert!(describe_window(Some(&spec), &b_5h).contains("Rolling session allowance"));
        assert!((bar_elapsed_pct(Some(&spec), &b_5h, 0).unwrap() - 50.0).abs() < 1e-6);

        let buckets = vec![b_met.clone(), b_5h.clone()];
        assert!(has_plan_buckets(&buckets));
        assert_eq!(lead_bucket(&buckets).unwrap().model_id, "c-5h");
        assert!(is_next_pick(&b_5h, Some(&b_5h)));
        assert!(!is_next_pick(&b_met, Some(&b_5h)));

        let tally = TokenTally {
            input: 1200.0,
            output: 300.0,
            cache_read: 0.0,
            cache_write: 0.0,
            total: 1500.0,
            requests: 4,
        };
        let tt = tally_title(&tally);
        assert!(tt.contains("input 1,200"));
        assert!(tt.contains("4 records"));
    }

    #[test]
    fn local_date_and_renewal_timezone_boundaries() {
        let utc_minus_5 = chrono::FixedOffset::west_opt(5 * 3600).unwrap();
        let utc_plus_3 = chrono::FixedOffset::east_opt(3 * 3600).unwrap();
        let utc_plus_2 = chrono::FixedOffset::east_opt(2 * 3600).unwrap();

        let sys_early_utc = std::time::SystemTime::UNIX_EPOCH
            + std::time::Duration::from_secs(
                chrono::DateTime::parse_from_rfc3339("2026-03-20T02:00:00Z")
                    .unwrap()
                    .timestamp() as u64,
            );
        assert_eq!(
            naive_date_in(sys_early_utc, &chrono::Utc),
            NaiveDate::from_ymd_opt(2026, 3, 20).unwrap()
        );
        assert_eq!(
            naive_date_in(sys_early_utc, &utc_minus_5),
            NaiveDate::from_ymd_opt(2026, 3, 19).unwrap()
        );

        let sys_late_utc = std::time::SystemTime::UNIX_EPOCH
            + std::time::Duration::from_secs(
                chrono::DateTime::parse_from_rfc3339("2026-03-20T22:00:00Z")
                    .unwrap()
                    .timestamp() as u64,
            );
        assert_eq!(
            naive_date_in(sys_late_utc, &chrono::Utc),
            NaiveDate::from_ymd_opt(2026, 3, 20).unwrap()
        );
        assert_eq!(
            naive_date_in(sys_late_utc, &utc_plus_3),
            NaiveDate::from_ymd_opt(2026, 3, 21).unwrap()
        );

        let today = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();
        let mut b_pos_off = mk_bucket("w", "claude");
        b_pos_off.renewal = Some(QuotaRenewal {
            at: "2026-03-20T01:30:00+02:00".into(),
            source: Some("provider_api".into()),
            ..Default::default()
        });
        assert_eq!(
            resolve_renewal_in(std::slice::from_ref(&b_pos_off), None, today, &utc_minus_5)
                .unwrap()
                .date,
            NaiveDate::from_ymd_opt(2026, 3, 19).unwrap()
        );
        assert_eq!(
            resolve_renewal_in(std::slice::from_ref(&b_pos_off), None, today, &utc_plus_3)
                .unwrap()
                .date,
            NaiveDate::from_ymd_opt(2026, 3, 20).unwrap()
        );

        let mut b_neg_off = mk_bucket("w", "claude");
        b_neg_off.renewal = Some(QuotaRenewal {
            at: "2026-03-20T22:00:00-05:00".into(),
            source: Some("provider_api".into()),
            ..Default::default()
        });
        assert_eq!(
            resolve_renewal_in(std::slice::from_ref(&b_neg_off), None, today, &utc_plus_2)
                .unwrap()
                .date,
            NaiveDate::from_ymd_opt(2026, 3, 21).unwrap()
        );
        assert_eq!(
            resolve_renewal_in(std::slice::from_ref(&b_neg_off), None, today, &utc_minus_5)
                .unwrap()
                .date,
            NaiveDate::from_ymd_opt(2026, 3, 20).unwrap()
        );

        assert_eq!(
            resolve_renewal(std::slice::from_ref(&b_pos_off), None, today),
            resolve_renewal_in(&[b_pos_off], None, today, &chrono::Local)
        );
        assert!(today_naive_date().year() >= 1970);
    }

    #[test]
    fn custom_sort_reverses_live_cards_and_keeps_unavailable_at_bottom() {
        let mk_group = |id: &str, label: &str, unavail: bool| {
            let mut b = mk_bucket("5h", id);
            b.unavailable = unavail;
            b.capacity.used_pct = if unavail { 0.0 } else { 10.0 };
            CardGroup {
                key: format!("{id}:"),
                provider: id.into(),
                account: None,
                title: label.into(),
                sort_label: label.into(),
                palette: String::new(),
                console_url: None,
                rows: vec![],
                all_buckets: vec![b],
            }
        };

        let live_a = mk_group("a", "Alpha", false);
        let live_b = mk_group("b", "Beta", false);
        let dead = mk_group("c", "Gamma", true);

        let order = vec!["b:".to_string(), "a:".to_string(), "c:".to_string()];
        let run = |reversed: bool| -> Vec<String> {
            let mut groups = vec![live_a.clone(), live_b.clone(), dead.clone()];
            sort_groups(&mut groups, SortMode::Custom, &order, &[], 0);
            if reversed {
                groups.reverse();
            }
            let (live, unavail): (Vec<_>, Vec<_>) =
                groups.into_iter().partition(|g| !crate::compact::fully_unavailable(g));
            live.into_iter().chain(unavail).map(|g| g.key).collect()
        };

        assert_eq!(run(false), vec!["b:", "a:", "c:"]);
        assert_eq!(run(true), vec!["a:", "b:", "c:"]);
    }
}

/// The cards view's Dials style (Settings → Card style): one gauge per
/// percent window, as in docs/dashboard.md#dials. The web page and the C++
/// client use the same numbers.
pub mod dial {
    /// The gauge's box (points).
    pub const SIZE: f32 = 104.0;
    /// One dial's cell in the card: its title (TITLE_H) above the gauge's box;
    /// the reset line sits in the arc's opening, RESET_DY below the centre.
    pub const CELL_W: f32 = 116.0;
    pub const TITLE_H: f32 = 18.0;
    pub const CELL_H: f32 = TITLE_H + SIZE + 4.0;
    pub const RESET_DY: f32 = 44.0;
    /// Radius of the arc's centre line, and the arc's width.
    pub const RADIUS: f32 = 40.0;
    pub const STROKE: f32 = 8.0;
    /// The tick ring just outside the arc.
    pub const TICK_IN: f32 = 47.0;
    pub const TICK_OUT: f32 = 51.0;
    pub const TICKS: usize = 46;
    /// The alert mark runs like a speedometer needle from just outside the
    /// arc in towards the centre, under the digits.
    pub const MARK_IN: f32 = 14.0;
    /// The arc opens at the bottom: from the lower left, clockwise round the
    /// top, to the lower right (degrees, 0 = right, clockwise on screen).
    pub const START_DEG: f32 = 135.0;
    pub const SWEEP_DEG: f32 = 270.0;

    /// Percent used, 0 to 100: what the dial fills and shows, like the bars.
    pub fn used_pct(used_pct: f64) -> f64 {
        used_pct.clamp(0.0, 100.0)
    }

    /// The angle (degrees) at a fraction of the arc, 0 to 1.
    pub fn angle_at(frac: f64) -> f32 {
        START_DEG + SWEEP_DEG * frac.clamp(0.0, 1.0) as f32
    }

    /// Dials that fit side by side in a card body `body_w` wide (at least 1).
    pub fn columns(body_w: f32) -> usize {
        ((body_w / CELL_W).floor() as usize).max(1)
    }

    /// In the Dials style the cards view's cards are 30% wider than the bar
    /// cards' 210 minimum, so two dials sit side by side; GAP between cards.
    pub const CARD_MIN_W: f32 = 273.0;
    pub const GAP: f32 = 12.0;

    /// Dial cards that fit across `avail_w` (at least 1).
    pub fn card_columns(avail_w: f32) -> usize {
        if !avail_w.is_finite() || avail_w <= 0.0 {
            return 1;
        }
        ((avail_w + GAP) / (CARD_MIN_W + GAP)).floor().max(1.0) as usize
    }
}

/// Whether a window shows as a dial in the Dials style: a percent window
/// with a reading. Balances, notes, informational and unavailable windows
/// keep their rows.
pub fn is_dial_window(spec: Option<&CardSpec>, b: &Bucket) -> bool {
    !b.info_only && !b.unavailable && display_of(spec, b) == "percent"
}

#[cfg(test)]
mod dial_tests {
    use super::dial;

    #[test]
    fn arc_runs_clockwise_from_lower_left_to_lower_right() {
        assert_eq!(dial::angle_at(0.0), 135.0);
        assert_eq!(dial::angle_at(0.5), 270.0); // the top
        assert_eq!(dial::angle_at(1.0), 405.0);
        assert_eq!(dial::used_pct(22.0), 22.0);
        assert_eq!(dial::used_pct(130.0), 100.0);
        assert_eq!(dial::columns(256.0), 2);
        assert_eq!(dial::columns(60.0), 1);
        assert_eq!(dial::card_columns(1312.0), 4);
        assert_eq!(dial::card_columns(200.0), 1);
        // A dial card's body holds two dials.
        assert_eq!(dial::columns(dial::CARD_MIN_W - 24.0), 2);
    }
}
