use crate::{pulse_widget, settings_menu, theme};
use eframe::egui;
use llmquota_egui::client::{Command, WorkerEvent, WorkerHandle};
use llmquota_egui::model::{
    build_card_shown_body, build_groups, display_of, fmt_pct, has_plan_buckets, lead_bucket,
    move_key, now_epoch, resolve_renewal, sort_groups, status_meta, today_naive_date, Bucket,
    CardGroup, CardSpec, DashboardResponse, ProviderModels, PulseSettingsView, SortMode,
    StatusKind, UsagePulseProvider,
};
use llmquota_egui::prefs::{self, UiPrefs};
use llmquota_egui::provider_card::{self, CardView};
use llmquota_egui::pulse::{format_pulse_refresh, model_key, pulse_key, select_pulse_view};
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
pub enum CardStateTone {
    Muted,
    ItalicMuted,
    Good,
}

const SORT_MODES_ALL: [SortMode; 5] = [
    SortMode::Alpha,
    SortMode::Availability,
    SortMode::Underutilized,
    SortMode::Expiring,
    SortMode::Custom,
];
const SORT_MODES_NO_CUSTOM: [SortMode; 4] = [
    SortMode::Alpha,
    SortMode::Availability,
    SortMode::Underutilized,
    SortMode::Expiring,
];

pub fn available_sort_modes(has_custom_order: bool) -> &'static [SortMode] {
    if has_custom_order {
        &SORT_MODES_ALL
    } else {
        &SORT_MODES_NO_CUSTOM
    }
}

pub fn sort_mode_label(mode: SortMode) -> &'static str {
    match mode {
        SortMode::Alpha => "A→Z",
        SortMode::Availability => "⚡ Most available",
        SortMode::Underutilized => "📉 Most underutilized",
        SortMode::Expiring => "⏳ Use it or lose it",
        SortMode::Custom => "✋ Custom order",
    }
}

pub fn sort_mode_title(mode: SortMode) -> &'static str {
    match mode {
        SortMode::Alpha => "A→Z — alphabetical by provider label",
        SortMode::Availability => {
            "Most available — highest remaining % on the plan's highest-level window, then metered balance, then unavailable"
        }
        SortMode::Underutilized => {
            "Most underutilized — lowest burn vs. elapsed window time, then metered/exhausted, then unavailable"
        }
        SortMode::Expiring => {
            "Use it or lose it — least window time left with ≥10% free still to use first (highest % of window clock elapsed), then metered, then low-headroom/unknown-reset, then unavailable"
        }
        SortMode::Custom => "Your drag-and-drop order",
    }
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

pub fn status_panel_columns(avail_w: f32) -> usize {
    if !avail_w.is_finite() || avail_w < 640.0 {
        2
    } else if avail_w >= 1460.0 {
        7
    } else {
        4
    }
}

pub fn legend_column_count(avail_w: f32) -> usize {
    if !avail_w.is_finite() || avail_w < 580.0 {
        1
    } else if avail_w >= 980.0 {
        5
    } else {
        2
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

pub fn estimate_card_height(
    group: &CardGroup,
    spec: Option<&CardSpec>,
    models: Option<&ProviderModels>,
    compact: bool,
    card_w: f32,
    catalog_open: bool,
) -> f32 {
    let pad = if compact { 12.0 } else { 16.0 };
    let body_w = (card_w - 2.0 * pad).max(120.0);
    let mut h = 2.0 * pad + 32.0 + 27.0;

    let has_plans = has_plan_buckets(&group.all_buckets);
    if lead_bucket(&group.all_buckets).is_some() && has_plans {
        h += 29.0;
    }
    if group.account.as_deref().is_some_and(|s| !s.is_empty()) {
        h += 21.0;
    }
    let billing = spec.and_then(|s| s.billing.as_ref());
    if resolve_renewal(&group.all_buckets, billing, today_naive_date()).is_some() {
        h += if body_w < 210.0 { 30.0 } else { 22.0 };
    } else if has_plans {
        h += 21.0;
    }
    h += 15.0;

    let mut win_h = 0.0_f32;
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
                win_h += 30.0;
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
    h += win_h.min(if compact { 384.0 } else { 320.0 });

    let credit_ids: HashSet<&str> = group
        .all_buckets
        .iter()
        .flat_map(|b| b.reset_credits.iter().map(|c| c.id.as_str()))
        .collect();
    if !credit_ids.is_empty() {
        h += 51.0 + (credit_ids.len() as f32) * 20.0;
    }

    if let Some(m) = models {
        h += 41.0;
        if m.usage.is_empty() {
            h += 24.0;
        } else {
            h += 25.0 + (m.usage.len() as f32) * 23.0;
        }
        if m.monthly.is_some() {
            h += if body_w < 240.0 { 38.0 } else { 24.0 };
        }
        let used_keys: HashSet<String> = m.usage.iter().map(|u| model_key(&u.model)).collect();
        let no_traffic = m
            .catalog
            .iter()
            .filter(|id| !used_keys.contains(&model_key(id)))
            .count();
        if no_traffic > 0 {
            h += 24.0;
            if catalog_open {
                let per_row = (body_w / 76.0).floor().max(1.0);
                let rows = (m.catalog.len() as f32 / per_row).ceil().max(1.0);
                h += 4.0 + (rows * 22.0).min(160.0);
            }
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

pub fn card_state_label(card: &CardSpec, buckets: &[&Bucket]) -> (String, CardStateTone) {
    let measured = !buckets.is_empty();
    let unavailable = measured && buckets.iter().all(|b| b.unavailable);
    let text = if !card.shown {
        if measured {
            format!("template · {}", plural_word(buckets.len(), "window"))
        } else {
            "template (off)".to_string()
        }
    } else if !measured {
        "waiting for data".to_string()
    } else if unavailable {
        "unavailable".to_string()
    } else {
        plural_word(buckets.len(), "window")
    };
    let tone = if !measured {
        CardStateTone::ItalicMuted
    } else if unavailable {
        CardStateTone::Muted
    } else {
        CardStateTone::Good
    };
    (text, tone)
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
    card_rects: HashMap<String, egui::Rect>,
    version_label: String,
}

impl LlmQuotaApp {
    pub fn new(handle: WorkerHandle, prefs_path: Option<PathBuf>) -> Self {
        let prefs = prefs_path.as_deref().map(prefs::load).unwrap_or_default();
        Self {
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
            card_rects: HashMap::new(),
            version_label: app_version_label(),
        }
    }

    fn send_command(&mut self, cmd: Command) -> bool {
        let track_id = match &cmd {
            Command::RefreshCard(id) => Some(id.clone()),
            Command::SetCardShown { card_id, .. } => Some(card_id.clone()),
            Command::FetchNow | Command::RetryService | Command::PutSettings(_) => None,
        };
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
            &self.prefs.custom_order,
            &d.cards,
            now_epoch(),
        );
        self.groups = groups;
    }

    fn set_sort_mode(&mut self, mode: SortMode) {
        if self.prefs.sort_mode != mode.as_str() {
            self.prefs.sort_mode = mode.as_str().to_string();
            self.save_prefs();
            self.rebuild_groups();
        }
    }

    fn toggle_density(&mut self) {
        self.prefs.compact = !self.prefs.compact;
        self.save_prefs();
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
                WorkerEvent::Snapshot(d) => {
                    self.snapshot = Some(*d);
                    self.ready = true;
                    self.refreshing = false;
                    self.last_fetch_at = Some(Instant::now());
                    self.rebuild_groups();
                }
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
        let mut next_sort: Option<SortMode> = None;
        let mut do_refresh = false;
        let mut do_density = false;
        let mut menu_cmd: Option<Command> = None;

        let card_count = self.snapshot.as_ref().map(|d| d.cards.len()).unwrap_or(0);
        let default_refresh_seconds = self
            .snapshot
            .as_ref()
            .and_then(|d| d.pulse_settings.as_ref())
            .map(|p| p.settings.refresh_seconds)
            .unwrap_or(20);
        let source = self
            .snapshot
            .as_ref()
            .map(|d| d.state.source.as_str())
            .filter(|s| !s.is_empty());
        let generated_at = self
            .snapshot
            .as_ref()
            .map(|d| d.state.generated_at.as_str())
            .unwrap_or("");
        let fetched_str = format_time_since_secs(
            self.last_fetch_at
                .map(|t| t.elapsed().as_secs().min(i64::MAX as u64) as i64),
        );
        let state_str = time_since_rfc3339(generated_at, now_epoch());

        let draw_left = |ui: &mut egui::Ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 6.0);
                let logo_frame = egui::Frame::default()
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let (icon_rect, _) = ui.allocate_exact_size(
                                egui::vec2(28.0, 28.0),
                                egui::Sense::hover(),
                            );
                            theme::draw_threadbull_logo(ui, icon_rect);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(
                                    egui::RichText::new("LLMQuota")
                                        .font(theme::semibold_font(20.0))
                                        .color(theme::ZINC_100),
                                );
                                ui.label(
                                    egui::RichText::new("by Threadbull")
                                        .font(theme::semibold_font(12.0))
                                        .color(theme::ZINC_400),
                                );
                            });
                        });
                    });
                let logo_resp = ui
                    .interact(
                        logo_frame.response.rect,
                        ui.id().with("threadbull_logo"),
                        egui::Sense::click(),
                    )
                    .on_hover_text("Threadbull — threadbull.com");
                if logo_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if logo_resp.clicked() {
                    let _ = open_url_detached("https://threadbull.com");
                }

                theme::draw_pill_chip(
                    ui,
                    &self.version_label,
                    egui::Color32::TRANSPARENT,
                    theme::SURFACE_600,
                    theme::ZINC_400,
                    theme::mono_font(10.0),
                    Some("Dashboard version"),
                );

                if let Some(src) = source {
                    if src == "mock" {
                        theme::draw_pill_chip(
                            ui,
                            "🧪 mock data",
                            egui::Color32::from_rgba_unmultiplied(0x3F, 0x3F, 0x46, 102),
                            egui::Color32::from_rgba_unmultiplied(0x52, 0x52, 0x5B, 128),
                            theme::ZINC_300,
                            egui::FontId::proportional(12.0),
                            Some("Mock data — no provider was scraped for this snapshot"),
                        );
                    } else {
                        theme::draw_pill_chip(
                            ui,
                            "● live",
                            egui::Color32::from_rgba_unmultiplied(0x10, 0xB9, 0x81, 38),
                            egui::Color32::from_rgba_unmultiplied(0x10, 0xB9, 0x81, 102),
                            theme::EMERALD_300,
                            egui::FontId::proportional(12.0),
                            Some("Live data scraped from the provider APIs"),
                        );
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "One card per subscription · cards are JSON specifications · drag a card to set your own order",
                )
                .size(14.0)
                .color(theme::ZINC_400),
            );
        };

        let draw_right = |ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if theme::web_text_button(
                    ui,
                    &format!("Cards ({card_count})"),
                    self.view == View::Cards,
                    true,
                    6,
                    egui::vec2(12.0, 6.0),
                    "Card registry — show or hide card specs",
                )
                .clicked()
                {
                    next_view = Some(View::Cards);
                }
                if theme::web_text_button(
                    ui,
                    "Dashboard",
                    self.view == View::Dashboard,
                    true,
                    6,
                    egui::vec2(12.0, 6.0),
                    "Dashboard — every card and its quota windows",
                )
                .clicked()
                {
                    next_view = Some(View::Dashboard);
                }
            });

            if self.view == View::Dashboard {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    let default_pulse = PulseSettingsView::default();
                    let pulse_view = self
                        .snapshot
                        .as_ref()
                        .and_then(|d| d.pulse_settings.as_ref())
                        .unwrap_or(&default_pulse);
                    if let Some(cmd) =
                        settings_menu::global_menu(ui, pulse_view, self.settings_pending)
                    {
                        menu_cmd = Some(cmd);
                    }

                    let density_tip = if self.prefs.compact {
                        "Comfortable cards — larger cards, 4 per row"
                    } else {
                        "Compact cards — narrow cards, more per row"
                    };
                    if theme::web_icon_button(
                        ui,
                        self.prefs.compact,
                        true,
                        density_tip,
                        |painter, rect, col| {
                            theme::draw_density_icon(painter, rect, self.prefs.compact, col);
                        },
                    )
                    .clicked()
                    {
                        do_density = true;
                    }

                    let current_mode = SortMode::from_str_lossy(&self.prefs.sort_mode);
                    let combo_resp = egui::ComboBox::from_id_salt("sort_mode_combo")
                        .selected_text(
                            egui::RichText::new(sort_mode_label(current_mode))
                                .size(12.0)
                                .color(theme::ZINC_200),
                        )
                        .show_ui(ui, |ui| {
                            for &mode in available_sort_modes(!self.prefs.custom_order.is_empty()) {
                                let selected = mode == current_mode;
                                if ui
                                    .selectable_label(selected, sort_mode_label(mode))
                                    .on_hover_text(sort_mode_title(mode))
                                    .clicked()
                                {
                                    next_sort = Some(mode);
                                }
                            }
                        });
                    combo_resp
                        .response
                        .on_hover_text(sort_mode_title(current_mode));

                    let refresh_tip = if self.refreshing {
                        "Refreshing…"
                    } else {
                        "Refresh now — reload quota state from the daemon"
                    };
                    if theme::web_icon_button(
                        ui,
                        false,
                        !self.refreshing,
                        refresh_tip,
                        theme::draw_refresh_icon,
                    )
                    .clicked()
                    {
                        do_refresh = true;
                    }
                });
            }

            let time_tip = format!(
                "Each card auto-refreshes on its own schedule (global default {default_refresh_seconds}s; override per card in its ☰ menu, or change the global defaults in the ☰ next to it)"
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    egui::RichText::new(fetched_str)
                        .font(theme::mono_font(12.0))
                        .color(theme::ZINC_300),
                )
                .on_hover_text(&time_tip);
                ui.label(egui::RichText::new("fetched:").size(12.0).color(theme::ZINC_500))
                    .on_hover_text(&time_tip);
            });
            if let Some(st) = state_str {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        egui::RichText::new(st)
                            .font(theme::mono_font(12.0))
                            .color(theme::ZINC_400),
                    )
                    .on_hover_text(&time_tip);
                    ui.label(egui::RichText::new("state:").size(12.0).color(theme::ZINC_500))
                        .on_hover_text(&time_tip);
                });
            }
        };

        if content_w >= 760.0 {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_max_width((content_w - 300.0).max(260.0));
                    draw_left(ui);
                });
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width().max(260.0), 0.0),
                    egui::Layout::top_down(egui::Align::Max),
                    |ui| draw_right(ui),
                );
            });
        } else {
            ui.vertical(|ui| {
                draw_left(ui);
                ui.add_space(10.0);
                draw_right(ui);
            });
        }

        if let Some(v) = next_view {
            self.view = v;
            if v != View::Dashboard {
                self.drag_key = None;
            }
        }
        if let Some(mode) = next_sort {
            self.set_sort_mode(mode);
        }
        if do_density {
            self.toggle_density();
        }
        if do_refresh && self.send_command(Command::FetchNow) {
            self.refreshing = true;
        }
        if let Some(cmd) = menu_cmd {
            self.send_command(cmd);
        }
    }

    fn draw_feedback(&mut self, ui: &mut egui::Ui, content_w: f32) {
        let mut do_retry = false;
        let mut dismiss_notice = false;

        if !self.ready {
            ui.add_space(12.0);
            egui::Frame::default()
                .fill(egui::Color32::from_rgba_unmultiplied(0xEF, 0x44, 0x44, 26))
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    egui::Color32::from_rgba_unmultiplied(0xEF, 0x44, 0x44, 102),
                ))
                .corner_radius(egui::CornerRadius::same(12))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width((content_w - 24.0).max(200.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(self.status_text.as_str())
                                .font(theme::semibold_font(13.0))
                                .color(theme::RED_300),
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
                            .color(theme::ZINC_400),
                        );
                    }
                });
        }

        if !self.notice.is_empty() {
            ui.add_space(8.0);
            theme::panel_card_frame().show(ui, |ui| {
                ui.set_width((content_w - 24.0).max(200.0));
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(self.notice.as_str())
                            .font(theme::mono_font(11.0))
                            .color(theme::ZINC_300),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::web_text_button(
                            ui,
                            "Dismiss",
                            false,
                            true,
                            6,
                            egui::vec2(8.0, 2.0),
                            "Dismiss message",
                        )
                        .clicked()
                        {
                            dismiss_notice = true;
                        }
                    });
                });
            });
        }

        if do_retry {
            self.send_command(Command::RetryService);
        }
        if dismiss_notice {
            self.notice.clear();
        }
    }

    fn draw_status_panels(&self, ui: &mut egui::Ui, content_w: f32) {
        let Some(d) = &self.snapshot else {
            return;
        };
        let s = &d.summary;
        let spec_by_id: HashMap<&str, &CardSpec> =
            d.cards.iter().map(|c| (c.id.as_str(), c)).collect();

        let panels: [(&str, usize, &[String], egui::Color32); 7] = [
            (
                "Available",
                s.available.providers.len(),
                &s.available.providers,
                theme::ZINC_100,
            ),
            (
                "Paid backup",
                s.backup.providers.len(),
                &s.backup.providers,
                theme::SKY_300,
            ),
            (
                "Critical",
                s.critical.count.max(0) as usize,
                &s.critical.providers,
                theme::AMBER_300,
            ),
            (
                "High",
                s.high.count.max(0) as usize,
                &s.high.providers,
                theme::ORANGE_300,
            ),
            (
                "Cooldown",
                s.exhausted.count.max(0) as usize,
                &s.exhausted.providers,
                theme::RED_300,
            ),
            (
                "Unavailable",
                s.unavailable.count.max(0) as usize,
                &s.unavailable.providers,
                theme::ZINC_400,
            ),
            (
                "Metered",
                s.metered.count.max(0) as usize,
                &s.metered.providers,
                theme::BLUE_300,
            ),
        ];

        ui.add_space(16.0);
        let cols = status_panel_columns(content_w);
        let gap = 8.0_f32;
        let col_w = ((content_w - gap * (cols as f32 - 1.0)) / cols as f32).max(130.0);
        let inner_w = (col_w - 24.0).max(100.0);

        egui::Grid::new("status_stats_grid")
            .num_columns(cols)
            .min_col_width(col_w)
            .max_col_width(col_w)
            .spacing([gap, gap])
            .show(ui, |ui| {
                for (i, &(label, count, providers, accent)) in panels.iter().enumerate() {
                    let resp = theme::panel_card_frame().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(inner_w);
                            ui.set_min_height(72.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(label.to_uppercase())
                                        .size(10.0)
                                        .color(theme::ZINC_500),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(count.to_string())
                                                .font(theme::mono_semibold_font(18.0))
                                                .color(accent),
                                        );
                                    },
                                );
                            });
                            ui.add_space(6.0);
                            if providers.is_empty() {
                                ui.label(
                                    egui::RichText::new("none")
                                        .size(11.0)
                                        .color(theme::ZINC_600),
                                );
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                    for p in providers {
                                        let spec = spec_by_id.get(p.as_str()).copied();
                                        let chip_label = spec
                                            .filter(|c| !c.label.is_empty())
                                            .map(|c| c.label.as_str())
                                            .unwrap_or(p.as_str());
                                        let palette = spec
                                            .map(|c| c.palette.as_str())
                                            .unwrap_or("zinc");
                                        let url = spec.and_then(|c| c.url.as_deref());
                                        let notes = spec.and_then(|c| c.notes.as_deref());
                                        theme::draw_provider_chip(
                                            ui, chip_label, palette, url, notes, true,
                                        );
                                    }
                                });
                            }
                        });
                    });
                    resp.response.on_hover_text(format!(
                        "{label}: {}",
                        plural_word(count, "provider")
                    ));
                    if (i + 1) % cols == 0 {
                        ui.end_row();
                    }
                }
            });
    }

    fn draw_next_pick(&self, ui: &mut egui::Ui, content_w: f32) {
        let Some(d) = &self.snapshot else {
            return;
        };
        let Some(top) = &d.summary.top_recommendation else {
            return;
        };
        let provider_label = d
            .cards
            .iter()
            .find(|c| c.id == top.provider)
            .filter(|c| !c.label.is_empty())
            .map(|c| c.label.as_str())
            .unwrap_or(top.provider.as_str());
        let model_label = if top.display_name.is_empty() {
            top.model_id.as_str()
        } else {
            top.display_name.as_str()
        };

        ui.add_space(8.0);
        let resp = theme::panel_card_frame().show(ui, |ui| {
            ui.set_width((content_w - 24.0).max(200.0));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.label(
                    egui::RichText::new("NEXT PICK")
                        .size(10.0)
                        .color(theme::ZINC_500),
                );
                ui.label(
                    egui::RichText::new(format!("★ {model_label}"))
                        .font(theme::semibold_font(14.0))
                        .color(theme::EMERALD_300),
                );
                let tail = if top.tier_type != "metered" {
                    let free = (100.0 - top.capacity.used_pct).max(0.0);
                    format!("{provider_label} · {} free", fmt_pct(free, 1))
                } else {
                    provider_label.to_string()
                };
                ui.label(egui::RichText::new(tail).size(11.0).color(theme::ZINC_500));
            });
        });
        resp.response.on_hover_text(
            "The model the router would pick right now (lowest priority with at least 10% headroom in every cap)",
        );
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
                                .color(theme::ZINC_300),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "Wait for the next scraper tick, run npm run reset-state, or switch to Cards to show hidden cards.",
                            )
                            .size(12.0)
                            .color(theme::ZINC_500),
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

        let mut pending_cmds: Vec<Command> = Vec::new();
        let mut started_drag: Option<String> = None;
        let mut stopped_drag = false;
        let mut new_rects: HashMap<String, egui::Rect> = HashMap::with_capacity(self.groups.len());

        let cols = grid_column_count(content_w, self.prefs.compact);
        let gap = if self.prefs.compact { 12.0 } else { 16.0 };
        let min_card_w = if self.prefs.compact { 210.0 } else { 280.0 };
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
                                self.prefs.compact,
                                card_w,
                                self.catalog_open.contains(&g.key),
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
                                compact: self.prefs.compact,
                                width: card_w,
                                height: row_h,
                                dragging: is_dragging,
                                drop_target: is_drop_target,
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
                                if let Some(cmd) = settings_menu::card_menu(
                                    ui,
                                    &g.provider,
                                    spec,
                                    pulse_view_settings,
                                    busy,
                                ) {
                                    pending_cmds.push(cmd);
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
                            started_drag = Some(g.key.clone());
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
        if let Some(src) = started_drag {
            self.drag_key = Some(src);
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
                            self.prefs.custom_order = next_order;
                            self.prefs.sort_mode = SortMode::Custom.as_str().to_string();
                            self.save_prefs();
                            self.rebuild_groups();
                        }
                    }
                }
            }
        }

        for cmd in pending_cmds {
            self.send_command(cmd);
        }
    }

    fn draw_legend(&self, ui: &mut egui::Ui, content_w: f32) {
        let Some(d) = &self.snapshot else {
            return;
        };
        let default_refresh = d
            .pulse_settings
            .as_ref()
            .map(|p| p.settings.refresh_seconds)
            .unwrap_or(20);
        let legend_items: [(StatusKind, egui::Color32); 5] = [
            (StatusKind::Critical, theme::AMBER_300),
            (StatusKind::Moderate, theme::EMERALD_300),
            (StatusKind::Cooldown, theme::RED_300),
            (StatusKind::Metered, theme::BLUE_300),
            (StatusKind::Unavailable, theme::ZINC_400),
        ];

        ui.add_space(32.0);
        ui.separator();
        ui.add_space(16.0);
        ui.label(
            egui::RichText::new("STATUS LEGEND")
                .size(12.0)
                .color(theme::ZINC_500),
        );
        ui.add_space(10.0);

        let cols = legend_column_count(content_w);
        let gap = 12.0_f32;
        let col_w = ((content_w - gap * (cols as f32 - 1.0)) / cols as f32).max(160.0);
        let inner_w = (col_w - 24.0).max(136.0);

        egui::Grid::new("legend_grid")
            .num_columns(cols)
            .min_col_width(col_w)
            .max_col_width(col_w)
            .spacing([gap, gap])
            .show(ui, |ui| {
                for (i, &(kind, tone)) in legend_items.iter().enumerate() {
                    let meta = status_meta(kind);
                    let resp = theme::panel_card_frame().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(inner_w);
                            ui.set_min_height(56.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                ui.label(egui::RichText::new(meta.emoji).size(18.0));
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(meta.label)
                                            .font(theme::semibold_font(14.0))
                                            .color(tone),
                                    );
                                    ui.label(
                                        egui::RichText::new(meta.description)
                                            .size(12.0)
                                            .color(theme::ZINC_500),
                                    );
                                });
                            });
                        });
                    });
                    resp.response.on_hover_text(meta.description);
                    if (i + 1) % cols == 0 {
                        ui.end_row();
                    }
                }
            });

        ui.add_space(16.0);
        ui.label(
            egui::RichText::new(format!(
                "Per-card auto-refresh (default {default_refresh}s) · routed to lowest routing_priority · token usage read from local CLI logs (Claude Code, Codex, Kimi Code, Qwen)"
            ))
            .size(11.0)
            .color(theme::ZINC_600),
        );
    }

    fn draw_cards_view(&mut self, ui: &mut egui::Ui, content_w: f32) {
        let mut toggle_req: Option<(String, serde_json::Value)> = None;

        ui.add_space(20.0);
        if let Some(d) = &self.snapshot {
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
                            .color(theme::ZINC_100),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {shown_count} shown · {with_data} with data · {waiting} waiting",
                            plural_word(d.cards.len(), "card")
                        ))
                        .size(11.0)
                        .color(theme::ZINC_500),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.card_filter)
                            .hint_text("filter by id, label, company or alias…")
                            .desired_width(240.0),
                    );
                });
            });

            ui.add_space(12.0);
            let visible: Vec<&CardSpec> = d
                .cards
                .iter()
                .filter(|c| card_matches_filter(c, &self.card_filter))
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
                        .color(theme::ZINC_500),
                    );
                } else if visible.is_empty() {
                    ui.label(
                        egui::RichText::new(format!(
                            "No card matches \"{}\".",
                            self.card_filter
                        ))
                        .italics()
                        .size(11.0)
                        .color(theme::ZINC_500),
                    );
                } else {
                    egui::Grid::new("cards_registry_grid")
                        .num_columns(6)
                        .spacing([14.0, 8.0])
                        .show(ui, |ui| {
                            for hdr in ["CARD", "ID", "WINDOWS", "SOURCE", "STATE", "ACTION"] {
                                ui.label(
                                    egui::RichText::new(hdr)
                                        .size(10.0)
                                        .color(theme::ZINC_500),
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
                                    if let Some(co) = card
                                        .company
                                        .as_deref()
                                        .filter(|s| !s.is_empty())
                                    {
                                        ui.label(
                                            egui::RichText::new(co)
                                                .size(11.0)
                                                .color(theme::ZINC_500),
                                        );
                                    }
                                });

                                ui.label(
                                    egui::RichText::new(card.id.as_str())
                                        .font(theme::mono_font(11.0))
                                        .color(theme::ZINC_400),
                                );

                                let win_str = if card.windows.is_empty() {
                                    "dynamic".to_string()
                                } else {
                                    card.windows.len().to_string()
                                };
                                ui.label(
                                    egui::RichText::new(win_str)
                                        .size(11.0)
                                        .color(theme::ZINC_400),
                                );

                                let src = card.source.as_deref().unwrap_or("shipped");
                                let src_col = if src == "shipped" {
                                    theme::SKY_300
                                } else {
                                    theme::AMBER_300
                                };
                                ui.label(
                                    egui::RichText::new(src.to_uppercase())
                                        .size(10.0)
                                        .color(src_col),
                                );

                                let card_buckets = buckets_by_provider
                                    .get(card.id.as_str())
                                    .map(Vec::as_slice)
                                    .unwrap_or(&[]);
                                let (state_txt, tone) = card_state_label(card, card_buckets);
                                let state_col = match tone {
                                    CardStateTone::Good => theme::EMERALD_300,
                                    CardStateTone::Muted | CardStateTone::ItalicMuted => {
                                        theme::ZINC_500
                                    }
                                };
                                let mut rt =
                                    egui::RichText::new(state_txt).size(11.0).color(state_col);
                                if tone == CardStateTone::ItalicMuted {
                                    rt = rt.italics();
                                }
                                ui.label(rt);

                                let toggle_body =
                                    build_card_shown_body(&card.id, card, !card.shown);
                                let busy =
                                    self.inflight.contains(&card.id) || toggle_body.is_none();
                                let (btn_text, bg, border, fg, tip) = if card.shown {
                                    (
                                        "Hide",
                                        theme::SURFACE_800,
                                        theme::SURFACE_700,
                                        theme::ZINC_300,
                                        "Hide this card from the dashboard (stays in this list)",
                                    )
                                } else {
                                    (
                                        "Show",
                                        egui::Color32::from_rgba_unmultiplied(
                                            theme::EMERALD_500.r(),
                                            theme::EMERALD_500.g(),
                                            theme::EMERALD_500.b(),
                                            26,
                                        ),
                                        egui::Color32::from_rgba_unmultiplied(
                                            theme::EMERALD_500.r(),
                                            theme::EMERALD_500.g(),
                                            theme::EMERALD_500.b(),
                                            102,
                                        ),
                                        theme::EMERALD_300,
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
                                    .on_hover_text(tip);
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
                            .color(theme::ZINC_500),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "These buckets still render with a generic card. Create a card to give them a label, palette, console link and declared windows.",
                        )
                        .size(11.0)
                        .color(theme::ZINC_500),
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
                .color(theme::ZINC_600),
            );
        } else {
            theme::panel_card_frame().show(ui, |ui| {
                ui.set_width((content_w - 24.0).max(200.0));
                ui.label(
                    egui::RichText::new("Waiting for quota state before listing cards...")
                        .size(12.0)
                        .color(theme::ZINC_400),
                );
            });
        }

        if let Some((card_id, body)) = toggle_req {
            self.send_command(Command::SetCardShown { card_id, body });
        }
    }
}

impl eframe::App for LlmQuotaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();
        ctx.request_repaint_after(Duration::from_millis(500));

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(theme::SURFACE_950))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let full_w = ui.available_width();
                        let min_pad = if full_w >= 328.0 { 24.0 } else { 8.0 };
                        let avail_inner = (full_w - min_pad * 2.0).max(160.0);
                        let content_w = if self.prefs.compact {
                            avail_inner
                        } else {
                            avail_inner.min(1500.0)
                        };
                        let side_pad = ((full_w - content_w) * 0.5).max(min_pad);

                        ui.add_space(24.0);
                        ui.horizontal(|ui| {
                            ui.add_space(side_pad);
                            ui.vertical(|ui| {
                                ui.set_width(content_w);
                                self.draw_header(ui, content_w);
                                self.draw_feedback(ui, content_w);
                                match self.view {
                                    View::Cards => self.draw_cards_view(ui, content_w),
                                    View::Dashboard => {
                                        self.draw_status_panels(ui, content_w);
                                        self.draw_next_pick(ui, content_w);
                                        self.draw_dashboard_cards(ui, content_w);
                                        self.draw_legend(ui, content_w);
                                    }
                                }
                            });
                        });
                        ui.add_space(24.0);
                    });
            });
    }
}

#[cfg(test)]
mod tests {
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
    fn grid_status_and_legend_column_counts() {
        assert_eq!(grid_column_count(1312.0, false), 3);
        assert_eq!(grid_column_count(1312.0, true), 5);
        assert_eq!(grid_column_count(200.0, true), 1);

        assert_eq!(status_panel_columns(500.0), 2);
        assert_eq!(status_panel_columns(1200.0), 4);
        assert_eq!(status_panel_columns(1500.0), 7);

        assert_eq!(legend_column_count(400.0), 1);
        assert_eq!(legend_column_count(700.0), 2);
        assert_eq!(legend_column_count(1200.0), 5);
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
        assert_eq!(
            card_state_label(&mk_card("claude", false), &[]),
            ("template (off)".to_string(), CardStateTone::ItalicMuted)
        );
        assert_eq!(
            card_state_label(&mk_card("claude", false), &[&b_ok]),
            ("template · 1 window".to_string(), CardStateTone::Good)
        );
        assert_eq!(
            card_state_label(&card, &[]),
            ("waiting for data".to_string(), CardStateTone::ItalicMuted)
        );
        assert_eq!(
            card_state_label(&card, &[&b_un]),
            ("unavailable".to_string(), CardStateTone::Muted)
        );
        assert_eq!(
            card_state_label(&card, &[&b_ok, &b_un]),
            ("2 windows".to_string(), CardStateTone::Good)
        );

        let orphans = orphan_provider_ids(&[card], &[b_ok, mk_bucket("zeta", false), mk_bucket("alpha", false)]);
        assert_eq!(orphans, vec!["alpha", "zeta"]);
        assert_eq!(available_sort_modes(false).len(), 4);
        assert_eq!(available_sort_modes(true).len(), 5);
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
        let base_h = estimate_card_height(&group, None, None, false, 340.0, false);
        let with_models_closed =
            estimate_card_height(&group, None, Some(&models), false, 340.0, false);
        let with_models_open =
            estimate_card_height(&group, None, Some(&models), false, 340.0, true);
        assert!(with_models_closed > base_h);
        assert!(with_models_open > with_models_closed);
    }

    #[test]
    fn app_refresh_unlocks_and_settings_dedup_waits_for_snapshot() {
        use std::sync::mpsc;

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let mut app = LlmQuotaApp::new(WorkerHandle { tx: cmd_tx, rx: ev_rx }, None);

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
