use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const EXHAUSTED_PRIORITY: i64 = 999;

fn default_true() -> bool {
    true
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
    pub routing_priority: i64,
    #[serde(default)]
    pub unavailable: bool,
    #[serde(default)]
    pub unavailable_reason: Option<String>,
    #[serde(default)]
    pub info_only: bool,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CardWindow {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub hours: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CardSpec {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub palette: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub website: Option<String>,
    #[serde(default = "default_true")]
    pub shown: bool,
    #[serde(default)]
    pub order: i64,
    #[serde(default)]
    pub windows: Vec<CardWindow>,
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

pub fn bar_rgb(used_pct: f64) -> [u8; 3] {
    if used_pct >= 95.0 {
        hex3(0xdc2626)
    } else if used_pct >= 80.0 {
        hex3(0xf97316)
    } else if used_pct >= 60.0 {
        hex3(0xf59e0b)
    } else if used_pct >= 40.0 {
        hex3(0x0ea5e9)
    } else if used_pct >= 20.0 {
        hex3(0x10b981)
    } else {
        hex3(0x34d399)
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

fn order_key(spec: Option<&CardSpec>, b: &Bucket) -> (usize, u8, i64) {
    let windows = spec.map(|s| s.windows.as_slice()).unwrap_or(&[]);
    let oa = windows
        .iter()
        .position(|w| w.id == b.model_id)
        .unwrap_or(windows.len());
    let am = if b.tier_type == "metered" { 1u8 } else { 0u8 };
    let hours = spec_window(spec, b)
        .and_then(|w| w.hours)
        .or(b.capacity.limit_window_hours)
        .unwrap_or(999.0);
    // 1000x preserves 1-decimal hour precision while fitting an integer sort tuple.
    (oa, am, (hours * 1000.0).round() as i64)
}

pub fn build_groups(cards: &[CardSpec], buckets: &[Bucket]) -> Vec<CardGroup> {
    let card_by_id: HashMap<&str, &CardSpec> = cards.iter().map(|c| (c.id.as_str(), c)).collect();
    let hidden: HashSet<&str> = cards
        .iter()
        .filter(|c| !c.shown)
        .map(|c| c.id.as_str())
        .collect();

    let mut raw: BTreeMap<String, Vec<Bucket>> = BTreeMap::new();
    for b in buckets {
        if hidden.contains(b.provider.as_str()) {
            continue;
        }
        let key = format!("{}:{}", b.provider, b.account.as_deref().unwrap_or(""));
        raw.entry(key).or_default().push(b.clone());
    }

    let mut out: Vec<CardGroup> = Vec::with_capacity(raw.len());
    for (key, group_rows) in raw {
        let first = &group_rows[0];
        let provider = first.provider.clone();
        let account = first.account.clone();
        let spec = card_by_id.get(provider.as_str()).copied();
        let base_label = match spec {
            Some(c) if !c.label.is_empty() => c.label.clone(),
            _ => provider.clone(),
        };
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
            provider: provider.clone(),
            account,
            title,
            sort_label: base_label,
            palette: spec
                .map(|c| c.palette.clone())
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| "zinc".into()),
            console_url: spec
                .and_then(|c| c.url.clone().or_else(|| c.website.clone()))
                .filter(|u| !u.is_empty()),
            rows,
        });
    }
    out.sort_by(|a, b| a.sort_label.cmp(&b.sort_label).then_with(|| a.account.cmp(&b.account)));
    out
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
            routing_priority: 10,
            unavailable: false,
            unavailable_reason: None,
            info_only: false,
            notes: None,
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
}
