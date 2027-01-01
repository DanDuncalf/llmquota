use llmquota_egui::palette;
use crate::settings_menu::SettingsAction;
use crate::{pulse_widget, servers_ui, settings_menu, theme};
use llmquota_egui::compact;
use llmquota_egui::logos::LogoFetcher;
use eframe::egui;
use llmquota_egui::client::{Command, Target, WorkerEvent, WorkerHandle};
use llmquota_egui::model::{
    build_card_shown_body, build_groups, display_of, lead_bucket,
    move_key, now_epoch, resolve_renewal, sort_groups, today_naive_date, Bucket,
    CardGroup, CardSpec, DashboardResponse, DetectedProvider, DiscoverResponse, ProviderModels,
    PulseSettingsView, SortMode, UsagePulseProvider,
};
use llmquota_egui::prefs::{self, UiPrefs};
use llmquota_egui::provider_card::{self, CardView};
use llmquota_egui::pulse::{format_pulse_refresh, pulse_key, select_pulse_view};
use llmquota_egui::service::open_url_detached;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Dashboard,
    Cards,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CardsPill {
    All,
    Shown,
    Detected,
    HasScraper,
    NoScraper,
}


pub fn column_count(avail_w: f32) -> usize {
    if !avail_w.is_finite() || avail_w <= 0.0 {
        return 1;
    }
    ((avail_w / 360.0).floor() as usize).clamp(1, 4)
}

pub fn grid_column_count(avail_w: f32, compact: bool) -> usize {
    if !avail_w.is_finite() || avail_w <= 0.0 {
        return 1;
    }
    if compact {
        ((avail_w + 12.0) / 222.0).floor().max(1.0) as usize
    } else {
        column_count(avail_w)
    }
}

pub fn plural_word(n: usize, word: &str) -> String {
    if n == 1 {
        format!("{n} {word}")
    } else {
        format!("{n} {word}s")
    }
}

pub fn format_time_since_secs(elapsed_secs: Option<i64>) -> String {
    let Some(raw) = elapsed_secs else {
        return "—".to_string();
    };
    let sec = raw.max(0);
    if sec < 60 {
        format!("{sec}s ago")
    } else {
        let min = sec / 60;
        if min < 60 {
            format!("{min}m ago")
        } else {
            format!("{}h ago", min / 60)
        }
    }
}

pub fn time_since_rfc3339(ts: &str, now: i64) -> Option<String> {
    let trimmed = ts.trim();
    if trimmed.is_empty() {
        return None;
    }
    let dt = chrono::DateTime::parse_from_rfc3339(trimmed).ok()?;
    Some(format_time_since_secs(Some((now - dt.timestamp()).max(0))))
}

pub fn version_label_from_package_json(raw: &str) -> String {
    let ver = serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .and_then(|v| v.get("version")?.as_str().map(str::trim).map(str::to_owned))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    if ver.starts_with('v') {
        ver
    } else {
        format!("v{ver}")
    }
}

/// The server's version label ("v0.14.4") when it differs from this app's
/// (`app` as `app_version_label` gives it); None when they match or the
/// server did not say.
pub fn server_version_mismatch(app: &str, server: Option<&str>) -> Option<String> {
    let server = server?.trim();
    if server.is_empty() {
        return None;
    }
    let label = if server.starts_with('v') { server.to_string() } else { format!("v{server}") };
    (label != app).then_some(label)
}

pub fn app_version_label() -> String {
    version_label_from_package_json(include_str!("../../../package.json"))
}

pub fn pulse_view_and_note(
    provider: &str,
    pulse_settings: Option<&PulseSettingsView>,
) -> (i64, String) {
    let default_view = pulse_settings
        .map(|ps| ps.settings.view_seconds)
        .unwrap_or(900);
    let view_seconds = pulse_settings
        .and_then(|ps| ps.settings.card_views.get(provider).copied().flatten())
        .unwrap_or(default_view);
    let default_refresh = pulse_settings
        .map(|ps| ps.settings.refresh_seconds)
        .unwrap_or(20);
    let sched = pulse_settings.and_then(|ps| ps.schedule.get(provider));
    let override_refresh = pulse_settings
        .and_then(|ps| ps.settings.cards.get(provider).copied().flatten());
    let configured = sched
        .map(|s| s.configured_seconds)
        .filter(|&s| s > 0)
        .unwrap_or_else(|| override_refresh.unwrap_or(default_refresh));
    let effective = sched
        .map(|s| s.effective_seconds)
        .filter(|&s| s > 0)
        .unwrap_or(configured);
    let quiet = sched.is_some_and(|s| s.quiet);
    let note = if quiet {
        format!("quiet · every {}", format_pulse_refresh(effective))
    } else {
        format!("refreshing every {}", format_pulse_refresh(effective))
    };
    (view_seconds, note)
}

/// The alert threshold (% used) marked on a card's dials: its own, else the
/// global one; None while alerts are off.
fn alert_mark(pulse: &PulseSettingsView, provider: &str) -> Option<f64> {
    let a = &pulse.settings.alerts;
    if !a.enabled {
        return None;
    }
    Some(a.cards.get(provider).copied().flatten().unwrap_or(a.used_pct_threshold) as f64)
}

pub fn estimate_card_height(
    group: &CardGroup,
    spec: Option<&CardSpec>,
    models: Option<&ProviderModels>,
    compact: bool,
    card_w: f32,
    has_alias: bool,
    dials: bool,
) -> f32 {
    let pad = if compact { 12.0 } else { 16.0 };
    let body_w = (card_w - 2.0 * pad).max(120.0);
    let mut h = 2.0 * pad + 32.0 + 27.0;

    if lead_bucket(&group.all_buckets).is_some() {
        h += 29.0;
    }
    if group.account.as_deref().is_some_and(|s| !s.is_empty()) || has_alias {
        h += 21.0;
    }
    let billing = spec.and_then(|s| s.billing.as_ref());
    if resolve_renewal(&group.all_buckets, billing, today_naive_date()).is_some() {
        h += if body_w < 210.0 { 30.0 } else { 22.0 };
    }
    h += 15.0;

    let mut win_h = 0.0_f32;
    // Dials: each run of percent windows is lines of gauges.
    let mut dial_h = 0.0_f32;
    let mut run = 0usize;
    let cols = llmquota_egui::model::dial::columns(body_w);
    let mut flush = |run: &mut usize| {
        dial_h += run.div_ceil(cols) as f32 * llmquota_egui::model::dial::CELL_H;
        *run = 0;
    };
    if group.rows.is_empty() {
        win_h = 20.0;
    } else {
        let has_non_currency = group
            .all_buckets
            .iter()
            .any(|b| b.info_only || display_of(spec, b) != "currency");
        for (idx, row) in group.rows.iter().enumerate() {
            let b = &row.bucket;
            let first = idx == 0;
            if dials && llmquota_egui::model::is_dial_window(spec, b) {
                run += 1;
                continue;
            }
            flush(&mut run);
            let has_caption = b
                .capacity
                .limit_label
                .as_deref()
                .is_some_and(|s| !s.is_empty())
                || spec
                    .and_then(|s| s.windows.iter().find(|w| w.id == b.model_id))
                    .and_then(|w| w.limit_label.as_deref())
                    .is_some_and(|s| !s.is_empty());

            if !b.info_only && has_non_currency && display_of(spec, b) == "currency" {
                if !first {
                    win_h += if compact { 16.0 } else { 18.0 };
                }
                win_h += if body_w < 230.0 { 44.0 } else { 30.0 };
                if b.unavailable {
                    win_h += 6.0;
                }
            } else {
                if !first {
                    win_h += 19.0;
                }
                let lone_balance = !has_non_currency && group.rows.len() == 1;
                win_h += if lone_balance { 4.0 } else { 30.0 };
                if b.unavailable {
                    let reason = b
                        .unavailable_reason
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .or_else(|| b.notes.as_deref().filter(|s| !s.is_empty()))
                        .unwrap_or("unavailable");
                    let chars = ((body_w / 5.5).floor() as usize).max(16);
                    win_h += (reason.chars().count().div_ceil(chars).max(1) as f32) * 15.0;
                } else if b.info_only || display_of(spec, b) == "note" {
                    let text = b.notes.as_deref().filter(|s| !s.is_empty()).unwrap_or("—");
                    let chars = ((body_w / 5.5).floor() as usize).max(16);
                    win_h += (text.chars().count().div_ceil(chars).max(1) as f32) * 15.0;
                } else if display_of(spec, b) == "currency" {
                    let has_bal = b.capacity.balance_usd.is_some_and(f64::is_finite);
                    let has_spend = b.capacity.spend_usd.is_some_and(f64::is_finite);
                    let has_cr = b.capacity.balance_credits.is_some_and(f64::is_finite);
                    if has_bal && has_spend {
                        win_h += if body_w < 230.0 { 58.0 } else { 46.0 };
                    } else if has_bal || has_cr || has_spend {
                        win_h += 26.0 + if has_caption { 16.0 } else { 0.0 };
                    } else {
                        win_h += 18.0;
                    }
                } else {
                    win_h += 10.0
                        + if compact { 4.0 } else { 6.0 }
                        + if compact { 25.0 } else { 29.0 }
                        + if has_caption { 16.0 } else { 0.0 };
                }
                win_h += 7.0;
            }
        }
    }
    flush(&mut run);
    // Two lines of dials show in full; more scroll inside the card.
    h += win_h.min(if compact { 384.0 } else { 320.0 }) + dial_h.min(2.0 * llmquota_egui::model::dial::CELL_H);

    let credit_ids: HashSet<&str> = group
        .all_buckets
        .iter()
        .flat_map(|b| b.reset_credits.iter().map(|c| c.id.as_str()))
        .collect();
    if !credit_ids.is_empty() {
        h += 51.0 + (credit_ids.len() as f32) * 20.0;
    }

    if let Some(m) = models.filter(|m| !m.usage.is_empty() || m.monthly.is_some()) {
        h += 41.0;
        if !m.usage.is_empty() {
            h += 25.0 + (m.usage.len() as f32) * 23.0;
        }
        if m.monthly.is_some() {
            h += if body_w < 240.0 { 38.0 } else { 24.0 };
        }
        if !m.usage.is_empty() {
            if let Some(note) = m.note.as_deref().filter(|s| !s.is_empty()) {
                let chars = ((body_w / 5.2).floor() as usize).max(18);
                h += 6.0 + (note.chars().count().div_ceil(chars).max(1) as f32) * 14.0;
            }
        }
    }

    h + 8.0
}

pub fn card_matches_filter(card: &CardSpec, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    if card.id.to_lowercase().contains(&q)
        || card.label.to_lowercase().contains(&q)
        || card
            .company
            .as_deref()
            .unwrap_or("")
            .to_lowercase()
            .contains(&q)
    {
        return true;
    }
    card.extra
        .get("aliases")
        .and_then(|v| v.as_array())
        .is_some_and(|arr| {
            arr.iter()
                .filter_map(|a| a.as_str())
                .any(|a| a.to_lowercase().contains(&q))
        })
}

/// The Cards table's Data cell: how the card gets its numbers (from the
/// server's `data_method`), and what's wrong when nothing arrives.
pub fn card_data_cell(card: &CardSpec, buckets: &[&Bucket]) -> (String, Option<String>) {
    let method = card.extra.get("data_method").and_then(|v| v.as_str()).filter(|m| !m.is_empty());
    let problem = if !card.shown {
        Some("hidden".to_string())
    } else if method.is_none() {
        None
    } else if buckets.is_empty() {
        Some("waiting for data".to_string())
    } else if buckets.iter().all(|b| b.unavailable) {
        let b = buckets[0];
        Some(
            b.unavailable_reason
                .as_deref()
                .or(b.notes.as_deref())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("unavailable")
                .to_string(),
        )
    } else {
        None
    };
    (method.unwrap_or("No scraper").to_string(), problem)
}

/// The Cards table's Updated cell: the newest reading's age, or "—".
pub fn card_updated_cell(buckets: &[&Bucket], now: i64) -> String {
    buckets
        .iter()
        .filter(|b| !b.unavailable)
        .filter_map(|b| chrono::DateTime::parse_from_rfc3339(b.last_updated.trim()).ok())
        .map(|d| d.timestamp())
        .max()
        .map_or_else(|| "\u{2014}".to_string(), |t| format_time_since_secs(Some((now - t).max(0))))
}

pub fn orphan_provider_ids(cards: &[CardSpec], buckets: &[Bucket]) -> Vec<String> {
    let known: HashSet<&str> = cards.iter().map(|c| c.id.as_str()).collect();
    let mut ids = BTreeSet::new();
    for b in buckets {
        if !known.contains(b.provider.as_str()) {
            ids.insert(b.provider.clone());
        }
    }
    ids.into_iter().collect()
}

/// Where the hover card goes: beside the row when it fits, else under (or
/// over) it, inside the window.
pub fn hover_card_pos(anchor: egui::Rect, size: egui::Vec2, screen: egui::Rect) -> egui::Pos2 {
    let m = 8.0;
    let (x, y) = if anchor.right() + m + size.x <= screen.right() - m {
        (anchor.right() + m, anchor.top() - m)
    } else if anchor.left() - m - size.x >= screen.left() + m {
        (anchor.left() - m - size.x, anchor.top() - m)
    } else if anchor.bottom() + 4.0 + size.y <= screen.bottom() - m {
        (screen.right() - m - size.x, anchor.bottom() + 4.0)
    } else {
        (screen.right() - m - size.x, anchor.top() - 4.0 - size.y)
    };
    egui::pos2(
        x.clamp(screen.left() + m, (screen.right() - m - size.x).max(screen.left() + m)),
        y.clamp(screen.top() + m, (screen.bottom() - m - size.y).max(screen.top() + m)),
    )
}

pub struct LlmQuotaApp {
    handle: WorkerHandle,
    prefs_path: Option<PathBuf>,
    prefs: UiPrefs,
    view: View,
    card_filter: String,
    snapshot: Option<DashboardResponse>,
    groups: Vec<CardGroup>,
    status_text: String,
    ready: bool,
    refreshing: bool,
    last_fetch_at: Option<Instant>,
    notice: String,
    inflight: HashSet<String>,
    settings_pending: bool,
    catalog_open: HashSet<String>,
    drag_key: Option<String>,
    drag_offset: egui::Vec2,
    drag_size: egui::Vec2,
    card_rects: HashMap<String, egui::Rect>,
    version_label: String,
    /// The version the server reports (from its responses' header).
    server_version: Option<String>,
    logos: LogoFetcher,
    logo_tex: HashMap<String, egui::TextureHandle>,
    /// The compact-list row whose full card is showing, and the row's rect.
    hover: Option<(String, egui::Rect)>,
    hover_left_at: Option<Instant>,
    hover_card_rect: Option<egui::Rect>,
    logo_anim: theme::LogoAnimator,
    overlay_hovered: bool,
    overlay_menu_open: bool,
    /// The view the window was last sized for, the small list's locked
    /// height, and the window's last inner size (points).
    was_small: Option<bool>,
    locked_h: Option<f32>,
    small_width: Option<f32>,
    last_inner: Option<egui::Vec2>,
    /// Where the window's top-left corner is, kept in prefs on exit.
    last_pos: Option<egui::Pos2>,
    /// The theme last applied (None until the first frame).
    light: Option<bool>,
    /// The window level last sent (None until the first frame).
    on_top: Option<bool>,
    /// This computer's API (`http://127.0.0.1:8787`) and whether its daemon
    /// is installed here (a client-only install lists remote servers only).
    local_base: String,
    has_local: bool,
    /// What the server on screen grants this computer: None here, else "read" or "admin".
    role: Option<String>,
    /// The server's own settings from the last snapshot (before this
    /// window's graph ranges are laid over them).
    server_pulse: Option<llmquota_egui::model::PulseSettings>,
    /// A remote server's refusal code, while it refuses.
    remote_problem: Option<String>,
    /// This computer's remote access settings, once asked for.
    access: Option<serde_json::Value>,
    access_asked: bool,
    discover: Option<DiscoverResponse>,
    discover_asked: bool,
    discovering: bool,
    card_pill: CardsPill,
    picker_open: bool,
    picker_onboarding: bool,
    picker_selected: BTreeSet<String>,
    picker_filter: String,
    picker_show_templates: bool,
    picker_busy: bool,
    picker_error: Option<String>,
    show_links: bool,
    /// The Servers and Remote access dialogs (from Settings).
    servers_open: bool,
    access_open: bool,
    /// The port dialog: (wanted port, port in use now, the box's text).
    port_prompt: Option<(u16, u16, String)>,
    /// The notice last drawn and when it first showed (notes fade after 5 s).
    notice_seen: (String, Instant),
    dialog: Option<servers_ui::ServerDialog>,
    confirm: Option<servers_ui::Confirm>,
    title: String,
}

impl LlmQuotaApp {
    pub fn new(handle: WorkerHandle, prefs_path: Option<PathBuf>, base_url: String, has_local: bool) -> Self {
        let mut prefs: UiPrefs = prefs_path.as_deref().map(prefs::load).unwrap_or_default();
        if !has_local && prefs.active().is_none() {
            // Nothing to start here: show the first added server.
            if let Some(first) = prefs.servers.first() {
                prefs.active_server = first.id.clone();
            }
        }
        let mut app = Self {
            handle,
            prefs_path,
            prefs,
            view: View::Dashboard,
            card_filter: String::new(),
            snapshot: None,
            groups: Vec::new(),
            status_text: "Connecting to LLMQuota API on 127.0.0.1 ...".into(),
            ready: false,
            refreshing: false,
            last_fetch_at: None,
            notice: String::new(),
            inflight: HashSet::new(),
            settings_pending: false,
            catalog_open: HashSet::new(),
            drag_key: None,
            drag_offset: egui::Vec2::ZERO,
            drag_size: egui::Vec2::ZERO,
            card_rects: HashMap::new(),
            version_label: app_version_label(),
            server_version: None,
            logos: LogoFetcher::new(base_url.clone()),
            logo_tex: HashMap::new(),
            hover: None,
            hover_left_at: None,
            hover_card_rect: None,
            logo_anim: theme::LogoAnimator::default(),
            overlay_hovered: false,
            overlay_menu_open: false,
            was_small: None,
            locked_h: None,
            small_width: None,
            last_inner: None,
            last_pos: None,
            light: None,
            on_top: None,
            local_base: base_url,
            has_local,
            role: None,
            server_pulse: None,
            remote_problem: None,
            access: None,
            access_asked: false,
            discover: None,
            discover_asked: false,
            discovering: false,
            card_pill: CardsPill::All,
            picker_open: false,
            picker_onboarding: false,
            picker_selected: BTreeSet::new(),
            picker_filter: String::new(),
            picker_show_templates: false,
            picker_busy: false,
            picker_error: None,
            show_links: false,
            servers_open: false,
            access_open: false,
            port_prompt: None,
            notice_seen: (String::new(), Instant::now()),
            dialog: None,
            confirm: None,
            title: String::new(),
        };
        if app.prefs.active().is_some() {
            app.retarget();
        } else if !has_local {
            app.status_text = "No llmquota server yet: add one from its link in Settings.".into();
            app.dialog = Some(servers_ui::ServerDialog::add(None));
        }
        app
    }

    /// Point the worker and the logos at the server on screen.
    fn retarget(&mut self) {
        let target = match self.prefs.active() {
            Some(s) => Target { base: s.url.clone(), key: Some(s.key.clone()), fp: s.fp.clone() },
            None => Target::local(self.local_base.clone()),
        };
        self.logos = LogoFetcher::for_server(target.base.clone(), target.key.clone(), target.fp.clone());
        self.logo_tex.clear();
        self.snapshot = None;
        self.groups.clear();
        self.role = self.prefs.active().map(|s| s.role.clone()).filter(|r| !r.is_empty());
        self.remote_problem = None;
        self.ready = false;
        self.inflight.clear();
        self.settings_pending = false;
        self.status_text = format!("Connecting to {} ...", self.prefs.active_alias());
        let _ = self.handle.tx.send(Command::SetTarget(target));
    }

    fn switch_server(&mut self, id: String) {
        self.prefs.active_server = id;
        self.save_prefs();
        self.retarget();
    }

    fn read_only(&self) -> bool {
        self.role.as_deref() == Some("read")
    }

    /// This window's graph range (kept in its prefs, never on the server):
    /// one card's, or with no card the default.
    fn set_graph_view(&mut self, card: Option<&str>, seconds: Option<i64>) {
        let server = self.server_pulse.clone().unwrap_or_default();
        self.prefs.set_view(&server, card, seconds);
        self.save_prefs();
        if let Some(ps) = self.snapshot.as_mut().and_then(|d| d.pulse_settings.as_mut()) {
            ps.settings = server;
            self.prefs.apply_views(&mut ps.settings);
        }
    }

    fn server_rows(&self) -> Vec<settings_menu::ServerRow> {
        let dot = |active: bool| -> egui::Color32 {
            if !active {
                theme::ZINC_500()
            } else if self.remote_problem.is_some() {
                palette::rgb(0xEF, 0x44, 0x44)
            } else if self.ready {
                palette::rgb(0x10, 0xB9, 0x81)
            } else {
                palette::rgb(0xF5, 0x9E, 0x0B)
            }
        };
        let mut rows = Vec::new();
        if self.has_local {
            let active = self.prefs.active().is_none();
            rows.push(settings_menu::ServerRow { id: String::new(), alias: self.prefs.local_name().to_string(), address: String::new(), badge: "", active, dot: dot(active) });
        }
        for s in &self.prefs.servers {
            let active = self.prefs.active_server == s.id;
            let badge = match s.role.as_str() {
                "admin" => "Admin",
                "read" => "Read-only",
                _ => "",
            };
            rows.push(settings_menu::ServerRow { id: s.id.clone(), alias: s.alias.clone(), address: s.url.trim_start_matches("http://").to_string(), badge, active, dot: dot(active) });
        }
        rows
    }

    /// New alerts become system notifications, titled with the server's alias.
    fn notify_alerts(&mut self) {
        let Some(d) = &self.snapshot else { return };
        let ids: Vec<String> = d.alerts.iter().map(|a| a.id.clone()).collect();
        let toast = d.pulse_settings.as_ref().map(|p| p.settings.alerts.enabled && p.settings.alerts.toast).unwrap_or(true);
        let messages: HashMap<String, String> = d.alerts.iter().map(|a| (a.id.clone(), a.message.clone())).collect();
        let before = self.prefs.clone();
        let new = self.prefs.take_new_alerts(&ids);
        if self.prefs != before {
            self.save_prefs();
        }
        if !toast {
            return;
        }
        let alias = self.prefs.active_alias().to_string();
        for id in new {
            let text = format!("{alias}: {}", messages.get(&id).cloned().unwrap_or(id));
            std::thread::spawn(move || {
                let _ = notify_rust::Notification::new().appname("LLMQuota").summary(&text).show();
            });
        }
    }

    fn handle_server_action(&mut self, ctx: &egui::Context, action: SettingsAction) {
        match action {
            SettingsAction::SwitchServer(id) => self.switch_server(id),
            SettingsAction::AddServer => {
                self.dialog = Some(servers_ui::ServerDialog::add(None));
            }
            SettingsAction::EditServer(id) => {
                if let Some(s) = self.prefs.servers.iter().find(|s| s.id == id) {
                    self.dialog = Some(servers_ui::ServerDialog::edit(s, false));
                }
            }
            SettingsAction::RemoveServer(id) => {
                if let Some(s) = self.prefs.servers.iter().find(|s| s.id == id) {
                    self.confirm = Some(servers_ui::Confirm::remove(s));
                }
            }
            SettingsAction::CopyServerLink(id) => {
                if let Some(s) = self.prefs.servers.iter().find(|s| s.id == id) {
                    ctx.copy_text(s.link());
                    self.notice = format!("Copied the link to {}", s.alias);
                }
            }
            SettingsAction::CopyText(text) => {
                ctx.copy_text(text);
                self.notice = "Link copied".into();
            }
            SettingsAction::ToggleShowLinks => self.show_links = !self.show_links,
            SettingsAction::OpenServers => self.servers_open = true,
            SettingsAction::OpenRemoteAccess => self.access_open = true,
            SettingsAction::SetLan(on) => {
                let _ = self.handle.tx.send(Command::SetLan(on));
            }
            SettingsAction::ResetKey(role) => self.confirm = Some(servers_ui::Confirm::reset(&role)),
            SettingsAction::SetTls(on) => self.confirm = Some(servers_ui::Confirm::tls(on)),
            _ => {}
        }
    }

    fn seed_picker_selection(&mut self, onboarding: bool) {
        self.picker_selected.clear();
        if onboarding {
            if let Some(disc) = &self.discover {
                for d in &disc.detected {
                    if d.confidence == "high" && d.has_scraper {
                        self.picker_selected.insert(d.id.clone());
                    }
                }
            }
            if !self.picker_selected.is_empty() {
                return;
            }
        }
        if let Some(snap) = &self.snapshot {
            for c in &snap.cards {
                if c.shown {
                    self.picker_selected.insert(c.id.clone());
                }
            }
        }
    }

    /// The dialogs over the window: Add or Edit server, and the yes/no box.
    fn draw_dialogs(&mut self, ctx: &egui::Context) {
        self.draw_provider_picker(ctx);
        // Servers and Remote access sit under the toolbar; an Add, Edit or
        // confirm box they open is drawn after them, so it shows on top.
        if self.servers_open {
            let rows = self.server_rows();
            let mut close = false;
            let picked = settings_menu::show_dialog(ctx, "Servers", 300.0, |ui| {
                let a = settings_menu::servers_list(ui, &rows);
                ui.add_space(8.0);
                close = settings_menu::ok_row(ui);
                a
            })
            .flatten();
            if close {
                self.servers_open = false;
            }
            if let Some(a) = picked {
                self.handle_server_action(ctx, a);
            }
        }
        if self.access_open {
            let on_this_computer = self.prefs.active().is_none() && self.has_local;
            let mut close = !on_this_computer;
            let picked = match (&self.access, on_this_computer) {
                (Some(access), true) => {
                    let access = access.clone();
                    let show = self.show_links;
                    settings_menu::show_dialog(ctx, "Remote access", 320.0, |ui| {
                        let a = settings_menu::remote_access_body(ui, &access, show);
                        close = settings_menu::ok_row(ui);
                        a
                    })
                    .flatten()
                }
                _ => None,
            };
            if close {
                self.access_open = false;
            }
            if let Some(a) = picked {
                self.handle_server_action(ctx, a);
            }
        }
        if let Some((wanted, port, text)) = &mut self.port_prompt {
            let (wanted, port) = (*wanted, *port);
            let mut ok = false;
            settings_menu::show_dialog(ctx, "Port in use", 300.0, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Another program is using port {wanted}, so llmquota is using port {port}. It will keep this port from now on, so links you share keep working. You can change it here."
                    ))
                    .size(12.0),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Port");
                    let valid = text.trim().parse::<i64>().ok().and_then(llmquota_core::port::valid_choice).is_some();
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(70.0).text_color(if valid { ui.visuals().text_color() } else { egui::Color32::from_rgb(0xF8, 0x71, 0x71) }));
                    ok |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                });
                ui.add_space(6.0);
                ok |= ui.button("OK").clicked();
            });
            if ok {
                if let Some(n) = text.trim().parse::<i64>().ok().and_then(llmquota_core::port::valid_choice) {
                    let _ = self.handle.tx.send(Command::SetPort(n));
                    self.port_prompt = None;
                }
            }
        }
        if let Some(d) = &mut self.dialog {
            match d.show(ctx, &self.prefs) {
                servers_ui::DialogOutcome::Open => {}
                servers_ui::DialogOutcome::Cancel => self.dialog = None,
                servers_ui::DialogOutcome::Save(server) => {
                    self.dialog = None;
                    let id = server.id.clone();
                    match self.prefs.servers.iter_mut().find(|s| s.id == id) {
                        Some(s) => *s = server,
                        None => self.prefs.servers.push(server),
                    }
                    self.switch_server(id);
                }
            }
        }
        if let Some(c) = &self.confirm {
            if let Some(yes) = c.show(ctx) {
                let action = c.action.clone();
                self.confirm = None;
                match (yes, action) {
                    (true, servers_ui::ConfirmAction::SetTls(on)) => {
                        let _ = self.handle.tx.send(Command::SetTls(on));
                    }
                    (true, servers_ui::ConfirmAction::ResetKey(role)) => {
                        let _ = self.handle.tx.send(Command::ResetKey(role));
                    }
                    (true, servers_ui::ConfirmAction::RemoveServer(id)) => {
                        let was_active = self.prefs.active_server == id;
                        self.prefs.servers.retain(|s| s.id != id);
                        if was_active {
                            let next = if self.has_local { String::new() } else { self.prefs.servers.first().map(|s| s.id.clone()).unwrap_or_default() };
                            self.switch_server(next);
                        } else {
                            self.save_prefs();
                        }
                    }
                    _ => {}
                }
            }
        }
        let title = match self.prefs.active() {
            Some(s) => format!("LLMQuota \u{00b7} {}", s.alias),
            None => "LLMQuota".to_string(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn send_command(&mut self, cmd: Command) -> bool {
        let track_id = match &cmd {
            Command::RefreshCard(id) => Some(id.clone()),
            Command::SetCardShown { card_id, .. } => Some(card_id.clone()),
            _ => None,
        };
        if self.read_only() && matches!(cmd, Command::RefreshCard(_) | Command::SetCardShown { .. } | Command::PutSettings(_)) {
            self.notice = format!("Read-only link: change this on {}, or add its admin link", self.prefs.active_alias());
            return false;
        }
        let is_put_settings = matches!(cmd, Command::PutSettings(_));
        if let Some(id) = &track_id {
            if self.inflight.contains(id) {
                return false;
            }
        }
        if is_put_settings && self.settings_pending {
            return false;
        }
        if self.handle.tx.send(cmd).is_err() {
            return false;
        }
        if let Some(id) = track_id {
            self.inflight.insert(id);
        } else if is_put_settings {
            self.settings_pending = true;
        }
        true
    }

    fn save_prefs(&mut self) {
        if let Some(path) = &self.prefs_path {
            if let Err(e) = prefs::save(path, &self.prefs) {
                self.notice = format!("Could not save UI prefs: {e}");
            }
        }
    }

    fn rebuild_groups(&mut self) {
        let Some(d) = &self.snapshot else {
            self.groups.clear();
            return;
        };
        let mut groups = build_groups(&d.cards, &d.state.buckets);
        let mode = SortMode::from_str_lossy(&self.prefs.sort_mode);
        sort_groups(
            &mut groups,
            mode,
            self.prefs.order(),
            &d.cards,
            now_epoch(),
        );
        if self.prefs.sort_reversed {
            groups.reverse();
        }
        // Cards with no usable window sit at the bottom, or leave if asked.
        let (live, dead): (Vec<CardGroup>, Vec<CardGroup>) =
            groups.into_iter().partition(|g| !compact::fully_unavailable(g));
        self.groups = live;
        if !self.prefs.hide_unavailable {
            self.groups.extend(dead);
        }
    }

    fn set_sort_mode(&mut self, mode: SortMode) {
        if self.prefs.sort_mode != mode.as_str() {
            self.prefs.sort_mode = mode.as_str().to_string();
            self.save_prefs();
            self.rebuild_groups();
        }
    }

    fn toggle_sort_reversed(&mut self) {
        self.prefs.sort_reversed = !self.prefs.sort_reversed;
        self.save_prefs();
        self.rebuild_groups();
    }

    fn drain_events(&mut self) {
        while let Ok(ev) = self.handle.rx.try_recv() {
            match ev {
                WorkerEvent::Status { text, ready } => {
                    self.status_text = text;
                    self.ready = ready;
                    if !ready {
                        self.refreshing = false;
                    }
                }
                WorkerEvent::Snapshot(mut d) => {
                    // The server's settings, with this window's graph ranges on top.
                    if let Some(ps) = d.pulse_settings.as_mut() {
                        self.server_pulse = Some(ps.settings.clone());
                        self.prefs.apply_views(&mut ps.settings);
                    }
                    self.snapshot = Some(*d);
                    self.ready = true;
                    self.refreshing = false;
                    self.remote_problem = None;
                    if self.access.is_none() {
                        self.access_asked = false; // ask again now that the daemon answers
                    }
                    if self.discover.is_none() && self.prefs.active().is_none() && self.has_local {
                        self.discover_asked = false;
                    }
                    self.last_fetch_at = Some(Instant::now());
                    self.rebuild_groups();
                    self.notify_alerts();
                }
                WorkerEvent::Remote { role, problem } => {
                    self.remote_problem = problem;
                    if let Some(role) = role {
                        self.role = Some(role.clone());
                        let id = self.prefs.active_server.clone();
                        if let Some(s) = self.prefs.servers.iter_mut().find(|s| s.id == id && s.role != role) {
                            s.role = role;
                            self.save_prefs();
                        }
                    }
                }
                WorkerEvent::Access(v) => self.access = Some(v),
                WorkerEvent::Discover(res) => {
                    self.discovering = false;
                    match res {
                        Ok(d) => {
                            let open_onboarding = d.needs_onboarding && !self.picker_open && self.prefs.active().is_none() && self.has_local;
                            self.discover = Some(d);
                            if open_onboarding {
                                self.picker_onboarding = true;
                                self.picker_open = true;
                                self.picker_error = None;
                                self.seed_picker_selection(true);
                            }
                        }
                        Err(msg) => {
                            if self.picker_open {
                                self.picker_error = Some(msg);
                            }
                        }
                    }
                }
                WorkerEvent::CardsSelected(res) => {
                    self.picker_busy = false;
                    match res {
                        Ok(msg) => {
                            self.picker_open = false;
                            self.picker_error = None;
                            if !msg.is_empty() {
                                self.notice = msg;
                            }
                            if self.prefs.active().is_none() && self.has_local {
                                self.discovering = true;
                                let _ = self.handle.tx.send(Command::Discover);
                            }
                        }
                        Err(msg) => {
                            self.picker_error = Some(msg.clone());
                            self.notice = msg;
                        }
                    }
                }
                WorkerEvent::ServerVersion(v) => self.server_version = v,
                WorkerEvent::LocalBase(base) => {
                    self.local_base = base;
                    if self.prefs.active().is_none() {
                        self.logos = LogoFetcher::for_server(self.local_base.clone(), None, None);
                        self.logo_tex.clear();
                    }
                }
                WorkerEvent::PortPrompt { wanted, port } => self.port_prompt = Some((wanted, port, port.to_string())),
                WorkerEvent::ActionDone { card_id, message } => {
                    match card_id {
                        Some(id) => {
                            self.inflight.remove(&id);
                        }
                        None => {
                            self.settings_pending = false;
                        }
                    }
                    self.notice = message;
                }
            }
        }
    }

    fn draw_header(&mut self, ui: &mut egui::Ui, content_w: f32) {
        let mut next_view: Option<View> = None;
        let mut toggle_layout = false;
        let mut sort_action: Option<settings_menu::SortControlAction> = None;
        let mut action: Option<SettingsAction> = None;

        let card_count = self.snapshot.as_ref().map(|d| d.cards.len()).unwrap_or(0);
        let source = self.snapshot.as_ref().map(|d| d.state.source.clone()).unwrap_or_default();
        let source = source.as_str();
        let generated_at = self.snapshot.as_ref().map(|d| d.state.generated_at.clone()).unwrap_or_default();
        let generated_at = generated_at.as_str();
        let fetched_str = format_time_since_secs(
            self.last_fetch_at
                .map(|t| t.elapsed().as_secs().min(i64::MAX as u64) as i64),
        );
        let mut footer = vec![format!(
            "LLMQuota {} · {}",
            self.version_label,
            if source == "mock" { "mock data" } else { "live data" }
        )];
        footer.push(match time_since_rfc3339(generated_at, now_epoch()) {
            Some(st) => format!("fetched {fetched_str} · state {st}"),
            None => format!("fetched {fetched_str}"),
        });
        let default_pulse = PulseSettingsView::default();
        let list = self.prefs.list_layout();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (icon_rect, icon_resp) =
                ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
            let title = ui.add(
                egui::Label::new(
                    egui::RichText::new("LLMQuota")
                        .font(theme::semibold_font(14.0))
                        .color(theme::ZINC_100()),
                )
                .sense(egui::Sense::click()),
            );
            let logo_hovered = icon_resp.hovered() || title.hovered();
            let motion = self.logo_anim.update(logo_hovered, ui.input(|i| i.time));
            if motion.animating {
                ui.ctx().request_repaint();
            }
            theme::draw_threadbull_logo(ui, icon_rect, motion);
            if logo_hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if icon_resp.clicked() || title.clicked() {
                let _ = open_url_detached("https://threadbull.com");
            }
            title.on_hover_text("LLMQuota by Threadbull — threadbull.com");
            // This app's version, and the server's when it differs.
            let mismatch = server_version_mismatch(&self.version_label, self.server_version.as_deref());
            ui.add(egui::Label::new(egui::RichText::new(&self.version_label).size(10.0).color(theme::ZINC_500())).selectable(false))
                .on_hover_text(format!("This app's version: {}", self.version_label));
            if let Some(server) = &mismatch {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("server version {server} \u{26a0}")).size(10.0).color(theme::AMBER_300()),
                    )
                    .selectable(false),
                )
                .on_hover_text(format!(
                    "The versions don't match: this app is {} and the server is {server}. Update the older one.",
                    self.version_label
                ));
            }
            self.draw_switcher(ui);
            // The one update time on screen: when the scraper last wrote state.json
            // (left out while a version warning or narrow compact list needs the room).
            if (!list || content_w >= 460.0)
                && mismatch.is_none()
            {
                if let Some(age) = time_since_rfc3339(generated_at, now_epoch()) {
                    ui.add(
                        egui::Label::new(egui::RichText::new(format!("updated {age}")).size(10.0).color(theme::ZINC_500()))
                            .selectable(false),
                    )
                    .on_hover_text("When the data was last written");
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if self.view == View::Dashboard && list {
                    // The small list has no Cards button: it is reached from the full cards.
                } else if self.view == View::Dashboard {
                    if theme::web_text_button(
                        ui,
                        "Cards",
                        false,
                        true,
                        6,
                        egui::vec2(10.0, 5.0),
                        &format!("Card registry ({card_count}) — show or hide card specs"),
                    )
                    .clicked()
                    {
                        next_view = Some(View::Cards);
                    }
                } else if theme::web_text_button(
                    ui,
                    "Dashboard",
                    false,
                    true,
                    6,
                    egui::vec2(10.0, 5.0),
                    "Back to the dashboard",
                )
                .clicked()
                {
                    next_view = Some(View::Dashboard);
                }

                let pulse_view = self
                    .snapshot
                    .as_ref()
                    .and_then(|d| d.pulse_settings.as_ref())
                    .unwrap_or(&default_pulse);
                let on_this_computer = self.prefs.active().is_none() && self.has_local;
                if on_this_computer && !self.access_asked {
                    self.access_asked = true;
                    let _ = self.handle.tx.send(Command::FetchAccess);
                }
                if on_this_computer && !self.discover_asked {
                    self.discover_asked = true;
                    self.discovering = true;
                    let _ = self.handle.tx.send(Command::Discover);
                }
                let local = settings_menu::LocalSettings {
                    hide_unavailable: self.prefs.hide_unavailable,
                    card_style: &self.prefs.card_style,
                    theme: &self.prefs.theme,
                    on_top: &self.prefs.on_top,
                    footer,
                    servers: self.server_rows(),
                    access: if on_this_computer { self.access.as_ref() } else { None },
                    server_name: self.prefs.active_alias(),
                    read_only: self.read_only(),
                };
                action = settings_menu::settings_menu(ui, pulse_view, self.settings_pending, &local);

                if self.view == View::Dashboard {
                    let tip = if list { "Show the full cards" } else { "Back to the compact list" };
                    if theme::web_icon_button(ui, false, true, tip, |painter, rect, col| {
                        theme::draw_layout_icon(painter, rect, list, col);
                    })
                    .clicked()
                    {
                        toggle_layout = true;
                    }
                    sort_action = settings_menu::sort_controls(
                        ui,
                        &self.prefs.sort_mode,
                        self.prefs.sort_reversed,
                        !self.prefs.order().is_empty(),
                        list,
                    );
                }
            });
        });

        if let Some(v) = next_view {
            self.view = v;
            if v != View::Dashboard {
                self.drag_key = None;
            }
            self.hover = None;
        }
        if toggle_layout {
            self.prefs.layout = if list { "cards" } else { "list" }.to_string();
            self.hover = None;
            self.drag_key = None;
            self.save_prefs();
        }
        if let Some(sa) = sort_action {
            match sa {
                settings_menu::SortControlAction::Mode(mode) => self.set_sort_mode(SortMode::from_str_lossy(&mode)),
                settings_menu::SortControlAction::ToggleReversed => self.toggle_sort_reversed(),
            }
        }
        match action {
            Some(SettingsAction::Server(cmd)) => {
                self.send_command(cmd);
            }
            Some(SettingsAction::HideUnavailable(hide)) => {
                self.prefs.hide_unavailable = hide;
                self.save_prefs();
                self.rebuild_groups();
            }
            Some(SettingsAction::CardStyle(s)) => {
                self.prefs.card_style = s;
                self.save_prefs();
            }
            Some(SettingsAction::GraphView(v)) => self.set_graph_view(None, Some(v)),
            Some(SettingsAction::Theme(t)) => {
                self.prefs.theme = t;
                self.save_prefs();
            }
            Some(SettingsAction::OnTop(v)) => {
                self.prefs.on_top = v;
                self.save_prefs();
            }
            Some(SettingsAction::Reload) if self.send_command(Command::FetchNow) => {
                self.refreshing = true;
            }
            Some(SettingsAction::Reload) => {}
            Some(other) => {
                let ctx = ui.ctx().clone();
                if matches!(other, SettingsAction::OpenServers | SettingsAction::OpenRemoteAccess) {
                    // The dialog takes the pane's place.
                    ui.memory_mut(|m| m.close_popup());
                }
                self.handle_server_action(&ctx, other);
            }
            None => {}
        }
    }

    /// Keep each view's window size: the small list takes its list's height
    /// (and grows while a pane is open); the full cards keep the size they had.
    fn size_window(&mut self, ctx: &egui::Context, small: bool, content_h: f32) {
        let inner = ctx.input(|i| i.viewport().inner_rect).map(|r| r.size());
        if self.was_small != Some(small) {
            if let (Some(was), Some(size)) = (self.was_small, inner) {
                self.remember_size(was, size);
            }
            let px = |v: u32, d: f32| if v > 0 { v as f32 } else { d };
            if small {
                self.small_width = Some(px(self.prefs.list_width, 360.0));
            } else {
                let size = egui::vec2(px(self.prefs.cards_width, 900.0), px(self.prefs.cards_height, 680.0));
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(300.0, 200.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(f32::INFINITY, f32::INFINITY)));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            }
            self.locked_h = None;
            self.was_small = Some(small);
        }
        if small {
            let pane = settings_menu::pane_bottom(ctx, egui::ViewportId::ROOT);
            let h = content_h.max(pane + 8.0).ceil();
            if h > 1.0 && self.locked_h != Some(h) {
                let w = self.small_width.take().or(inner.map(|s| s.x)).unwrap_or(360.0);
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(240.0, h)));
                ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(f32::INFINITY, h)));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
                self.locked_h = Some(h);
            }
        }
        if inner.is_some() {
            self.last_inner = inner;
        }
        if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
            self.last_pos = Some(r.min);
        }
    }

    fn remember_size(&mut self, small: bool, size: egui::Vec2) {
        let before = (self.prefs.list_width, self.prefs.cards_width, self.prefs.cards_height);
        if small {
            self.prefs.list_width = size.x.round() as u32;
        } else {
            self.prefs.cards_width = size.x.round() as u32;
            self.prefs.cards_height = size.y.round() as u32;
        }
        if before != (self.prefs.list_width, self.prefs.cards_width, self.prefs.cards_height) {
            self.save_prefs();
        }
    }

    /// Follow the Theme setting (System asks the OS through egui).
    /// Float above other windows per the Always on top setting (on in the
    /// small list by default); sent only when it changes.
    fn apply_on_top(&mut self, ctx: &egui::Context) {
        let on = self.prefs.on_top_now();
        if self.on_top != Some(on) {
            self.on_top = Some(on);
            let level = if on { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
        }
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        let light = match self.prefs.theme.as_str() {
            "light" => true,
            "dark" => false,
            _ => ctx.system_theme() == Some(egui::Theme::Light),
        };
        if self.light != Some(light) {
            self.light = Some(light);
            theme::apply_visuals(ctx, light);
        }
    }

    /// The card's logo texture, once the daemon has sent it.
    fn logo_texture(&mut self, ctx: &egui::Context, card_id: &str) -> Option<egui::TextureHandle> {
        if let Some(t) = self.logo_tex.get(card_id) {
            return Some(t.clone());
        }
        let logo = self.logos.take(card_id)?;
        let image = egui::ColorImage::from_rgba_unmultiplied([logo.width, logo.height], &logo.rgba);
        let tex = ctx.load_texture(format!("logo-{card_id}"), image, egui::TextureOptions::LINEAR);
        self.logo_tex.insert(card_id.to_string(), tex.clone());
        Some(tex)
    }

    fn draw_empty_state(&self, ui: &mut egui::Ui, content_w: f32) {
        if self.ready && self.snapshot.is_some() {
            theme::card_frame(false).show(ui, |ui| {
                ui.set_width((content_w - 32.0).max(160.0));
                ui.vertical_centered(|ui| {
                    ui.add_space(16.0);
                    ui.label(
                        egui::RichText::new("No buckets in state.")
                            .font(theme::semibold_font(14.0))
                            .color(theme::ZINC_300()),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Wait for the next scraper tick, or open Cards to show hidden cards.")
                            .size(12.0)
                            .color(theme::ZINC_500()),
                    );
                    ui.add_space(16.0);
                });
            });
        }
    }

    /// The compact list: one row per card, the full card on hover.
    fn draw_compact_list(&mut self, ui: &mut egui::Ui, content_w: f32) {
        ui.add_space(8.0);
        if self.groups.is_empty() {
            self.hover = None;
            self.draw_empty_state(ui, content_w);
            return;
        }
        // Textures first (needs &mut self), then draw from the snapshot.
        let ctx = ui.ctx().clone();
        let logos: Vec<Option<egui::TextureHandle>> = self
            .groups
            .clone()
            .iter()
            .map(|g| self.logo_texture(&ctx, &g.provider))
            .collect();
        let Some(d) = self.snapshot.as_ref() else {
            return;
        };
        let spec_by_id: HashMap<&str, &CardSpec> = d.cards.iter().map(|c| (c.id.as_str(), c)).collect();
        let models_by_key: HashMap<String, &ProviderModels> = d
            .state
            .provider_models
            .iter()
            .map(|pm| (pulse_key(&pm.provider, pm.account.as_deref()), pm))
            .collect();
        let pulse_by_key: HashMap<String, &UsagePulseProvider> = d
            .state
            .usage_pulse
            .as_ref()
            .map(|up| up.providers.iter().map(|p| (pulse_key(&p.provider, p.account.as_deref()), p)).collect())
            .unwrap_or_default();
        let top = d.summary.top_recommendation.as_ref();
        let default_pulse = PulseSettingsView::default();
        let pulse_view_settings = d.pulse_settings.as_ref().unwrap_or(&default_pulse);
        let empty_labels: HashMap<String, String> = HashMap::new();
        let now = now_epoch();
        let pointer = ui.input(|i| i.pointer.hover_pos());

        const ROW_H: f32 = 32.0;
        const SPARK_W: f32 = 72.0;
        let mut row_hit: Option<(String, egui::Rect)> = None;
        let mut over_spark = false;
        let is_dragging_any = self.drag_key.is_some();
        let main_popup_open = ui.memory(|m| m.any_popup_open());
        let dragged_idx = self
            .drag_key
            .as_deref()
            .and_then(|dk| self.groups.iter().position(|g| g.key == dk));
        let hover_target: Option<String> = if let (Some(dk), Some(p)) = (self.drag_key.as_deref(), pointer) {
            let exact = self
                .card_rects
                .iter()
                .find(|(k, r)| k.as_str() != dk && r.contains(p))
                .map(|(k, _)| k.clone());
            exact.or_else(|| {
                let first = self.groups.first().and_then(|g| self.card_rects.get(&g.key).map(|r| (&g.key, r)));
                let last = self.groups.last().and_then(|g| self.card_rects.get(&g.key).map(|r| (&g.key, r)));
                if let Some((fk, fr)) = first {
                    if p.y < fr.top() && fk.as_str() != dk {
                        return Some(fk.clone());
                    }
                }
                if let Some((lk, lr)) = last {
                    if p.y > lr.bottom() && lk.as_str() != dk {
                        return Some(lk.clone());
                    }
                }
                None
            })
        } else {
            None
        };
        let mut row_rects: Vec<(String, egui::Rect)> = Vec::with_capacity(self.groups.len());
        let mut started_drag: Option<(String, egui::Vec2, egui::Vec2)> = None;
        let mut stopped_drag = false;
        let mut list_x = ui.cursor().left();

        let frame_resp = egui::Frame::default()
            .fill(theme::SURFACE_850())
            .stroke(theme::card_border_stroke())
            .corner_radius(egui::CornerRadius::same(8))
            .show(ui, |ui| {
                ui.set_width(content_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, g) in self.groups.iter().enumerate() {
                    let spec = spec_by_id.get(g.provider.as_str()).copied();
                    let key = pulse_key(&g.provider, g.account.as_deref());
                    let summary = compact::row_summary(spec, g, now);
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(content_w, ROW_H), egui::Sense::click_and_drag());
                    if i == 0 {
                        list_x = rect.left();
                    }
                    row_rects.push((g.key.clone(), rect));
                    let painter = ui.painter_at(rect);
                    let is_dragged = self.drag_key.as_deref() == Some(g.key.as_str());
                    let is_drop_target = hover_target.as_deref() == Some(g.key.as_str());
                    let highlighted = !is_dragging_any && self.hover.as_ref().is_some_and(|(k, _)| k == &g.key);
                    if is_dragged {
                        painter.rect_filled(rect, egui::CornerRadius::ZERO, theme::SURFACE_900());
                    } else if is_drop_target || highlighted {
                        painter.rect_filled(rect, egui::CornerRadius::ZERO, theme::SURFACE_800());
                    }
                    if i > 0 {
                        painter.hline(rect.x_range(), rect.top(), egui::Stroke::new(1.0_f32, theme::SURFACE_700()));
                    }
                    let row_alpha = if is_dragged {
                        0.32
                    } else if summary.unavailable {
                        0.6
                    } else {
                        1.0
                    };
                    let fade = |c: egui::Color32| if row_alpha < 1.0 { c.gamma_multiply(row_alpha) } else { c };

                    // Logo (or a letter tile).
                    let logo_rect = egui::Rect::from_center_size(
                        egui::pos2(rect.left() + 18.0, rect.center().y),
                        egui::vec2(16.0, 16.0),
                    );
                    let label = spec.map(|s| s.label.as_str()).filter(|l| !l.is_empty()).unwrap_or(g.sort_label.as_str());
                    match &logos[i] {
                        Some(tex) => {
                            painter.image(
                                tex.id(),
                                logo_rect,
                                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                fade(egui::Color32::WHITE),
                            );
                        }
                        None => {
                            painter.rect_filled(logo_rect, egui::CornerRadius::same(4), fade(theme::SURFACE_600()));
                            painter.text(
                                logo_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                label.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
                                theme::semibold_font(9.0),
                                fade(theme::ZINC_200()),
                            );
                        }
                    }

                    // The logo opens the provider's console (the hover card has no footer here).
                    let console = match spec {
                        Some(sp) => sp.url.as_deref().filter(|u| !u.is_empty()),
                        None => g.console_url.as_deref().filter(|u| !u.is_empty()),
                    };
                    let logo_hit = egui::Rect::from_x_y_ranges(logo_rect.left() - 3.0..=logo_rect.right() + 3.0, rect.y_range());
                    let over_logo = !is_dragging_any && !main_popup_open && console.is_some() && resp.hovered() && pointer.is_some_and(|p| logo_hit.contains(p));
                    if over_logo {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            if let Some(url) = console {
                                let _ = open_url_detached(url);
                            }
                        }
                    }

                    // Values, right to left.
                    let mut x = rect.right() - 10.0;
                    let cy = rect.center().y;
                    let values_left_min = rect.right() - 10.0 - 104.0;
                    if summary.values.is_empty() {
                        let text = if summary.unavailable { "unavailable" } else { "—" };
                        let r = painter.text(egui::pos2(x, cy), egui::Align2::RIGHT_CENTER, text, egui::FontId::proportional(11.0), fade(theme::ZINC_500()));
                        x = r.left();
                    }
                    let mut titles = Vec::new();
                    for v in summary.values.iter().rev() {
                        let col = match v.tone {
                            compact::RowTone::Normal => theme::ZINC_100(),
                            compact::RowTone::Warn => theme::AMBER_300(),
                            compact::RowTone::Danger => palette::rgb(0xF8, 0x71, 0x71),
                            compact::RowTone::Money => theme::BLUE_300(),
                        };
                        let r = painter.text(egui::pos2(x, cy), egui::Align2::RIGHT_CENTER, &v.text, theme::mono_font(12.0), fade(col));
                        x = r.left() - 2.0;
                        if !v.tag.is_empty() {
                            let r = painter.text(egui::pos2(x, cy + 1.0), egui::Align2::RIGHT_CENTER, &v.tag, theme::mono_font(10.0), fade(theme::ZINC_500()));
                            x = r.left();
                        }
                        x -= 8.0;
                        titles.push(v.title.clone());
                    }
                    let values_left = x.min(values_left_min);

                    // Sparkline, then the name in what is left.
                    let spark_rect = egui::Rect::from_center_size(
                        egui::pos2(values_left - 4.0 - SPARK_W / 2.0, cy),
                        egui::vec2(SPARK_W, 20.0),
                    );
                    let mut has_spark = false;
                    if let Some(p) = pulse_by_key.get(&key) {
                        let (view_seconds, refresh_note) = pulse_view_and_note(&g.provider, d.pulse_settings.as_ref());
                        let pv = select_pulse_view(p, view_seconds);
                        has_spark = pv.totals.total.is_finite() && pv.totals.total > 0.0;
                        let labels = models_by_key.get(&key).map(|m| &m.catalog_labels).unwrap_or(&empty_labels);
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(spark_rect)
                                .layout(egui::Layout::left_to_right(egui::Align::Center))
                                .id_salt(("spark", &g.key)),
                        );
                        if is_dragged {
                            child.multiply_opacity(0.32);
                        }
                        pulse_widget::draw_sparkline(&mut child, &pv, &refresh_note, labels);
                    }
                    let name_left = logo_rect.right() + 8.0;
                    let name_rect = egui::Rect::from_min_max(
                        egui::pos2(name_left, rect.top()),
                        egui::pos2((spark_rect.left() - 6.0).max(name_left), rect.bottom()),
                    );
                    let np = ui.painter_at(name_rect);
                    let r = np.text(egui::pos2(name_left, cy), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.0), fade(theme::ZINC_200()));
                    let mut nx = r.right();
                    let alias = pulse_view_settings.settings.alias(&g.provider, g.account.as_deref());
                    if let Some(a) = alias.or(g.account.as_deref().filter(|a| !a.is_empty())) {
                        let col = if alias.is_some() { theme::ZINC_300() } else { theme::ZINC_500() };
                        let r = np.text(egui::pos2(nx, cy), egui::Align2::LEFT_CENTER, format!(" · {a}"), egui::FontId::proportional(12.0), fade(col));
                        nx = r.right();
                    }
                    if g.all_buckets.iter().any(|b| llmquota_egui::model::is_next_pick(b, top)) {
                        let sr = np.text(egui::pos2(nx + 4.0, cy), egui::Align2::LEFT_CENTER, "★", egui::FontId::proportional(10.0), fade(theme::AMBER_300()));
                        nx = sr.right();
                    }
                    let name_right = (nx + 4.0).clamp(name_left, name_rect.right());
                    let name_hit = egui::Rect::from_min_max(
                        egui::pos2(name_left, rect.top()),
                        egui::pos2(name_right, rect.bottom()),
                    );

                    // Insertion indicator bar for the hovered drop target.
                    if is_drop_target {
                        let line_y = if dragged_idx.is_some_and(|di| i < di) {
                            rect.top() + 1.0
                        } else {
                            rect.bottom() - 1.0
                        };
                        painter.hline(rect.x_range(), line_y, egui::Stroke::new(2.0_f32, theme::AMBER_300()));
                    }

                    let in_spark = has_spark && pointer.is_some_and(|p| spark_rect.contains(p));
                    let over_name = !is_dragging_any && !main_popup_open && pointer.is_some_and(|p| name_hit.contains(p));
                    if !is_dragging_any && !main_popup_open && (resp.hovered() || resp.clicked()) {
                        if in_spark || over_logo {
                            over_spark = true;
                        } else if over_name {
                            row_hit = Some((g.key.clone(), rect));
                        } else if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                        }
                    }
                    if !main_popup_open && resp.drag_started() {
                        let grab_pt = ui
                            .input(|i| i.pointer.press_origin().or_else(|| i.pointer.interact_pos()))
                            .unwrap_or_else(|| rect.center());
                        let in_excluded = logo_hit.contains(grab_pt)
                            || (has_spark && spark_rect.contains(grab_pt))
                            || name_hit.contains(grab_pt);
                        if !in_excluded {
                            let raw_offset = grab_pt - rect.min;
                            let offset = egui::vec2(
                                raw_offset.x.clamp(0.0, rect.width()),
                                raw_offset.y.clamp(0.0, rect.height()),
                            );
                            started_drag = Some((g.key.clone(), offset, rect.size()));
                            self.hover = None;
                            ui.memory_mut(|m| m.close_popup());
                        }
                    }
                    if resp.drag_stopped() {
                        stopped_drag = true;
                    }
                    if over_logo {
                        resp.on_hover_text(format!("Open the {label} console"));
                    } else if !is_dragging_any && !main_popup_open && !titles.is_empty() && resp.hovered() && !in_spark && pointer.is_some_and(|p| p.x >= values_left) {
                        titles.reverse();
                        resp.on_hover_text(titles.join("\n"));
                    }
                }
            });
        let _ = frame_resp;

        self.card_rects = row_rects.iter().cloned().collect();
        if self.drag_key.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.drag_key = None;
        }
        let mut pending_reorder: Option<Vec<String>> = None;
        let pointer_released = ui.input(|i| i.pointer.any_released() || !i.pointer.primary_down());
        if let Some((src, offset, size)) = started_drag {
            self.drag_key = Some(src);
            self.drag_offset = offset;
            self.drag_size = size;
            self.hover = None;
            ui.ctx().request_repaint();
        } else if self.drag_key.is_some() && (stopped_drag || pointer_released) {
            if let Some(src) = self.drag_key.take() {
                if let Some(pos) = pointer {
                    let target = row_rects
                        .iter()
                        .find(|(k, r)| k.as_str() != src.as_str() && r.contains(pos))
                        .map(|(k, _)| k.clone())
                        .or_else(|| {
                            if let Some((fk, fr)) = row_rects.first() {
                                if pos.y < fr.top() && fk.as_str() != src.as_str() {
                                    return Some(fk.clone());
                                }
                            }
                            if let Some((lk, lr)) = row_rects.last() {
                                if pos.y > lr.bottom() && lk.as_str() != src.as_str() {
                                    return Some(lk.clone());
                                }
                            }
                            None
                        });
                    if let Some(target_key) = target {
                        let current_keys: Vec<String> = self.groups.iter().map(|g| g.key.clone()).collect();
                        pending_reorder = move_key(&current_keys, &src, &target_key);
                    }
                }
            }
        }

        // Floating ghosted row preview while dragging in compact list mode.
        if let (Some(drag_key), Some(pos)) = (self.drag_key.as_deref(), pointer) {
            self.hover = None;
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if let Some((gi, g)) = self.groups.iter().enumerate().find(|(_, g)| g.key == drag_key) {
                let spec = spec_by_id.get(g.provider.as_str()).copied();
                let summary = compact::row_summary(spec, g, now);
                let label = spec.map(|s| s.label.as_str()).filter(|l| !l.is_empty()).unwrap_or(g.sort_label.as_str());
                let ghost_size = egui::vec2(content_w, ROW_H);
                let ghost_pos = egui::pos2(list_x, pos.y - self.drag_offset.y);
                egui::Area::new(egui::Id::new("compact_drag_ghost"))
                    .order(egui::Order::Tooltip)
                    .interactable(false)
                    .fixed_pos(ghost_pos)
                    .show(ui.ctx(), |ui| {
                        let ghost_rect = egui::Rect::from_min_size(ghost_pos, ghost_size);
                        let shadow = egui::Shadow {
                            offset: [0, 4],
                            blur: 14,
                            spread: 0,
                            color: egui::Color32::from_black_alpha(95),
                        };
                        ui.painter().add(shadow.as_shape(ghost_rect, egui::CornerRadius::same(6)));
                        ui.multiply_opacity(0.82);
                        let painter = ui.painter();
                        painter.rect_filled(ghost_rect, egui::CornerRadius::same(6), theme::SURFACE_850());
                        painter.rect_stroke(
                            ghost_rect,
                            egui::CornerRadius::same(6),
                            egui::Stroke::new(1.0_f32, theme::SURFACE_600()),
                            egui::StrokeKind::Inside,
                        );
                        let cy = ghost_rect.center().y;
                        let logo_rect = egui::Rect::from_center_size(
                            egui::pos2(ghost_rect.left() + 18.0, cy),
                            egui::vec2(16.0, 16.0),
                        );
                        match &logos[gi] {
                            Some(tex) => {
                                painter.image(
                                    tex.id(),
                                    logo_rect,
                                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                    egui::Color32::WHITE,
                                );
                            }
                            None => {
                                painter.rect_filled(logo_rect, egui::CornerRadius::same(4), theme::SURFACE_600());
                                painter.text(
                                    logo_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    label.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
                                    theme::semibold_font(9.0),
                                    theme::ZINC_200(),
                                );
                            }
                        }
                        let mut x = ghost_rect.right() - 10.0;
                        if summary.values.is_empty() {
                            let text = if summary.unavailable { "unavailable" } else { "—" };
                            let r = painter.text(egui::pos2(x, cy), egui::Align2::RIGHT_CENTER, text, egui::FontId::proportional(11.0), theme::ZINC_500());
                            x = r.left();
                        }
                        for v in summary.values.iter().rev() {
                            let col = match v.tone {
                                compact::RowTone::Normal => theme::ZINC_100(),
                                compact::RowTone::Warn => theme::AMBER_300(),
                                compact::RowTone::Danger => palette::rgb(0xF8, 0x71, 0x71),
                                compact::RowTone::Money => theme::BLUE_300(),
                            };
                            let r = painter.text(egui::pos2(x, cy), egui::Align2::RIGHT_CENTER, &v.text, theme::mono_font(12.0), col);
                            x = r.left() - 2.0;
                            if !v.tag.is_empty() {
                                let r = painter.text(egui::pos2(x, cy + 1.0), egui::Align2::RIGHT_CENTER, &v.tag, theme::mono_font(10.0), theme::ZINC_500());
                                x = r.left();
                            }
                            x -= 8.0;
                        }
                        let name_left = logo_rect.right() + 8.0;
                        let name_clip = egui::Rect::from_min_max(
                            egui::pos2(name_left, ghost_rect.top()),
                            egui::pos2((x - 8.0).max(name_left), ghost_rect.bottom()),
                        );
                        let np = ui.painter_at(name_clip);
                        let r = np.text(egui::pos2(name_left, cy), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.0), theme::ZINC_200());
                        let mut nx = r.right();
                        let alias = pulse_view_settings.settings.alias(&g.provider, g.account.as_deref());
                        if let Some(a) = alias.or(g.account.as_deref().filter(|a| !a.is_empty())) {
                            let col = if alias.is_some() { theme::ZINC_300() } else { theme::ZINC_500() };
                            let r = np.text(egui::pos2(nx, cy), egui::Align2::LEFT_CENTER, format!(" · {a}"), egui::FontId::proportional(12.0), col);
                            nx = r.right();
                        }
                        if g.all_buckets.iter().any(|b| llmquota_egui::model::is_next_pick(b, top)) {
                            np.text(egui::pos2(nx + 4.0, cy), egui::Align2::LEFT_CENTER, "★", egui::FontId::proportional(10.0), theme::AMBER_300());
                        }
                    });
            }
        }

        // Hover card: open on a row, stay while the pointer is on the card (its
        // own window) or a pane it opened; close shortly after leaving both.
        let on_card = self.overlay_hovered
            || self.hover_card_rect.is_some_and(|r| pointer.is_some_and(|p| r.contains(p)));
        let menu_open = self.overlay_menu_open;
        if main_popup_open {
            self.hover = None;
            self.hover_left_at = None;
        } else if let Some(hit) = row_hit {
            self.hover = Some(hit);
            self.hover_left_at = None;
        } else if over_spark || (!on_card && !menu_open) {
            if self.hover.is_some() {
                let left = *self.hover_left_at.get_or_insert_with(Instant::now);
                if over_spark || left.elapsed() > Duration::from_millis(250) {
                    self.hover = None;
                    self.hover_left_at = None;
                }
                ui.ctx().request_repaint_after(Duration::from_millis(50));
            }
        } else {
            self.hover_left_at = None;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.hover = None;
        }

        let read_only = self.read_only();
        let mut pending_cmds: Vec<Command> = Vec::new();
        let mut view_picks: Vec<(String, Option<i64>)> = Vec::new();
        self.hover_card_rect = None;
        let mut overlay_seen = (false, false);
        if let Some((hkey, anchor)) = self.hover.clone() {
            if let Some(g) = self.groups.iter().find(|g| g.key == hkey) {
                let spec = spec_by_id.get(g.provider.as_str()).copied();
                let key = pulse_key(&g.provider, g.account.as_deref());
                let models = models_by_key.get(&key).copied();
                let card_w = 264.0_f32;
                let alias = pulse_view_settings.settings.alias(&g.provider, g.account.as_deref());
                let card_h = estimate_card_height(g, spec, models, true, card_w, alias.is_some(), false) - 26.0;
                let mut cat_open = self.catalog_open.contains(&g.key);
                let busy = self.inflight.contains(&g.provider) || self.settings_pending;
                let pulse_view = pulse_by_key.get(&key).map(|p| {
                    let (view_seconds, _) = pulse_view_and_note(&g.provider, d.pulse_settings.as_ref());
                    select_pulse_view(p, view_seconds)
                });
                let (_, refresh_note) = pulse_view_and_note(&g.provider, d.pulse_settings.as_ref());
                let labels = models.map(|m| &m.catalog_labels);
                let mut draw = |ui: &mut egui::Ui| {
                    provider_card::draw_card(
                        ui,
                        CardView {
                            group: g,
                            spec,
                            top,
                            models,
                            compact: true,
                            width: card_w,
                            height: card_h,
                            dragging: false,
                            drop_target: false,
                            alias,
                            footer: false,
                            ghost: false,
                            dials: false,
                            alert_used_pct: None,
                        },
                        &mut cat_open,
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if let Some(pv) = &pulse_view {
                                ui.push_id("pulse", |ui| {
                                    pulse_widget::draw_sparkline(ui, pv, &refresh_note, labels.unwrap_or(&empty_labels));
                                });
                            }
                            match settings_menu::card_menu(ui, &g.provider, g.account.as_deref(), spec, pulse_view_settings, busy, read_only) {
                                Some(settings_menu::CardMenuAction::Server(cmd)) => pending_cmds.push(cmd),
                                Some(settings_menu::CardMenuAction::View(v)) => view_picks.push((g.provider.clone(), v)),
                                None => {}
                            }
                        },
                    );
                };
                // Its own window beside the main one, so it can spill past the
                // small list; inside the window where the OS gives no position.
                let (inner, outer, monitor) = ui.ctx().input(|i| (i.viewport().inner_rect, i.viewport().outer_rect, i.viewport().monitor_size));
                if let (Some(inner), Some(outer)) = (inner, outer) {
                    let vp_id = egui::ViewportId::from_hash_of("llmquota_hover_card");
                    let pane_bottom = settings_menu::pane_bottom(ui.ctx(), vp_id);
                    let size = egui::vec2(card_w, card_h.max(pane_bottom + 4.0));
                    let mon = monitor.unwrap_or(egui::vec2(1920.0, 1080.0));
                    let mut x = outer.right() + 4.0;
                    if x + size.x > mon.x {
                        x = outer.left() - 4.0 - size.x;
                    }
                    let x = x.clamp(0.0, (mon.x - size.x).max(0.0));
                    let y = (inner.top() + anchor.top() - 8.0).clamp(0.0, (mon.y - size.y).max(0.0));
                    let builder = egui::ViewportBuilder::default()
                        .with_title("LLMQuota card")
                        .with_decorations(false)
                        .with_resizable(false)
                        .with_always_on_top()
                        .with_taskbar(false)
                        .with_active(false)
                        .with_position(egui::pos2(x, y))
                        .with_inner_size(size);
                    ui.ctx().show_viewport_immediate(vp_id, builder, |ctx, _class| {
                        settings_menu::begin_viewport_frame(ctx, true);
                        egui::CentralPanel::default()
                            .frame(egui::Frame::default().fill(theme::SURFACE_950()))
                            .show(ctx, |ui| draw(ui));
                        overlay_seen = (
                            ctx.input(|i| i.pointer.has_pointer()),
                            ctx.memory(|m| m.any_popup_open()),
                        );
                    });
                } else {
                    let screen = ui.ctx().screen_rect();
                    let pos = hover_card_pos(anchor, egui::vec2(card_w, card_h), screen);
                    let area = egui::Area::new(egui::Id::new("compact_hover_card"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(pos)
                        .show(ui.ctx(), |ui| draw(ui));
                    self.hover_card_rect = Some(area.response.rect);
                }
                if cat_open {
                    self.catalog_open.insert(g.key.clone());
                } else {
                    self.catalog_open.remove(&g.key);
                }
            }
        }
        (self.overlay_hovered, self.overlay_menu_open) = overlay_seen;
        if let Some(next_order) = pending_reorder {
            self.prefs.set_order(next_order);
            self.prefs.sort_mode = SortMode::Custom.as_str().to_string();
            self.prefs.sort_reversed = false;
            self.save_prefs();
            self.rebuild_groups();
        }
        for cmd in pending_cmds {
            self.send_command(cmd);
        }
        for (provider, seconds) in view_picks {
            self.set_graph_view(Some(&provider), seconds);
        }
    }

    /// A remote server that refuses this computer: what happened and the fix.
    fn draw_server_banner(&mut self, ui: &mut egui::Ui) {
        let Some(code) = self.remote_problem.clone() else { return };
        let alias = self.prefs.active_alias().to_string();
        let mut paste = false;
        let mut retry = false;
        ui.add_space(8.0);
        egui::Frame::default()
            .fill(palette::rgba(0xEF, 0x44, 0x44, 26))
            .stroke(egui::Stroke::new(1.0_f32, palette::rgba(0xEF, 0x44, 0x44, 102)))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(llmquota_egui::client::key_problem_message(&code, &alias)).color(theme::RED_300())).wrap());
                ui.horizontal(|ui| {
                    if code != "lan_off" && ui.button("Paste new link").clicked() {
                        paste = true;
                    }
                    if ui.button("Retry").clicked() {
                        retry = true;
                    }
                });
            });
        if paste {
            if let Some(s) = self.prefs.active() {
                self.dialog = Some(servers_ui::ServerDialog::edit(s, true));
            }
        }
        if retry {
            let _ = self.handle.tx.send(Command::RetryService);
        }
    }

    /// The server switcher beside the title, with two or more servers.
    fn draw_switcher(&mut self, ui: &mut egui::Ui) {
        let rows = self.server_rows();
        if rows.len() < 2 {
            return;
        }
        let current = self.prefs.active_alias().to_string();
        let admin = self.role.as_deref() == Some("admin");
        let mut pick: Option<SettingsAction> = None;
        let badge = if admin { " \u{00b7} Admin" } else if self.read_only() { " \u{00b7} Read-only" } else { "" };
        let label = format!("{current}{badge} \u{25be}");
        ui.menu_button(egui::RichText::new(label).size(11.5).color(theme::ZINC_300()), |ui| {
            for row in &rows {
                let text = format!("{} {}", if row.active { "\u{2713}" } else { "  " }, row.alias);
                if ui.add(egui::Button::new(egui::RichText::new(text).color(row.dot))).clicked() {
                    if !row.active {
                        pick = Some(SettingsAction::SwitchServer(row.id.clone()));
                    }
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button("Add server\u{2026}").clicked() {
                pick = Some(SettingsAction::AddServer);
                ui.close_menu();
            }
        });
        if let Some(a) = pick {
            let ctx = ui.ctx().clone();
            self.handle_server_action(&ctx, a);
        }
    }

    fn draw_feedback(&mut self, ui: &mut egui::Ui, content_w: f32) {
        let mut do_retry = false;

        if !self.ready {
            ui.add_space(12.0);
            egui::Frame::default()
                .fill(palette::rgba(0xEF, 0x44, 0x44, 26))
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    palette::rgba(0xEF, 0x44, 0x44, 102),
                ))
                .corner_radius(egui::CornerRadius::same(12))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width((content_w - 24.0).max(200.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(self.status_text.as_str())
                                .font(theme::semibold_font(13.0))
                                .color(theme::RED_300()),
                        );
                        if theme::web_text_button(
                            ui,
                            "Retry service",
                            false,
                            true,
                            6,
                            egui::vec2(10.0, 4.0),
                            "Re-check API and start llmquotad immediately if offline",
                        )
                        .clicked()
                        {
                            do_retry = true;
                        }
                    });
                    if self.snapshot.is_none() {
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "Waiting for LLMQuota data. If the service is not running, it is being started automatically (first scrape can take 30-60s).",
                            )
                            .size(12.0)
                            .color(theme::ZINC_400()),
                        );
                    }
                });
        }

        if do_retry {
            self.send_command(Command::RetryService);
        }
    }

    /// The status bar at the bottom of the window: a note fades after 5 s,
    /// an error stays until dismissed. Returns its height.
    fn draw_notice_bar(&mut self, ctx: &egui::Context) -> f32 {
        if self.notice != self.notice_seen.0 {
            self.notice_seen = (self.notice.clone(), Instant::now());
        }
        if self.notice.is_empty() {
            return 0.0;
        }
        let error = notice_is_error(&self.notice);
        let age = self.notice_seen.1.elapsed();
        if !error && age >= Duration::from_secs(5) {
            self.notice.clear();
            return 0.0;
        }
        if !error {
            ctx.request_repaint_after(Duration::from_secs(5).saturating_sub(age));
        }
        let mut dismiss = false;
        let resp = egui::TopBottomPanel::bottom("notice_bar")
            .frame(egui::Frame::default().fill(theme::SURFACE_950()).inner_margin(egui::Margin::symmetric(8, 6)))
            .show_separator_line(false)
            .show(ctx, |ui| {
                let (fill, stroke, text) = if error {
                    (palette::rgba(0xEF, 0x44, 0x44, 26), palette::rgba(0xEF, 0x44, 0x44, 102), palette::rgb(0xFC, 0xA5, 0xA5))
                } else {
                    (palette::rgba(0xF5, 0x9E, 0x0B, 26), palette::rgba(0xF5, 0x9E, 0x0B, 102), palette::rgb(0xFD, 0xE6, 0x8A))
                };
                egui::Frame::default()
                    .fill(fill)
                    .stroke(egui::Stroke::new(1.0_f32, stroke))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.add(egui::Label::new(egui::RichText::new(self.notice.as_str()).size(11.5).color(text)).wrap());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if theme::web_text_button(ui, "Dismiss", false, true, 6, egui::vec2(8.0, 2.0), "Dismiss message").clicked() {
                                    dismiss = true;
                                }
                            });
                        });
                    });
            });
        if dismiss {
            self.notice.clear();
        }
        resp.response.rect.height()
    }

    fn draw_dashboard_cards(&mut self, ui: &mut egui::Ui, content_w: f32) {
        ui.add_space(24.0);
        if self.groups.is_empty() {
            self.drag_key = None;
            self.card_rects.clear();
            if self.ready && self.snapshot.is_some() {
                theme::card_frame(false).show(ui, |ui| {
                    ui.set_width((content_w - 32.0).max(200.0));
                    ui.vertical_centered(|ui| {
                        ui.add_space(24.0);
                        ui.label(
                            egui::RichText::new("No buckets in state.")
                                .font(theme::semibold_font(14.0))
                                .color(theme::ZINC_300()),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "Wait for the next scraper tick, run npm run reset-state, or switch to Cards to show hidden cards.",
                            )
                            .size(12.0)
                            .color(theme::ZINC_500()),
                        );
                        ui.add_space(24.0);
                    });
                });
            }
            return;
        }

        let pointer_pos = ui.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.latest_pos()));
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.drag_key = None;
        }
        if self.drag_key.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        let hover_target = self.drag_key.as_ref().and_then(|src| {
            let pos = pointer_pos?;
            self.card_rects
                .iter()
                .find(|(k, r)| k.as_str() != src.as_str() && r.contains(pos))
                .map(|(k, _)| k.clone())
        });

        let read_only = self.read_only();
        let mut pending_cmds: Vec<Command> = Vec::new();
        let mut view_picks: Vec<(String, Option<i64>)> = Vec::new();
        let mut started_drag: Option<(String, egui::Vec2, egui::Vec2)> = None;
        let mut stopped_drag = false;
        let mut new_rects: HashMap<String, egui::Rect> = HashMap::with_capacity(self.groups.len());

        let dials = self.prefs.dials();
        let cols = if dials { llmquota_egui::model::dial::card_columns(content_w) } else { grid_column_count(content_w, true) };
        let gap = 12.0;
        let min_card_w = if dials { llmquota_egui::model::dial::CARD_MIN_W } else { 210.0 };
        let card_w = ((content_w - gap * (cols as f32 - 1.0)) / cols as f32).max(min_card_w);

        if let Some(d) = self.snapshot.as_ref() {
            let spec_by_id: HashMap<&str, &CardSpec> =
                d.cards.iter().map(|c| (c.id.as_str(), c)).collect();
            let models_by_key: HashMap<String, &ProviderModels> = d
                .state
                .provider_models
                .iter()
                .map(|pm| (pulse_key(&pm.provider, pm.account.as_deref()), pm))
                .collect();
            let pulse_by_key: HashMap<String, &UsagePulseProvider> = d
                .state
                .usage_pulse
                .as_ref()
                .map(|up| {
                    up.providers
                        .iter()
                        .map(|p| (pulse_key(&p.provider, p.account.as_deref()), p))
                        .collect()
                })
                .unwrap_or_default();
            let top = d.summary.top_recommendation.as_ref();
            let default_pulse = PulseSettingsView::default();
            let pulse_view_settings = d.pulse_settings.as_ref().unwrap_or(&default_pulse);
            let empty_labels: HashMap<String, String> = HashMap::new();

            let row_heights: Vec<f32> = self
                .groups
                .chunks(cols)
                .map(|row| {
                    row.iter()
                        .map(|g| {
                            let key = pulse_key(&g.provider, g.account.as_deref());
                            let spec = spec_by_id.get(g.provider.as_str()).copied();
                            let models = models_by_key.get(&key).copied();
                            estimate_card_height(
                                g,
                                spec,
                                models,
                                true,
                                card_w,
                                pulse_view_settings.settings.alias(&g.provider, g.account.as_deref()).is_some(),
                                self.prefs.dials(),
                            )
                        })
                        .fold(0.0_f32, f32::max)
                })
                .collect();

            egui::Grid::new("cards_grid")
                .num_columns(cols)
                .min_col_width(card_w)
                .max_col_width(card_w)
                .spacing([gap, gap])
                .show(ui, |ui| {
                    for (i, g) in self.groups.iter().enumerate() {
                        let row_h = row_heights[i / cols];
                        let key = pulse_key(&g.provider, g.account.as_deref());
                        let spec = spec_by_id.get(g.provider.as_str()).copied();
                        let models = models_by_key.get(&key).copied();
                        let pulse_provider = pulse_by_key.get(&key).copied();
                        let (view_seconds, refresh_note) =
                            pulse_view_and_note(&g.provider, d.pulse_settings.as_ref());
                        let pulse_view = pulse_provider.map(|p| select_pulse_view(p, view_seconds));
                        let labels = models.map(|m| &m.catalog_labels);
                        let mut cat_open = self.catalog_open.contains(&g.key);
                        let busy = self.inflight.contains(&g.provider) || self.settings_pending;
                        let is_dragging = self.drag_key.as_deref() == Some(g.key.as_str());
                        let is_drop_target = hover_target.as_deref() == Some(g.key.as_str());

                        let resp = provider_card::draw_card(
                            ui,
                            CardView {
                                group: g,
                                spec,
                                top,
                                models,
                                compact: true,
                                width: card_w,
                                height: row_h,
                                dragging: is_dragging,
                                drop_target: is_drop_target,
                                alias: pulse_view_settings.settings.alias(&g.provider, g.account.as_deref()),
                                footer: true,
                                ghost: false,
                                dials: self.prefs.dials(),
                                alert_used_pct: alert_mark(pulse_view_settings, &g.provider),
                            },
                            &mut cat_open,
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if let Some(pv) = &pulse_view {
                                    ui.push_id("pulse", |ui| {
                                        pulse_widget::draw_sparkline(
                                            ui,
                                            pv,
                                            &refresh_note,
                                            labels.unwrap_or(&empty_labels),
                                        );
                                    });
                                }
                                match settings_menu::card_menu(
                                    ui,
                                    &g.provider,
                                    g.account.as_deref(),
                                    spec,
                                    pulse_view_settings,
                                    busy,
                                    read_only,
                                ) {
                                    Some(settings_menu::CardMenuAction::Server(cmd)) => pending_cmds.push(cmd),
                                    Some(settings_menu::CardMenuAction::View(v)) => view_picks.push((g.provider.clone(), v)),
                                    None => {}
                                }
                            },
                        );

                        if cat_open {
                            self.catalog_open.insert(g.key.clone());
                        } else {
                            self.catalog_open.remove(&g.key);
                        }
                        new_rects.insert(g.key.clone(), resp.rect);
                        if resp.drag_started() {
                            let grab_pt = ui
                                .input(|i| i.pointer.press_origin().or_else(|| i.pointer.interact_pos()))
                                .unwrap_or_else(|| resp.rect.center());
                            let raw_offset = grab_pt - resp.rect.min;
                            let offset = egui::vec2(
                                raw_offset.x.clamp(0.0, resp.rect.width()),
                                raw_offset.y.clamp(0.0, resp.rect.height()),
                            );
                            started_drag = Some((g.key.clone(), offset, resp.rect.size()));
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if resp.drag_stopped() {
                            stopped_drag = true;
                        }
                        if (i + 1) % cols == 0 {
                            ui.end_row();
                        }
                    }
                });
        }

        self.card_rects = new_rects;
        let pointer_released = ui.input(|i| i.pointer.any_released() || !i.pointer.primary_down());
        if let Some((src, offset, size)) = started_drag {
            self.drag_key = Some(src);
            self.drag_offset = offset;
            self.drag_size = size;
            ui.ctx().request_repaint();
        } else if self.drag_key.is_some() && (stopped_drag || pointer_released) {
            if let Some(src) = self.drag_key.take() {
                if let Some(pos) = pointer_pos {
                    let target = self
                        .card_rects
                        .iter()
                        .find(|(k, r)| k.as_str() != src.as_str() && r.contains(pos))
                        .map(|(k, _)| k.clone());
                    if let Some(target_key) = target {
                        let current_keys: Vec<String> =
                            self.groups.iter().map(|g| g.key.clone()).collect();
                        if let Some(next_order) = move_key(&current_keys, &src, &target_key) {
                            self.prefs.set_order(next_order);
                            self.prefs.sort_mode = SortMode::Custom.as_str().to_string();
                            self.prefs.sort_reversed = false;
                            self.save_prefs();
                            self.rebuild_groups();
                        }
                    }
                }
            }
        }

        if let (Some(drag_key), Some(pos), Some(d)) =
            (self.drag_key.as_deref(), pointer_pos, self.snapshot.as_ref())
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if let Some(g) = self.groups.iter().find(|g| g.key == drag_key) {
                let pkey = pulse_key(&g.provider, g.account.as_deref());
                let spec = d.cards.iter().find(|c| c.id == g.provider);
                let models = d
                    .state
                    .provider_models
                    .iter()
                    .find(|pm| pulse_key(&pm.provider, pm.account.as_deref()) == pkey);
                let pulse_provider = d.state.usage_pulse.as_ref().and_then(|up| {
                    up.providers
                        .iter()
                        .find(|p| pulse_key(&p.provider, p.account.as_deref()) == pkey)
                });
                let (view_seconds, refresh_note) =
                    pulse_view_and_note(&g.provider, d.pulse_settings.as_ref());
                let pulse_view = pulse_provider.map(|p| select_pulse_view(p, view_seconds));
                let empty_labels: HashMap<String, String> = HashMap::new();
                let labels = models.map(|m| &m.catalog_labels);
                let top = d.summary.top_recommendation.as_ref();
                let default_pulse = PulseSettingsView::default();
                let pulse_view_settings = d.pulse_settings.as_ref().unwrap_or(&default_pulse);
                let ghost_size = if self.drag_size.x > 0.0 && self.drag_size.y > 0.0 {
                    self.drag_size
                } else {
                    egui::vec2(card_w, 300.0)
                };
                let ghost_pos = pos - self.drag_offset;
                egui::Area::new(egui::Id::new("card_drag_ghost"))
                    .order(egui::Order::Tooltip)
                    .interactable(false)
                    .fixed_pos(ghost_pos)
                    .show(ui.ctx(), |ui| {
                        let ghost_rect = egui::Rect::from_min_size(ghost_pos, ghost_size);
                        let shadow = egui::Shadow {
                            offset: [0, 6],
                            blur: 18,
                            spread: 0,
                            color: egui::Color32::from_black_alpha(90),
                        };
                        ui.painter()
                            .add(shadow.as_shape(ghost_rect, egui::CornerRadius::same(12)));
                        ui.multiply_opacity(0.78);
                        ui.push_id("drag_ghost", |ui| {
                            let mut ghost_cat_open = self.catalog_open.contains(&g.key);
                            provider_card::draw_card(
                                ui,
                                CardView {
                                    group: g,
                                    spec,
                                    top,
                                    models,
                                    compact: true,
                                    width: ghost_size.x,
                                    height: ghost_size.y,
                                    dragging: false,
                                    drop_target: false,
                                    alias: pulse_view_settings
                                        .settings
                                        .alias(&g.provider, g.account.as_deref()),
                                    footer: true,
                                    ghost: true,
                                    dials: self.prefs.dials(),
                                    alert_used_pct: alert_mark(pulse_view_settings, &g.provider),
                                },
                                &mut ghost_cat_open,
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if let Some(pv) = &pulse_view {
                                        ui.push_id("pulse", |ui| {
                                            pulse_widget::draw_sparkline(
                                                ui,
                                                pv,
                                                &refresh_note,
                                                labels.unwrap_or(&empty_labels),
                                            );
                                        });
                                    }
                                    let _ = settings_menu::card_menu(
                                        ui,
                                        &g.provider,
                                        g.account.as_deref(),
                                        spec,
                                        pulse_view_settings,
                                        false,
                                        false,
                                    );
                                },
                            );
                        });
                    });
            }
        }

        for cmd in pending_cmds {
            self.send_command(cmd);
        }
        for (provider, seconds) in view_picks {
            self.set_graph_view(Some(&provider), seconds);
        }
    }

    fn draw_provider_picker(&mut self, ctx: &egui::Context) {
        if !self.picker_open {
            return;
        }
        let Some(d) = self.snapshot.as_ref() else {
            return;
        };
        let detected_map: HashMap<&str, &DetectedProvider> = self
            .discover
            .as_ref()
            .map(|r| r.detected.iter().map(|p| (p.id.as_str(), p)).collect())
            .unwrap_or_default();
        let q = self.picker_filter.trim().to_ascii_lowercase();
        let matches = |c: &CardSpec| -> bool {
            if q.is_empty() {
                return true;
            }
            let reason = detected_map.get(c.id.as_str()).map(|x| x.reason.as_str()).unwrap_or("");
            c.id.to_ascii_lowercase().contains(&q)
                || c.label.to_ascii_lowercase().contains(&q)
                || c.company.as_deref().unwrap_or("").to_ascii_lowercase().contains(&q)
                || reason.to_ascii_lowercase().contains(&q)
        };
        let mut detected_cards: Vec<&CardSpec> = d
            .cards
            .iter()
            .filter(|c| detected_map.contains_key(c.id.as_str()) && matches(c))
            .collect();
        detected_cards.sort_by(|a, b| {
            let ca = detected_map.get(a.id.as_str()).map(|x| x.confidence.as_str()).unwrap_or("medium");
            let cb = detected_map.get(b.id.as_str()).map(|x| x.confidence.as_str()).unwrap_or("medium");
            (cb == "high").cmp(&(ca == "high")).then_with(|| a.label.cmp(&b.label))
        });
        let has_scraper = |c: &CardSpec| c.extra.get("data_method").is_some_and(|v| v.is_string());
        let mut supported_cards: Vec<&CardSpec> = d
            .cards
            .iter()
            .filter(|c| !detected_map.contains_key(c.id.as_str()) && has_scraper(c) && matches(c))
            .collect();
        supported_cards.sort_by(|a, b| a.label.cmp(&b.label));
        let mut template_cards: Vec<&CardSpec> = d
            .cards
            .iter()
            .filter(|c| !detected_map.contains_key(c.id.as_str()) && !has_scraper(c) && matches(c))
            .collect();
        template_cards.sort_by(|a, b| a.label.cmp(&b.label));

        let mut close_now = false;
        let mut do_rescan = false;
        let mut do_apply = false;
        let mut do_skip = false;
        let mut do_select_detected = false;
        let mut do_clear = false;
        let mut selected = self.picker_selected.clone();

        let row_ui = |ui: &mut egui::Ui, c: &CardSpec, det: Option<&&DetectedProvider>, sel: &mut BTreeSet<String>| {
            let mut checked = sel.contains(&c.id);
            let method = c.extra.get("data_method").and_then(|v| v.as_str()).unwrap_or("No quota API yet");
            let label = if c.label.is_empty() { c.id.as_str() } else { c.label.as_str() };
            ui.horizontal(|ui| {
                if ui.checkbox(&mut checked, "").changed() {
                    if checked {
                        sel.insert(c.id.clone());
                    } else {
                        sel.remove(&c.id);
                    }
                }
                theme::draw_provider_chip(ui, label, if c.palette.is_empty() { "zinc" } else { c.palette.as_str() }, None, None, true);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if let Some(dp) = det {
                        ui.label(egui::RichText::new(format!("detected · {}", dp.reason)).size(10.5).color(theme::EMERALD_300()));
                    } else {
                        ui.label(egui::RichText::new(method).size(10.5).color(theme::ZINC_500()));
                    }
                });
            });
        };

        egui::Window::new("Pick your providers")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(egui::vec2(520.0, 480.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Checked locally for sign-ins, keys, logs, and local servers. No secret values leave this machine.")
                            .size(11.0)
                            .color(theme::ZINC_400()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let scan_label = if self.discovering { "Scanning…" } else { "Re-scan" };
                        if ui.add_enabled(!self.discovering && !self.picker_busy, egui::Button::new(scan_label)).clicked() {
                            do_rescan = true;
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.picker_filter)
                            .hint_text("Filter providers…")
                            .desired_width(220.0),
                    );
                    if ui.add_enabled(!self.picker_busy && self.discover.as_ref().is_some_and(|r| !r.detected.is_empty()), egui::Button::new("Select detected")).clicked() {
                        do_select_detected = true;
                    }
                    if ui.add_enabled(!self.picker_busy && !selected.is_empty(), egui::Button::new("Clear all")).clicked() {
                        do_clear = true;
                    }
                });
                if let Some(err) = &self.picker_error {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(err.as_str()).size(11.0).color(palette::rgb(0xFC, 0xA5, 0xA5)));
                }
                ui.separator();

                egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("DETECTED ON THIS MACHINE ({})", detected_cards.len()))
                            .size(10.0)
                            .color(theme::EMERALD_300()),
                    );
                    if detected_cards.is_empty() {
                        ui.label(egui::RichText::new("No matching providers detected locally.").italics().size(11.0).color(theme::ZINC_500()));
                    } else {
                        for c in &detected_cards {
                            row_ui(ui, c, detected_map.get(c.id.as_str()), &mut selected);
                        }
                    }

                    if !supported_cards.is_empty() {
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new(format!("SUPPORTED — READY TO CONNECT ({})", supported_cards.len()))
                                .size(10.0)
                                .color(theme::ZINC_400()),
                        );
                        for c in &supported_cards {
                            row_ui(ui, c, None, &mut selected);
                        }
                    }

                    if !template_cards.is_empty() {
                        ui.add_space(10.0);
                        let toggle_label = if self.picker_show_templates {
                            format!("Hide {} template cards (no quota API yet)", template_cards.len())
                        } else {
                            format!("Show {} template cards (no quota API yet)", template_cards.len())
                        };
                        if ui.link(toggle_label).clicked() {
                            self.picker_show_templates = !self.picker_show_templates;
                        }
                        if self.picker_show_templates {
                            for c in &template_cards {
                                row_ui(ui, c, None, &mut selected);
                            }
                        }
                    }
                });

                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("{} selected", selected.len())).size(11.0).color(theme::ZINC_400()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let apply_lbl = if self.picker_busy { "Applying…" } else { "Apply selection" };
                        if ui.add_enabled(!self.picker_busy, egui::Button::new(apply_lbl)).clicked() {
                            do_apply = true;
                        }
                        let cancel_lbl = if self.picker_onboarding { "Skip" } else { "Cancel" };
                        if ui.add_enabled(!self.picker_busy, egui::Button::new(cancel_lbl)).clicked() {
                            if self.picker_onboarding {
                                do_skip = true;
                            } else {
                                close_now = true;
                            }
                        }
                    });
                });
            });

        self.picker_selected = selected;
        if do_select_detected {
            if let Some(disc) = &self.discover {
                for dp in &disc.detected {
                    if dp.confidence == "high" && dp.has_scraper {
                        self.picker_selected.insert(dp.id.clone());
                    }
                }
            }
        }
        if do_clear {
            self.picker_selected.clear();
        }
        if do_rescan {
            self.discovering = true;
            let _ = self.handle.tx.send(Command::Discover);
        }
        if do_apply {
            self.picker_busy = true;
            self.picker_error = None;
            let shown: Vec<String> = self.picker_selected.iter().cloned().collect();
            let _ = self.handle.tx.send(Command::SelectCards { shown, dismiss_only: false });
        }
        if do_skip {
            self.picker_busy = true;
            self.picker_error = None;
            let _ = self.handle.tx.send(Command::SelectCards { shown: Vec::new(), dismiss_only: true });
        }
        if close_now {
            self.picker_open = false;
            self.picker_error = None;
        }
    }

    fn draw_cards_view(&mut self, ui: &mut egui::Ui, content_w: f32) {
        let mut toggle_req: Option<(String, serde_json::Value)> = None;
        let on_this_computer = self.prefs.active().is_none() && self.has_local;
        let mut open_picker = false;

        ui.add_space(20.0);
        if let Some(d) = &self.snapshot {
            let detected_map: HashMap<&str, &DetectedProvider> = self
                .discover
                .as_ref()
                .map(|r| r.detected.iter().map(|p| (p.id.as_str(), p)).collect())
                .unwrap_or_default();
            let mut buckets_by_provider: HashMap<&str, Vec<&Bucket>> = HashMap::new();
            for b in &d.state.buckets {
                buckets_by_provider
                    .entry(b.provider.as_str())
                    .or_default()
                    .push(b);
            }
            let with_data = d
                .cards
                .iter()
                .filter(|c| buckets_by_provider.contains_key(c.id.as_str()))
                .count();
            let shown_count = d.cards.iter().filter(|c| c.shown).count();
            let waiting = d.cards.len().saturating_sub(with_data);

            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("Cards")
                            .font(theme::semibold_font(18.0))
                            .color(theme::ZINC_100()),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {shown_count} shown · {with_data} with data · {waiting} waiting",
                            plural_word(d.cards.len(), "card")
                        ))
                        .size(11.0)
                        .color(theme::ZINC_500()),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if on_this_computer
                        && theme::web_text_button(
                            ui,
                            "Detect providers",
                            false,
                            true,
                            6,
                            egui::vec2(10.0, 5.0),
                            "Scan this machine for installed tools, keys, and local servers",
                        )
                        .clicked()
                    {
                        open_picker = true;
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.card_filter)
                            .hint_text("filter by id, label, company or alias…")
                            .desired_width(240.0),
                    );
                });
            });

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let mut pills = vec![
                    (CardsPill::All, "All".to_string()),
                    (CardsPill::Shown, "Shown".to_string()),
                ];
                if !detected_map.is_empty() {
                    pills.push((CardsPill::Detected, format!("Detected ({})", detected_map.len())));
                }
                pills.push((CardsPill::HasScraper, "Has scraper".to_string()));
                pills.push((CardsPill::NoScraper, "No scraper".to_string()));
                for (pill, lbl) in pills {
                    let active = self.card_pill == pill;
                    if theme::web_text_button(ui, &lbl, active, true, 12, egui::vec2(9.0, 3.0), "").clicked() {
                        self.card_pill = pill;
                    }
                }
            });

            ui.add_space(10.0);
            let visible: Vec<&CardSpec> = d
                .cards
                .iter()
                .filter(|c| {
                    let has_sc = c.extra.get("data_method").is_some_and(|v| v.is_string());
                    let ok = match self.card_pill {
                        CardsPill::All => true,
                        CardsPill::Shown => c.shown,
                        CardsPill::Detected => detected_map.contains_key(c.id.as_str()),
                        CardsPill::HasScraper => has_sc,
                        CardsPill::NoScraper => !has_sc,
                    };
                    ok && card_matches_filter(c, &self.card_filter)
                })
                .collect();

            theme::card_frame(true).show(ui, |ui| {
                let table_w = (content_w - 24.0).max(240.0);
                ui.set_width(table_w);
                if d.cards.is_empty() {
                    ui.label(
                        egui::RichText::new(
                            "No cards loaded. Check the card directories, or create one.",
                        )
                        .italics()
                        .size(11.0)
                        .color(theme::ZINC_500()),
                    );
                } else if visible.is_empty() {
                    ui.label(
                        egui::RichText::new(format!(
                            "No card matches \"{}\".",
                            self.card_filter
                        ))
                        .italics()
                        .size(11.0)
                        .color(theme::ZINC_500()),
                    );
                } else {
                    egui::Grid::new("cards_registry_grid")
                        .num_columns(5)
                        .spacing([14.0, 8.0])
                        .show(ui, |ui| {
                            for hdr in ["CARD", "ID", "DATA", "UPDATED", "ACTION"] {
                                ui.label(
                                    egui::RichText::new(hdr)
                                        .size(10.0)
                                        .color(theme::ZINC_500()),
                                );
                            }
                            ui.end_row();

                            for card in &visible {
                                let label = if card.label.is_empty() {
                                    card.id.as_str()
                                } else {
                                    card.label.as_str()
                                };
                                let palette = if card.palette.is_empty() {
                                    "zinc"
                                } else {
                                    card.palette.as_str()
                                };
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    theme::draw_provider_chip(
                                        ui, label, palette, None, None, true,
                                    );
                                    if card.source.as_deref() == Some("user") {
                                        ui.label(egui::RichText::new("EDITED").size(9.0).color(theme::AMBER_300()))
                                            .on_hover_text("Your own copy of this card, in your data folder");
                                    }
                                    if let Some(co) = card
                                        .company
                                        .as_deref()
                                        .filter(|s| !s.is_empty())
                                    {
                                        ui.label(
                                            egui::RichText::new(co)
                                                .size(11.0)
                                                .color(theme::ZINC_500()),
                                        );
                                    }
                                });

                                ui.label(
                                    egui::RichText::new(card.id.as_str())
                                        .font(theme::mono_font(11.0))
                                        .color(theme::ZINC_400()),
                                );

                                let card_buckets = buckets_by_provider
                                    .get(card.id.as_str())
                                    .map(Vec::as_slice)
                                    .unwrap_or(&[]);
                                let (method, problem) = card_data_cell(card, card_buckets);
                                ui.vertical(|ui| {
                                    ui.set_width(220.0);
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    let known = card.extra.get("data_method").is_some_and(|v| v.is_string());
                                    ui.add(egui::Label::new(egui::RichText::new(method.as_str()).size(11.0).color(if known { theme::ZINC_300() } else { theme::ZINC_500() })).truncate());
                                    if let Some(det) = detected_map.get(card.id.as_str()) {
                                        let txt = format!("detected · {}", det.reason);
                                        ui.add(egui::Label::new(egui::RichText::new(txt.as_str()).size(10.5).color(theme::EMERALD_300())).truncate())
                                            .on_hover_text(txt.as_str());
                                    }
                                    if let Some(p) = &problem {
                                        let col = if p == "hidden" { theme::ZINC_500() } else { theme::AMBER_300() };
                                        ui.add(egui::Label::new(egui::RichText::new(p.as_str()).size(10.5).color(col)).truncate())
                                            .on_hover_text(p.as_str());
                                    }
                                });
                                ui.label(
                                    egui::RichText::new(card_updated_cell(card_buckets, chrono::Utc::now().timestamp()))
                                        .size(11.0)
                                        .color(theme::ZINC_400()),
                                );

                                let toggle_body =
                                    build_card_shown_body(&card.id, card, !card.shown);
                                let read_only = self.read_only();
                                let busy =
                                    self.inflight.contains(&card.id) || toggle_body.is_none() || read_only;
                                let (btn_text, bg, border, fg, tip) = if card.shown {
                                    (
                                        "Hide",
                                        theme::SURFACE_800(),
                                        theme::SURFACE_700(),
                                        theme::ZINC_300(),
                                        "Hide this card from the dashboard (stays in this list)",
                                    )
                                } else {
                                    (
                                        "Show",
                                        palette::rgba(
                                            theme::EMERALD_500().r(),
                                            theme::EMERALD_500().g(),
                                            theme::EMERALD_500().b(),
                                            26,
                                        ),
                                        palette::rgba(
                                            theme::EMERALD_500().r(),
                                            theme::EMERALD_500().g(),
                                            theme::EMERALD_500().b(),
                                            102,
                                        ),
                                        theme::EMERALD_300(),
                                        "Show this card on the dashboard",
                                    )
                                };
                                let btn = egui::Button::new(
                                    egui::RichText::new(btn_text).size(11.0).color(fg),
                                )
                                .fill(bg)
                                .stroke(egui::Stroke::new(1.0_f32, border))
                                .corner_radius(egui::CornerRadius::same(6));
                                let resp = ui
                                    .scope(|ui| {
                                        ui.style_mut().spacing.button_padding =
                                            egui::vec2(8.0, 3.0);
                                        ui.add_enabled(!busy, btn)
                                    })
                                    .inner
                                    .on_hover_text(tip)
                                    .on_disabled_hover_text(if read_only { settings_menu::READ_ONLY_NOTE } else { tip });
                                if resp.hovered() && !busy {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    if let Some(body) = toggle_body {
                                        toggle_req = Some((card.id.clone(), body));
                                    }
                                }
                                ui.end_row();
                            }
                        });
                }
            });

            let orphans = orphan_provider_ids(&d.cards, &d.state.buckets);
            if !orphans.is_empty() {
                ui.add_space(12.0);
                theme::card_frame(true).show(ui, |ui| {
                    ui.set_width((content_w - 24.0).max(240.0));
                    ui.label(
                        egui::RichText::new("PROVIDERS WITH DATA BUT NO CARD")
                            .size(10.0)
                            .color(theme::ZINC_500()),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "These buckets still render with a generic card. Create a card to give them a label, palette, console link and declared windows.",
                        )
                        .size(11.0)
                        .color(theme::ZINC_500()),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                        for id in &orphans {
                            theme::draw_provider_chip(ui, id, "zinc", None, None, true);
                        }
                    });
                });
            }

            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(
                    "Cards are read from config/cards/ (shipped) and data/cards/ (yours); later wins. Changes apply without a restart or UI rebuild.",
                )
                .size(10.0)
                .color(theme::ZINC_600()),
            );
        } else {
            theme::panel_card_frame().show(ui, |ui| {
                ui.set_width((content_w - 24.0).max(200.0));
                ui.label(
                    egui::RichText::new("Waiting for quota state before listing cards...")
                        .size(12.0)
                        .color(theme::ZINC_400()),
                );
            });
        }

        if open_picker {
            self.picker_onboarding = false;
            self.picker_open = true;
            self.picker_error = None;
            self.picker_filter.clear();
            self.seed_picker_selection(false);
            self.discovering = true;
            let _ = self.handle.tx.send(Command::Discover);
        }
        if let Some((card_id, body)) = toggle_req {
            self.send_command(Command::SetCardShown { card_id, body });
        }
    }
}

impl eframe::App for LlmQuotaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();
        self.apply_theme(ctx);
        self.apply_on_top(ctx);
        ctx.request_repaint_after(Duration::from_millis(500));
        let small = self.view == View::Dashboard && self.prefs.list_layout();
        settings_menu::begin_viewport_frame(ctx, small);
        let mut content_h = 0.0_f32;
        let bar_h = self.draw_notice_bar(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(theme::SURFACE_950()))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let full_w = ui.available_width();
                        let list = self.view == View::Dashboard && self.prefs.list_layout();
                        let min_pad = if list { 8.0 } else if full_w >= 328.0 { 16.0 } else { 8.0 };
                        let avail_inner = (full_w - min_pad * 2.0).max(160.0);
                        let content_w = match self.view {
                            View::Cards => avail_inner.min(1500.0),
                            View::Dashboard if list => avail_inner.min(440.0),
                            View::Dashboard => avail_inner,
                        };
                        let side_pad = ((full_w - content_w) * 0.5).max(min_pad);

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add_space(side_pad);
                            ui.vertical(|ui| {
                                ui.set_width(content_w);
                                self.draw_header(ui, content_w);
                                self.draw_server_banner(ui);
                                self.draw_feedback(ui, content_w);
                                match self.view {
                                    View::Cards => self.draw_cards_view(ui, content_w),
                                    View::Dashboard if list => self.draw_compact_list(ui, content_w),
                                    View::Dashboard => self.draw_dashboard_cards(ui, content_w),
                                }
                            });
                        });
                        ui.add_space(12.0);
                        content_h = ui.min_rect().bottom() - ui.max_rect().top();
                    });
            });
        self.draw_dialogs(ctx);
        self.size_window(ctx, small, content_h + bar_h);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let (Some(small), Some(size)) = (self.was_small, self.last_inner) {
            self.remember_size(small, size);
        }
        if let Some(p) = self.last_pos {
            let pos = Some([p.x.round() as i32, p.y.round() as i32]);
            if self.prefs.window_pos != pos {
                self.prefs.window_pos = pos;
                self.save_prefs();
            }
        }
    }
}

/// A notice that reports a failure stays until dismissed; others fade.
fn notice_is_error(text: &str) -> bool {
    let t = text.to_lowercase();
    ["fail", "error", "could not", "couldn't", "can't", "cannot", "http ", "denied", "refused", "invalid", "in use", "not found", "not allowed", "too many"]
        .iter()
        .any(|w| t.contains(w))
}

#[cfg(test)]
mod tests {
    #[test]
    fn server_version_shows_only_when_it_differs() {
        assert_eq!(super::server_version_mismatch("v0.14.3", Some("0.14.3")), None);
        assert_eq!(super::server_version_mismatch("v0.14.3", Some("v0.14.3")), None);
        assert_eq!(super::server_version_mismatch("v0.14.3", None), None, "an older server says nothing");
        assert_eq!(super::server_version_mismatch("v0.14.3", Some("0.14.4")).as_deref(), Some("v0.14.4"));
    }

    use super::*;
    use llmquota_egui::model::Capacity;

    fn mk_card(id: &str, shown: bool) -> CardSpec {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "label": id.to_uppercase(),
            "company": "Acme",
            "palette": "orange",
            "shown": shown,
            "aliases": ["sonnet", "opus"],
            "windows": [],
            "usage": { "logs": id }
        }))
        .expect("card parses")
    }

    fn mk_bucket(provider: &str, unavailable: bool) -> Bucket {
        Bucket {
            model_id: format!("{provider}-5h"),
            provider: provider.into(),
            account: None,
            display_name: provider.into(),
            window_label: None,
            tier_type: "periodic_fixed".into(),
            capacity: Capacity::default(),
            waste_risk: "MODERATE".into(),
            waste_score: 0.0,
            routing_priority: 10,
            last_updated: String::new(),
            unavailable,
            unavailable_reason: None,
            info_only: false,
            notes: None,
            renewal: None,
            reset_credits: Vec::new(),
        }
    }

    #[test]
    fn column_count_clamps_between_1_and_4() {
        assert_eq!(column_count(100.0), 1);
        assert_eq!(column_count(720.0), 2);
        assert_eq!(column_count(1080.0), 3);
        assert_eq!(column_count(5000.0), 4);
        assert_eq!(column_count(f32::NAN), 1);
    }

    #[test]
    fn grid_column_counts_and_hover_card_placement() {
        assert_eq!(grid_column_count(1312.0, false), 3);
        assert_eq!(grid_column_count(1312.0, true), 5);
        assert_eq!(grid_column_count(200.0, true), 1);

        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 800.0));
        let row = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(400.0, 32.0));
        let size = egui::vec2(264.0, 300.0);
        assert_eq!(hover_card_pos(row, size, screen), egui::pos2(508.0, 92.0), "beside the row");
        let narrow = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(440.0, 800.0));
        let row = egui::Rect::from_min_size(egui::pos2(8.0, 100.0), egui::vec2(424.0, 32.0));
        assert_eq!(hover_card_pos(row, size, narrow), egui::pos2(168.0, 136.0), "under the row");
    }

    #[test]
    fn time_since_and_version_helpers() {
        assert_eq!(format_time_since_secs(None), "—");
        assert_eq!(format_time_since_secs(Some(-3)), "0s ago");
        assert_eq!(format_time_since_secs(Some(45)), "45s ago");
        assert_eq!(format_time_since_secs(Some(125)), "2m ago");
        assert_eq!(format_time_since_secs(Some(7200)), "2h ago");

        let now = chrono::DateTime::parse_from_rfc3339("2026-01-02T03:05:00Z")
            .unwrap()
            .timestamp();
        assert_eq!(
            time_since_rfc3339("2026-01-02T03:00:00Z", now).as_deref(),
            Some("5m ago")
        );
        assert_eq!(time_since_rfc3339("", now), None);
        assert_eq!(time_since_rfc3339("bad", now), None);

        assert_eq!(
            version_label_from_package_json(r#"{"version":"0.13.0"}"#),
            "v0.13.0"
        );
        assert_eq!(
            version_label_from_package_json(r#"{"version":"v1.2.3"}"#),
            "v1.2.3"
        );
        let fallback = version_label_from_package_json("not json");
        assert_eq!(fallback, format!("v{}", env!("CARGO_PKG_VERSION")));
        assert!(app_version_label().starts_with('v'));
    }

    #[test]
    fn cards_view_helpers_preserve_extra_and_compute_states() {
        let card = mk_card("claude", true);
        let body = build_card_shown_body(&card.id, &card, false).expect("body builds");
        assert_eq!(body["id"], "claude");
        assert_eq!(body["shown"], false);
        assert_eq!(body["usage"]["logs"], "claude");
        assert_eq!(body["aliases"][0], "sonnet");

        assert!(card_matches_filter(&card, ""));
        assert!(card_matches_filter(&card, "cla"));
        assert!(card_matches_filter(&card, "ACME"));
        assert!(card_matches_filter(&card, "OPUS"));
        assert!(!card_matches_filter(&card, "deepseek"));

        let b_ok = mk_bucket("claude", false);
        let b_un = mk_bucket("claude", true);
        let mut keyed = card.clone();
        keyed.extra.insert("data_method".into(), serde_json::json!("API key"));
        assert_eq!(card_data_cell(&mk_card("claude", false), &[]), ("No scraper".to_string(), Some("hidden".to_string())));
        assert_eq!(card_data_cell(&card, &[&b_ok]), ("No scraper".to_string(), None));
        assert_eq!(card_data_cell(&keyed, &[]), ("API key".to_string(), Some("waiting for data".to_string())));
        assert_eq!(card_data_cell(&keyed, &[&b_ok, &b_un]), ("API key".to_string(), None));
        assert!(card_data_cell(&keyed, &[&b_un]).1.is_some());
        assert_eq!(card_updated_cell(&[], 0), "\u{2014}");

        let orphans = orphan_provider_ids(&[card], &[b_ok, mk_bucket("zeta", false), mk_bucket("alpha", false)]);
        assert_eq!(orphans, vec!["alpha", "zeta"]);
    }

    #[test]
    fn pulse_view_and_note_and_height_estimation() {
        use llmquota_egui::model::{CardRow, ModelUsage, PulseCardSchedule};

        let mut ps = PulseSettingsView::default();
        ps.settings.refresh_seconds = 20;
        ps.settings.view_seconds = 900;
        ps.settings.card_views.insert("claude".into(), Some(3600));
        ps.schedule.insert(
            "claude".into(),
            PulseCardSchedule {
                configured_seconds: 60,
                effective_seconds: 300,
                quiet: true,
            },
        );
        assert_eq!(
            pulse_view_and_note("claude", Some(&ps)),
            (3600, "quiet · every 5 min".to_string())
        );
        assert_eq!(
            pulse_view_and_note("openai", Some(&ps)),
            (900, "refreshing every 20s".to_string())
        );
        assert_eq!(
            pulse_view_and_note("openai", None),
            (900, "refreshing every 20s".to_string())
        );

        let b1 = mk_bucket("claude", false);
        let mut b2 = mk_bucket("claude", false);
        b2.model_id = "claude-weekly".into();
        let group = CardGroup {
            key: "claude:".into(),
            provider: "claude".into(),
            account: None,
            title: "Claude".into(),
            sort_label: "Claude".into(),
            palette: "orange".into(),
            console_url: None,
            rows: vec![
                CardRow {
                    bucket: b1.clone(),
                    label: "5h".into(),
                },
                CardRow {
                    bucket: b2.clone(),
                    label: "Weekly".into(),
                },
            ],
            all_buckets: vec![b1, b2],
        };
        let models = ProviderModels {
            provider: "claude".into(),
            catalog: vec!["m1".into(), "m2".into()],
            usage: vec![ModelUsage {
                model: "m1".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let base_h = estimate_card_height(&group, None, None, false, 340.0, false, false);
        let with_models = estimate_card_height(&group, None, Some(&models), false, 340.0, false, false);
        let with_alias = estimate_card_height(&group, None, Some(&models), false, 340.0, true, false);
        assert!(with_models > base_h);
        assert!(with_alias > with_models);
        // A card with no traffic in 24h and no monthly total shows no token section.
        let idle = ProviderModels { provider: "claude".into(), catalog: vec!["m1".into()], ..Default::default() };
        assert_eq!(estimate_card_height(&group, None, Some(&idle), false, 340.0, false, false), base_h);
    }

    #[test]
    fn app_refresh_unlocks_and_settings_dedup_waits_for_snapshot() {
        use std::sync::mpsc;

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let mut app = LlmQuotaApp::new(WorkerHandle { tx: cmd_tx, rx: ev_rx }, None, "http://127.0.0.1:1".into(), true);

        // Pending/offline Status unlocks refreshing even when status text repeats.
        app.refreshing = true;
        ev_tx
            .send(WorkerEvent::Status {
                text: "API up - waiting...".into(),
                ready: false,
            })
            .unwrap();
        app.drain_events();
        assert!(!app.refreshing);

        // Duplicate PutSettings is blocked while settings_pending is true.
        assert!(app.send_command(Command::PutSettings(serde_json::json!({"refresh_seconds": 60}))));
        assert!(app.settings_pending);
        assert!(!app.send_command(Command::PutSettings(serde_json::json!({"refresh_seconds": 120}))));
        assert!(cmd_rx.try_recv().is_ok());
        assert!(cmd_rx.try_recv().is_err());

        // Snapshot publishes first, then ActionDone clears settings_pending.
        ev_tx
            .send(WorkerEvent::Snapshot(Box::new(DashboardResponse::default())))
            .unwrap();
        app.drain_events();
        assert!(app.snapshot.is_some());
        assert!(app.settings_pending);

        ev_tx
            .send(WorkerEvent::ActionDone {
                card_id: None,
                message: "Settings updated".into(),
            })
            .unwrap();
        app.drain_events();
        assert!(!app.settings_pending);
        assert_eq!(app.notice, "Settings updated");

        // Send failure (disconnected worker) never locks refreshing.
        drop(cmd_rx);
        assert!(!app.send_command(Command::FetchNow));
        assert!(!app.refreshing);
    }
}
