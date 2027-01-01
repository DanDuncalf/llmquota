use llmquota_egui::palette;
use eframe::egui;
use llmquota_egui::client::Command;
use llmquota_egui::model::{build_card_shown_body, CardSpec, PulseSettingsView};
use llmquota_egui::pulse::{
    format_pulse_refresh, format_pulse_view, PULSE_REFRESH_MAX, PULSE_REFRESH_MIN, PULSE_REFRESH_OPTIONS,
    PULSE_VIEW_MAX, PULSE_VIEW_MIN, PULSE_VIEW_OPTIONS,
};
use serde_json::{json, Value};

const ALERT_THRESHOLD_OPTIONS: [i64; 6] = [50, 75, 80, 90, 95, 99];
/// The daemon's log files: how many to keep, and hours per file.
const LOG_KEEP_OPTIONS: [i64; 4] = [1, 3, 7, 14];
const LOG_KEEP_MIN: i64 = 1;
const LOG_KEEP_MAX: i64 = 100;
const LOG_HOURS_OPTIONS: [i64; 5] = [1, 6, 12, 24, 168];
const LOG_HOURS_MIN: i64 = 1;
const LOG_HOURS_MAX: i64 = 720;

/// "1 hour", "24 hours", "7 days".
pub fn format_log_hours(h: i64) -> String {
    match h {
        1 => "1 hour".into(),
        h if h % 24 == 0 && h >= 48 => format!("{} days", h / 24),
        h => format!("{h} hours"),
    }
}
const MENU_WIDTH: f32 = 208.0;
const PANE_WIDTH: f32 = 248.0;
const MENU_MAX_HEIGHT: f32 = 520.0;
const MENU_FRAME_MARGIN_Y: f32 = 8.0;
const VIEWPORT_MARGIN: f32 = 8.0;
const TRIGGER_GAP: f32 = 4.0;
const TICK_COLUMN_PAD: f32 = 28.0;
const TEXT_RIGHT_PAD: f32 = 12.0;

#[allow(non_snake_case)]
fn SURFACE_850() -> egui::Color32 {
    palette::rgb(0x15, 0x18, 0x1D)
}
#[allow(non_snake_case)]
fn ZINC_400() -> egui::Color32 {
    palette::rgb(0xA1, 0xA1, 0xAA)
}
#[allow(non_snake_case)]
fn SURFACE_800() -> egui::Color32 {
    palette::rgb(0x1B, 0x1F, 0x25)
}
#[allow(non_snake_case)]
fn SURFACE_700() -> egui::Color32 {
    palette::rgb(0x23, 0x27, 0x2E)
}
#[allow(non_snake_case)]
fn SURFACE_600() -> egui::Color32 {
    palette::rgb(0x3A, 0x40, 0x49)
}
#[allow(non_snake_case)]
fn ZINC_100() -> egui::Color32 {
    palette::rgb(0xF4, 0xF4, 0xF5)
}
#[allow(non_snake_case)]
fn ZINC_200() -> egui::Color32 {
    palette::rgb(0xE4, 0xE4, 0xE7)
}
#[allow(non_snake_case)]
fn ZINC_300() -> egui::Color32 {
    palette::rgb(0xD4, 0xD4, 0xD8)
}
#[allow(non_snake_case)]
fn ZINC_500() -> egui::Color32 {
    palette::rgb(0x71, 0x71, 0x7A)
}
#[allow(non_snake_case)]
fn AMBER_200() -> egui::Color32 {
    palette::rgb(0xFD, 0xE6, 0x8A)
}
#[allow(non_snake_case)]
fn ZINC_600() -> egui::Color32 {
    palette::rgb(0x52, 0x52, 0x5B)
}
#[allow(non_snake_case)]
fn EMERALD_300() -> egui::Color32 {
    palette::rgb(0x6E, 0xE7, 0xB7)
}

/// Action returned by the standalone toolbar sort controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortControlAction {
    Mode(String),
    ToggleReversed,
}

/// What the Settings menu asked for: a server write, or a local choice.
#[derive(Debug)]
pub enum SettingsAction {
    Server(Command),
    HideUnavailable(bool),
    /// "bars" or "dials".
    CardStyle(String),
    /// This window's default graph range (seconds).
    GraphView(i64),
    Theme(String),
    OnTop(String),
    Reload,
    /// The server list and this machine's remote access.
    SwitchServer(String),
    AddServer,
    EditServer(String),
    RemoveServer(String),
    CopyServerLink(String),
    CopyText(String),
    ToggleShowLinks,
    /// Open the Servers or Remote access dialog.
    OpenServers,
    OpenRemoteAccess,
    SetLan(bool),
    SetTls(bool),
    ResetKey(String),
}

/// A pick in a card's ☰ pane: a server change, or this window's graph
/// range for the card (`None` = this window's default).
pub enum CardMenuAction {
    Server(Command),
    View(Option<i64>),
}

/// One row of the SERVERS section.
pub struct ServerRow {
    /// "" for this computer.
    pub id: String,
    pub alias: String,
    pub address: String,
    /// "Admin", "Read-only" or "".
    pub badge: &'static str,
    pub active: bool,
    /// Green connected, amber connecting, red key problem, grey unreachable.
    pub dot: egui::Color32,
}

pub const ADMIN_WARNING: &str = "Share the admin link only with devices you control. Anyone with it can change refresh rates, alerts, names, card links and which cards show, for every device. Faster refresh rates can run into your providers' rate limits.";

/// The local (per-client) choices the Settings menu shows.
pub struct LocalSettings<'a> {
    pub hide_unavailable: bool,
    /// The full cards' style: "bars" (default) or "dials".
    pub card_style: &'a str,
    pub theme: &'a str,
    /// "list", "always" or "off".
    pub on_top: &'a str,
    /// Version, data source and fetch age, shown at the bottom.
    pub footer: Vec<String>,
    pub servers: Vec<ServerRow>,
    /// This machine's `GET /api/access`, while it is the server on screen.
    pub access: Option<&'a serde_json::Value>,
    /// The server on screen, by its name in the server list.
    pub server_name: &'a str,
    /// The server on screen was added with its read-only link: its settings
    /// show but can't change.
    pub read_only: bool,
}

/// Under a read-only link, why the server's settings are greyed out.
pub const READ_ONLY_NOTE: &str = "Read-only link: these are the server's and can't change here. Add its admin link to change them.";

const SORT_OPTIONS: [(&str, &str, &str); 5] = [
    ("alpha", "Name", "Name — alphabetical by provider label (▼ A→Z, ▲ Z→A)"),
    ("availability", "Availability", "Availability — remaining % on the plan's highest-level window, then metered balance, then unavailable"),
    ("underutilized", "Utilization", "Utilization — burn vs. elapsed window time (▼ least used first, ▲ most used first)"),
    ("expiring", "Expiring", "Expiring — window time left with ≥10% free (▼ soonest first, ▲ latest first)"),
    ("custom", "Custom", "Custom — your drag-and-drop order (▼ saved order, ▲ reversed)"),
];

/// Standalone toolbar sort controls for right-to-left header layout:
/// draws the dual-arrow reverse button first (rightmost) and the mode dropdown
/// second so left-to-right they read `[Sort mode ▾] [▲▼]`.
pub fn sort_controls(
    ui: &mut egui::Ui,
    sort_mode: &str,
    sort_reversed: bool,
    has_custom_order: bool,
    _compact: bool,
) -> Option<SortControlAction> {
    let mut out = None;

    // 1. Reverse dual-arrow button (rightmost in RTL).
    let (arrow_rect, arrow_resp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    if ui.is_rect_visible(arrow_rect) {
        let hovered = arrow_resp.hovered();
        let bg = if hovered { SURFACE_700() } else { SURFACE_800() };
        let active_fg = if hovered { ZINC_100() } else { ZINC_200() };
        ui.painter().rect_filled(arrow_rect, egui::CornerRadius::same(6), bg);
        ui.painter().rect_stroke(
            arrow_rect,
            egui::CornerRadius::same(6),
            egui::Stroke::new(1.0_f32, SURFACE_700()),
            egui::StrokeKind::Inside,
        );
        crate::theme::draw_sort_arrow_icon(
            ui.painter(),
            egui::Rect::from_center_size(arrow_rect.center(), egui::vec2(14.0, 14.0)),
            sort_reversed,
            active_fg,
            ZINC_500(),
        );
    }
    if arrow_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if arrow_resp.clicked() {
        out = Some(SortControlAction::ToggleReversed);
    }
    let arrow_tip = if sort_reversed {
        "Order: reversed — click for normal order"
    } else {
        "Order: normal — click to reverse"
    };
    arrow_resp.on_hover_text(arrow_tip);

    // 2. Mode dropdown button.
    let active_opt = SORT_OPTIONS.iter().find(|(m, _, _)| *m == sort_mode).unwrap_or(&SORT_OPTIONS[0]);
    let btn_label = active_opt.1;
    let font = egui::FontId::proportional(11.5);
    let text_galley = ui.painter().layout_no_wrap(btn_label.to_string(), font.clone(), ZINC_300());
    let btn_w = (text_galley.size().x + 28.0).ceil();
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(btn_w, 28.0), egui::Sense::click());
    let popup_id = resp.id.with("sort_popup");
    let open = ui.memory(|m| m.is_popup_open(popup_id));
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let bg = if hovered || open { SURFACE_700() } else { SURFACE_800() };
        let fg = if hovered || open { ZINC_100() } else { ZINC_300() };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(6), bg);
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(6),
            egui::Stroke::new(1.0_f32, SURFACE_700()),
            egui::StrokeKind::Inside,
        );
        let text_pos = egui::pos2(rect.left() + 8.0, rect.center().y - text_galley.size().y / 2.0);
        ui.painter().galley(text_pos, text_galley, fg);
        // Tiny downward caret on the right.
        let cx = rect.right() - 10.0;
        let cy = rect.center().y;
        let caret = egui::Stroke::new(1.3_f32, ZINC_500());
        ui.painter().add(egui::Shape::line(
            vec![egui::pos2(cx - 3.0, cy - 1.5), egui::pos2(cx, cy + 1.5), egui::pos2(cx + 3.0, cy - 1.5)],
            caret,
        ));
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    let tip = if sort_reversed {
        format!("{} (reversed)", active_opt.2)
    } else {
        active_opt.2.to_string()
    };
    if !open {
        resp = resp.on_hover_text(tip);
    }

    let popup_out = show_pane_popup(ui, popup_id, &resp, 224.0, |ui| {
        let mut picked: Option<String> = None;
        let mut close = false;
        let mut hovered_title: Option<&str> = None;
        let inner_w = ui.available_width();
        let row_w = (inner_w - 8.0).max(120.0);
        egui::Frame::default().inner_margin(egui::Margin::symmetric(4, 4)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
            for (mode, label, title) in SORT_OPTIONS {
                if mode == "custom" && !has_custom_order {
                    continue;
                }
                let active = mode == sort_mode;
                let (row_rect, row_resp) = ui.allocate_exact_size(egui::vec2(row_w, 24.0), egui::Sense::click());
                if ui.is_rect_visible(row_rect) {
                    if row_resp.hovered() {
                        ui.painter().rect_filled(row_rect, egui::CornerRadius::same(4), SURFACE_700());
                    }
                    let fg = if active { EMERALD_300() } else { ZINC_200() };
                    let g = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(12.0), fg);
                    ui.painter().galley(egui::pos2(row_rect.left() + 8.0, row_rect.center().y - g.size().y / 2.0), g, fg);
                    if active {
                        let ck = ui.painter().layout_no_wrap("\u{2713}".to_string(), egui::FontId::proportional(11.0), EMERALD_300());
                        ui.painter().galley(egui::pos2(row_rect.right() - 18.0, row_rect.center().y - ck.size().y / 2.0), ck, EMERALD_300());
                    }
                }
                if row_resp.hovered() {
                    hovered_title = Some(title);
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if row_resp.clicked() {
                    picked = Some(mode.to_string());
                    close = true;
                }
            }

            let desc = hovered_title.unwrap_or(active_opt.2);
            ui.add_space(4.0);
            let (div_rect, _) = ui.allocate_exact_size(egui::vec2(row_w, 1.0), egui::Sense::hover());
            ui.painter().hline(div_rect.x_range(), div_rect.center().y, egui::Stroke::new(1.0_f32, SURFACE_700()));
            ui.add_space(4.0);
            egui::Frame::default()
                .inner_margin(egui::Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    let desc_w = (inner_w - 20.0).max(120.0);
                    ui.set_min_width(desc_w);
                    ui.set_max_width(desc_w);
                    ui.set_min_height(44.0);
                    ui.add(
                        egui::Label::new(egui::RichText::new(desc).size(11.0).color(ZINC_400()))
                            .wrap(),
                    );
                });
        });
        (picked, close)
    });
    if let Some(m) = popup_out {
        out = Some(SortControlAction::Mode(m));
    }
    out
}

/// The toolbar's Settings (gear) button and its menu.
pub fn settings_menu(
    ui: &mut egui::Ui,
    pulse: &PulseSettingsView,
    busy: bool,
    local: &LocalSettings<'_>,
) -> Option<SettingsAction> {
    let sense = if busy { egui::Sense::hover() } else { egui::Sense::click() };
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(30.0, 28.0), sense);
    // Derive popup ID from the trigger widget so each menu instance stays independent.
    let popup_id = resp.id.with("popup");
    let open = ui.memory(|m| m.is_popup_open(popup_id));

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered() && !busy;
        let bg = if hovered || open { SURFACE_700() } else { SURFACE_800() };
        let fg = if busy {
            ZINC_500().gamma_multiply(0.4)
        } else if hovered || open {
            ZINC_100()
        } else {
            ZINC_300()
        };
        let border = if busy { SURFACE_700().gamma_multiply(0.4) } else { SURFACE_700() };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(6), bg);
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(6),
            egui::Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
        crate::theme::draw_settings_icon(ui.painter(), egui::Rect::from_center_size(rect.center(), egui::vec2(14.0, 14.0)), fg, bg);
    }

    if resp.hovered() && !busy {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() && !busy {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    if !open {
        resp = resp.on_hover_text("Settings: theme, refresh, graph view and alerts");
    }

    let settings = &pulse.settings;
    let alerts = &settings.alerts;
    let state_id = popup_id.with("state");
    if resp.clicked() && !busy {
        ui.data_mut(|d| d.remove::<PaneState>(state_id));
    }
    let mut st: PaneState = ui.data(|d| d.get_temp(state_id)).unwrap_or_default();

    // Picks apply at once and keep the pane open, like the card's ☰.
    let out = show_pane_popup(ui, popup_id, &resp, PANE_WIDTH, |ui| {
        let mut cmd: Option<Command> = None;
        let mut action: Option<SettingsAction> = None;
        let mut close = false;
        egui::Frame::default().inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            // Reload on top; then the lists, most used first; every checkbox
            // together; servers and remote access open dialogs, last.
            ui.add_space(4.0);
            if small_button(ui, "\u{21bb} Reload data", "Reload quota state from the daemon \u{2014} use a card's menu \u{2192} Refresh to re-poll a provider") {
                action = Some(SettingsAction::Reload);
            }

            // This window's own settings first (saved on this device, any
            // link may change them), then the server's (shared by every
            // device; greyed out under a read-only link).
            section_divider(ui, "THIS DEVICE");
            if let Some(t) = theme_row(ui, local.theme) {
                action = Some(SettingsAction::Theme(t));
            }
            if let Some(s) = card_style_row(ui, local.card_style) {
                action = Some(SettingsAction::CardStyle(s));
            }
            let view_fmt = |v: i64| format_pulse_view(v);
            if let Some(Some(v)) = choice_field(ui, &mut st, 1, "Graph view", "", &PULSE_VIEW_OPTIONS, &view_fmt, Some(settings.view_seconds), false) {
                action = Some(SettingsAction::GraphView(v));
            }
            ui.add_space(4.0);
            let on_top = local.on_top != "off";
            if pane_check(ui, "Always on top", on_top, false, "Keep the window above other windows") {
                action = Some(SettingsAction::OnTop(if on_top { "off" } else { "always" }.to_string()));
            }
            if pane_check(ui, "Hide unavailable cards", local.hide_unavailable, false,
                "Leave out cards with no usable window at all (otherwise they sit at the bottom, greyed out)") {
                action = Some(SettingsAction::HideUnavailable(!local.hide_unavailable));
            }

            section_divider(ui, &format!("SERVER \u{00b7} {}", local.server_name.to_uppercase()));
            let note = if local.read_only { READ_ONLY_NOTE } else { "Shared by every device that uses this server." };
            ui.label(egui::RichText::new(note).size(10.0).color(if local.read_only { AMBER_200() } else { ZINC_500() }));
            let busy = busy || local.read_only;
            let refresh_fmt = |v: i64| format_pulse_refresh(v);
            if let Some(Some(v)) = choice_field(ui, &mut st, 0, "Refresh rate", "", &PULSE_REFRESH_OPTIONS, &refresh_fmt, Some(settings.refresh_seconds), busy) {
                cmd = Some(Command::PutSettings(json!({ "refresh_seconds": v })));
            }
            let pct_fmt = |v: i64| format!("{v}%");
            if let Some(Some(v)) = choice_field(ui, &mut st, 2, "Alert at", "", &ALERT_THRESHOLD_OPTIONS, &pct_fmt, Some(alerts.used_pct_threshold), busy) {
                cmd = Some(Command::PutSettings(json!({ "alerts": { "used_pct_threshold": v } })));
            }
            ui.add_space(4.0);
            if pane_check(ui, "Smart quiet (5 min when idle)", settings.smart_quiet, busy,
                "Slow a card to 5-minute checks after 5 minutes without token movement, until movement or a manual Refresh.") {
                cmd = Some(Command::PutSettings(json!({ "smart_quiet": !settings.smart_quiet })));
            }
            if pane_check(ui, "Alerts enabled", alerts.enabled, busy,
                "Compute alerts at all. Off silences notifications; the active set still rides in /api/quota-state and the CLI JSON.") {
                cmd = Some(Command::PutSettings(json!({ "alerts": { "enabled": !alerts.enabled } })));
            }
            if pane_check(ui, "Alert when provider unavailable", alerts.notify_unavailable, busy,
                "Alert when a shown provider has no usable window at all.") {
                cmd = Some(Command::PutSettings(json!({ "alerts": { "notify_unavailable": !alerts.notify_unavailable } })));
            }
            if pane_check(ui, "System notification", alerts.toast, busy,
                "Show a system notification for each new alert, on every connected device.") {
                cmd = Some(Command::PutSettings(json!({ "alerts": { "toast": !alerts.toast } })));
            }

            section_label(ui, "SERVER LOGS");
            let logs = &settings.logs;
            if pane_check(ui, "Keep a log", logs.enabled, busy,
                "Write what the server does to dated log files in its data folder.") {
                cmd = Some(Command::PutSettings(json!({ "logs": { "enabled": !logs.enabled } })));
            }
            let keep_fmt = |v: i64| if v == 1 { "1 file".to_string() } else { format!("{v} files") };
            if let Some(Some(v)) = choice_field(ui, &mut st, 3, "Keep", "", &LOG_KEEP_OPTIONS, &keep_fmt, Some(logs.keep), busy || !logs.enabled) {
                cmd = Some(Command::PutSettings(json!({ "logs": { "keep": v } })));
            }
            let hours_fmt = |v: i64| format_log_hours(v);
            if let Some(Some(v)) = choice_field(ui, &mut st, 4, "Each log", "", &LOG_HOURS_OPTIONS, &hours_fmt, Some(logs.hours), busy || !logs.enabled) {
                cmd = Some(Command::PutSettings(json!({ "logs": { "hours": v } })));
            }

            section_divider(ui, "");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                let servers = if local.servers.len() > 1 { format!("Servers ({})\u{2026}", local.servers.len()) } else { "Servers\u{2026}".to_string() };
                if small_button(ui, &servers, "Add, switch, rename or remove llmquota servers") {
                    action = Some(SettingsAction::OpenServers);
                }
                if local.access.is_some() && small_button(ui, "Remote access\u{2026}", "Let other devices use this computer: LAN, HTTPS, links and keys") {
                    action = Some(SettingsAction::OpenRemoteAccess);
                }
            });
            ui.add_space(6.0);
            for line in &local.footer {
                ui.label(egui::RichText::new(line).size(10.0).color(ZINC_600()));
            }
            close = ok_row(ui);
        });
        (action.or(cmd.map(SettingsAction::Server)), close)
    });
    ui.data_mut(|d| d.insert_temp(state_id, st));
    out
}

/// A thin rule between groups, then the next group's label.
fn section_divider(ui: &mut egui::Ui, text: &str) {
    ui.add_space(8.0);
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, egui::Stroke::new(1.0_f32, SURFACE_700()));
    if text.is_empty() {
        ui.add_space(8.0);
    } else {
        section_label(ui, text);
    }
}

fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(text).size(10.0).color(ZINC_500()));
    ui.add_space(3.0);
}

fn small_button(ui: &mut egui::Ui, text: &str, tip: &str) -> bool {
    ui.add(egui::Button::new(egui::RichText::new(text).size(11.0))).on_hover_text(tip).clicked()
}

/// SERVERS: this computer and every added server; a click switches.
pub fn servers_list(ui: &mut egui::Ui, rows: &[ServerRow]) -> Option<SettingsAction> {
    let mut out = None;
    for row in rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 18.0), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.5, row.dot);
            let text = egui::RichText::new(&row.alias).size(12.5).color(if row.active { ZINC_100() } else { ZINC_300() });
            let resp = ui.selectable_label(row.active, text).on_hover_text(if row.address.is_empty() { "This computer's llmquota".to_string() } else { row.address.clone() });
            if resp.clicked() && !row.active {
                out = Some(SettingsAction::SwitchServer(row.id.clone()));
            }
            if !row.badge.is_empty() {
                ui.label(egui::RichText::new(row.badge).size(10.0).color(if row.badge == "Admin" { palette::rgb(0xF5, 0x9E, 0x0B) } else { ZINC_500() }));
            }
            if !row.id.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.menu_button(egui::RichText::new("\u{2026}").size(12.0), |ui| {
                        if ui.button("Edit alias or link\u{2026}").clicked() {
                            out = Some(SettingsAction::EditServer(row.id.clone()));
                            ui.close_menu();
                        }
                        if ui.button("Copy link").clicked() {
                            out = Some(SettingsAction::CopyServerLink(row.id.clone()));
                            ui.close_menu();
                        }
                        if ui.button("Remove\u{2026}").clicked() {
                            out = Some(SettingsAction::RemoveServer(row.id.clone()));
                            ui.close_menu();
                        }
                    });
                });
            }
        });
    }
    ui.add_space(3.0);
    if small_button(ui, "Add server\u{2026}", "Add another llmquota server from the link it gives you") {
        out = Some(SettingsAction::AddServer);
    }
    out
}

/// REMOTE ACCESS (this computer only): the LAN switch, both links, both resets.
pub fn remote_access_body(ui: &mut egui::Ui, access: &serde_json::Value, show: bool) -> Option<SettingsAction> {
    let mut out = None;
    ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);
    let caption = |ui: &mut egui::Ui, text: &str| {
        ui.add_space(10.0);
        ui.label(egui::RichText::new(text).size(10.0).color(ZINC_500()));
        ui.add_space(4.0);
    };
    let note = |ui: &mut egui::Ui, text: &str, color: egui::Color32| {
        ui.add(egui::Label::new(egui::RichText::new(text).size(10.5).color(color)).wrap());
    };

    caption(ui, "CONNECTIONS");
    let lan = access["lan"].as_bool().unwrap_or(false);
    if pane_check(ui, "Allow LAN connections", lan, false, "Let other devices on your network use this computer's links") {
        out = Some(SettingsAction::SetLan(!lan));
    }
    let tls = access["tls"].as_bool().unwrap_or(false);
    if pane_check(ui, "Use HTTPS", tls, false, "Encrypt other devices' connections. This computer stays on plain HTTP; the links change, the keys don't") {
        out = Some(SettingsAction::SetTls(!tls));
    }
    if !lan {
        note(ui, "Other devices can't connect until LAN connections are on.", ZINC_500());
    }

    for (role, label, what) in [("read", "Read-only link", "Sees quotas, changes nothing."), ("admin", "Admin link", "Can also change settings.")] {
        caption(ui, &label.to_uppercase());
        note(ui, what, ZINC_400());
        ui.add_space(4.0);
        let link = access[role]["links"][0].as_str().unwrap_or("");
        // The link in a box: hidden behind its address until Show.
        let shown = if link.is_empty() {
            "No network address found".to_string()
        } else if show {
            link.to_string()
        } else {
            let addr = link.split("/#").next().unwrap_or(link);
            format!("{addr}/#key=\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}")
        };
        egui::Frame::default()
            .fill(SURFACE_850())
            .stroke(egui::Stroke::new(1.0_f32, SURFACE_600()))
            .corner_radius(egui::CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let text = egui::RichText::new(shown).size(10.5).monospace().color(if link.is_empty() { ZINC_500() } else { ZINC_300() });
                ui.add(if show { egui::Label::new(text).wrap() } else { egui::Label::new(text).truncate() });
            });
        ui.add_space(5.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
            if !link.is_empty() {
                if small_button(ui, "Copy link", "Copy the link to paste into another device") {
                    out = Some(SettingsAction::CopyText(link.to_string()));
                }
                if small_button(ui, if show { "Hide links" } else { "Show links" }, "Show or hide the full links, keys included") {
                    out = Some(SettingsAction::ToggleShowLinks);
                }
            }
            let env = access[role]["env"].as_bool().unwrap_or(false);
            let tip = if env { "Set by the environment on this computer, so it can't be reset here" } else { "Make a new key: devices using the old link are disconnected" };
            let reset = egui::Button::new(egui::RichText::new("Reset key\u{2026}").size(11.0).color(palette::rgb(0xF8, 0x71, 0x71)));
            if ui.add_enabled(!env, reset).on_hover_text(tip).clicked() {
                out = Some(SettingsAction::ResetKey(role.to_string()));
            }
        });
        if role == "admin" {
            ui.add_space(6.0);
            note(ui, ADMIN_WARNING, palette::rgb(0xF5, 0x9E, 0x0B));
        }
    }
    out
}

/// The theme row: its icon, then System, Light and Dark as icon buttons.
fn theme_row(ui: &mut egui::Ui, current: &str) -> Option<String> {
    let mut pick = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (r, resp) = ui.allocate_exact_size(egui::vec2(22.0, 26.0), egui::Sense::hover());
        crate::theme::draw_theme_icon(ui.painter(), egui::Rect::from_center_size(r.center(), egui::vec2(14.0, 14.0)), ZINC_400());
        resp.on_hover_text("Theme");
        type IconFn = fn(&egui::Painter, egui::Rect, egui::Color32);
        let opts: [(&str, &str, IconFn); 3] = [
            ("system", "System: follow the computer's light or dark setting", crate::theme::draw_monitor_icon),
            ("light", "Light", crate::theme::draw_sun_icon),
            ("dark", "Dark", crate::theme::draw_moon_icon),
        ];
        for (value, tip, icon) in opts {
            let active = current == value;
            let (r, resp) = ui.allocate_exact_size(egui::vec2(34.0, 26.0), egui::Sense::click());
            let hovered = resp.hovered();
            let bg = if active { palette::rgba(0x10, 0xB9, 0x81, 40) } else if hovered { SURFACE_700() } else { SURFACE_850() };
            let border = if active { palette::rgba(0x34, 0xD3, 0x99, 150) } else { SURFACE_600() };
            ui.painter().rect_filled(r, egui::CornerRadius::same(5), bg);
            ui.painter().rect_stroke(r, egui::CornerRadius::same(5), egui::Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
            let fg = if active { EMERALD_300() } else if hovered { ZINC_100() } else { ZINC_400() };
            icon(ui.painter(), egui::Rect::from_center_size(r.center(), egui::vec2(14.0, 14.0)), fg);
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.on_hover_text(tip).clicked() && !active {
                pick = Some(value.to_string());
            }
        }
    });
    pick
}

/// "Card style  [Bars][Dials]": how the full cards show each window.
fn card_style_row(ui: &mut egui::Ui, current: &str) -> Option<String> {
    let mut pick = None;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        field_label(ui, "Card style");
        let opts = [
            ("bars", "Bars", "Each window as a bar with % used, on the full cards"),
            ("dials", "Dials", "Each window as a dial with % used, on the full cards"),
        ];
        for (value, label, tip) in opts {
            let active = current == value || (value == "bars" && current != "dials");
            let (r, resp) = ui.allocate_exact_size(egui::vec2(52.0, 24.0), egui::Sense::click());
            let hovered = resp.hovered();
            let bg = if active { palette::rgba(0x10, 0xB9, 0x81, 40) } else if hovered { SURFACE_700() } else { SURFACE_850() };
            let border = if active { palette::rgba(0x34, 0xD3, 0x99, 150) } else { SURFACE_600() };
            ui.painter().rect_filled(r, egui::CornerRadius::same(5), bg);
            ui.painter().rect_stroke(r, egui::CornerRadius::same(5), egui::Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
            let fg = if active { EMERALD_300() } else if hovered { ZINC_100() } else { ZINC_400() };
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(12.0), fg);
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.on_hover_text(tip).clicked() && !active {
                pick = Some(value.to_string());
            }
        }
    });
    pick
}

/// The pane's OK: changes are already saved, so it only closes the pane.
fn ok_button(ui: &mut egui::Ui) -> bool {
    ui.add(egui::Button::new(egui::RichText::new("OK").size(12.0).color(ZINC_100())).fill(palette::rgba(0x10, 0xB9, 0x81, 60)).min_size(egui::vec2(52.0, 22.0)))
        .on_hover_text("Close (changes are saved as you make them)")
        .clicked()
}

/// A row with OK on the right, at the bottom of a pane.
pub fn ok_row(ui: &mut egui::Ui) -> bool {
    ui.add_space(6.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), ok_button).inner
}

/// A checkbox row in a pane.
fn pane_check(ui: &mut egui::Ui, label: &str, on: bool, busy: bool, tip: &str) -> bool {
    let mut v = on;
    let r = ui
        .scope(|ui| {
            let w = &mut ui.visuals_mut().widgets;
            for (st, fill) in [(&mut w.inactive, SURFACE_850()), (&mut w.hovered, SURFACE_700()), (&mut w.active, SURFACE_700())] {
                st.bg_fill = fill;
                st.weak_bg_fill = fill;
                st.bg_stroke = egui::Stroke::new(1.0_f32, SURFACE_600());
                st.fg_stroke = egui::Stroke::new(1.6_f32, EMERALD_300());
            }
            ui.add_enabled(!busy, egui::Checkbox::new(&mut v, egui::RichText::new(label).size(12.0).color(ZINC_100())))
        })
        .inner;
    ui.add_space(2.0);
    r.on_hover_text(tip).clicked() && v != on
}

/// Width of a field's label, left of its list or box.
const LABEL_W: f32 = 92.0;

/// A field's label beside its list: "Refresh rate   [1 min  v]".
fn labeled_list_button(ui: &mut egui::Ui, title: &str, shown: &str, open: bool, busy: bool) -> egui::Response {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        field_label(ui, title);
        list_button(ui, shown, open, busy)
    })
    .inner
}

/// The label column of a field row.
fn field_label(ui: &mut egui::Ui, title: &str) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(LABEL_W, 24.0), egui::Sense::hover());
    ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(12.0), ZINC_300());
}

/// The closed list: the current choice and a down (or up) arrow.
fn list_button(ui: &mut egui::Ui, shown: &str, open: bool, busy: bool) -> egui::Response {
    let sense = if busy { egui::Sense::hover() } else { egui::Sense::click() };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.0), sense);
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered() && !busy;
        ui.painter().rect_filled(rect, egui::CornerRadius::same(4), if hovered || open { SURFACE_700() } else { SURFACE_850() });
        ui.painter().rect_stroke(rect, egui::CornerRadius::same(4), egui::Stroke::new(1.0_f32, SURFACE_600()), egui::StrokeKind::Inside);
        let fg = if busy { ZINC_300().gamma_multiply(0.5) } else { ZINC_100() };
        ui.painter().text(rect.left_center() + egui::vec2(8.0, 0.0), egui::Align2::LEFT_CENTER, shown, egui::FontId::proportional(12.0), fg);
        let cx = rect.right() - 12.0;
        let cy = rect.center().y;
        let pts = if open {
            vec![egui::pos2(cx - 4.0, cy + 2.0), egui::pos2(cx + 4.0, cy + 2.0), egui::pos2(cx, cy - 2.5)]
        } else {
            vec![egui::pos2(cx - 4.0, cy - 2.0), egui::pos2(cx + 4.0, cy - 2.0), egui::pos2(cx, cy + 2.5)]
        };
        ui.painter().add(egui::Shape::convex_polygon(pts, ZINC_400(), egui::Stroke::NONE));
    }
    if resp.hovered() && !busy {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Per-pane state kept between frames while the pane is open.
#[derive(Clone, Default)]
struct PaneState {
    /// Which list is dropped down (0 refresh, 1 graph view, 2 alert).
    open_list: Option<usize>,
    /// The alias box's text (None until the pane first draws).
    alias: Option<String>,
    /// Custom boxes: shown, and their text.
    custom_open: [bool; 5],
    custom_text: [String; 5],
    /// A custom box that was just opened and takes the keyboard.
    focus_custom: Option<usize>,
}

/// A typed value's limits, in the unit the box shows.
struct CustomSpec {
    unit: &'static str,
    min: i64,
    max: i64,
    /// Stored value (seconds or percent) per shown unit.
    per_unit: i64,
}

const CUSTOM_SPECS: [CustomSpec; 5] = [
    CustomSpec { unit: "seconds", min: PULSE_REFRESH_MIN, max: PULSE_REFRESH_MAX, per_unit: 1 },
    CustomSpec { unit: "minutes", min: PULSE_VIEW_MIN / 60, max: PULSE_VIEW_MAX / 60, per_unit: 60 },
    CustomSpec { unit: "% used", min: 1, max: 100, per_unit: 1 },
    CustomSpec { unit: "files", min: LOG_KEEP_MIN, max: LOG_KEEP_MAX, per_unit: 1 },
    CustomSpec { unit: "hours", min: LOG_HOURS_MIN, max: LOG_HOURS_MAX, per_unit: 1 },
];

/// The value a custom box holds, if it is a whole number within its limits.
fn parse_custom(text: &str, spec: &CustomSpec) -> Option<i64> {
    let v: i64 = text.trim().parse().ok()?;
    (spec.min..=spec.max).contains(&v).then_some(v * spec.per_unit)
}

/// One drop-down field: a button with the current choice that opens a list
/// of Default, the presets and Custom inside the pane (no nested popup, which
/// would close the pane). Returns `Some(choice)` when the user picks one.
#[allow(clippy::too_many_arguments)]
fn choice_field(
    ui: &mut egui::Ui,
    st: &mut PaneState,
    idx: usize,
    title: &str,
    default_label: &str,
    presets: &[i64],
    format: &dyn Fn(i64) -> String,
    current: Option<i64>,
    busy: bool,
) -> Option<Option<i64>> {
    let spec = &CUSTOM_SPECS[idx];
    let is_custom = current.is_some_and(|v| !presets.contains(&v));
    let shown = match current {
        None => default_label.to_string(),
        Some(v) if is_custom => format!("Custom ({})", format(v)),
        Some(v) => format(v),
    };
    let mut pick = None;
    let open = st.open_list == Some(idx);
    let resp = labeled_list_button(ui, title, &shown, open, busy);
    if resp.clicked() && !busy {
        st.open_list = if open { None } else { Some(idx) };
    }
    if st.open_list == Some(idx) {
        egui::Frame::default()
            .fill(SURFACE_800())
            .stroke(egui::Stroke::new(1.0_f32, SURFACE_600()))
            .corner_radius(egui::CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(0, 2))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                if !default_label.is_empty() && menu_option(ui, default_label, current.is_none(), true, busy, None) {
                    pick = Some(None);
                }
                for &p in presets {
                    if menu_option(ui, &format(p), current == Some(p), true, busy, None) {
                        pick = Some(Some(p));
                    }
                }
                if menu_option(ui, "Custom…", is_custom, true, busy, None) {
                    st.custom_open[idx] = true;
                    st.focus_custom = Some(idx);
                    st.custom_text[idx] = current.map(|v| (v / spec.per_unit).to_string()).unwrap_or_default();
                    st.open_list = None;
                }
            });
        if pick.is_some() {
            st.open_list = None;
            st.custom_open[idx] = false;
        }
    }
    if st.custom_open[idx] {
        // A small pop-up under the list, saying which values are valid: the
        // pane keeps its size, and the list shows "Custom (value)" after.
        let mut close = false;
        let area = egui::Area::new(ui.id().with(("lq_custom", idx)))
            .order(egui::Order::Tooltip)
            .fixed_pos(resp.rect.left_bottom() + egui::vec2(0.0, 4.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::default()
                    .fill(SURFACE_800())
                    .stroke(egui::Stroke::new(1.0_f32, SURFACE_600()))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(10))
                    .shadow(ui.style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.set_width(resp.rect.width().max(200.0) - 20.0);
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                        ui.label(egui::RichText::new(format!("Custom {}", title.to_lowercase())).size(12.5).color(ZINC_100()));
                        ui.label(egui::RichText::new(format!("A whole number of {}, {} to {}.", spec.unit, spec.min, spec.max)).size(11.0).color(ZINC_400()));
                        let ok = parse_custom(&st.custom_text[idx], spec).is_some();
                        let red = !ok && !st.custom_text[idx].is_empty();
                        let mut set = false;
                        ui.horizontal(|ui| {
                            let edit = egui::TextEdit::singleline(&mut st.custom_text[idx])
                                .desired_width(70.0)
                                .font(egui::FontId::proportional(12.0))
                                .text_color(if red { palette::rgb(0xF8, 0x71, 0x71) } else { ZINC_100() });
                            let r = ui.add_enabled(!busy, edit);
                            if st.focus_custom == Some(idx) {
                                r.request_focus();
                                st.focus_custom = None;
                            }
                            set |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            ui.label(egui::RichText::new(spec.unit).size(11.0).color(ZINC_500()));
                        });
                        ui.horizontal(|ui| {
                            close |= ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
                            set |= ui.add_enabled(ok && !busy, egui::Button::new("Set")).clicked();
                        });
                        if set {
                            if let Some(v) = parse_custom(&st.custom_text[idx], spec) {
                                if Some(v) != current {
                                    pick = Some(Some(v));
                                }
                                close = true;
                            }
                        }
                    });
            });
        // The pane stays open for clicks and Escape in this pop-up.
        let rect = area.response.rect;
        // (The id first: the context is locked inside data_mut.)
        let custom_id = egui::Id::new("lq_custom_popup").with(ui.ctx().viewport_id());
        ui.ctx().data_mut(|d| d.insert_temp(custom_id, rect));
        if close {
            st.custom_open[idx] = false;
        }
    }
    pick
}

/// The card's ☰ pane: the account's name, drop-down lists for refresh rate,
/// graph view and alert threshold (each with Default, presets and Custom),
/// and the card actions. Picks apply at once and leave the pane open.
/// Graph view is this window's; the rest is the server's and is greyed out
/// under a read-only link.
pub fn card_menu(
    ui: &mut egui::Ui,
    provider: &str,
    account: Option<&str>,
    card: Option<&CardSpec>,
    pulse: &PulseSettingsView,
    busy: bool,
    read_only: bool,
) -> Option<CardMenuAction> {
    let sense = if busy { egui::Sense::hover() } else { egui::Sense::click() };
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(24.0, 22.0), sense);
    // Salting by widget ID keeps multi-account cards (same provider) from sharing one popup.
    let popup_id = resp.id.with("popup");
    let state_id = popup_id.with("state");
    let open = ui.memory(|m| m.is_popup_open(popup_id));

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered() && !busy;
        let bg = if hovered || open { SURFACE_700() } else { egui::Color32::TRANSPARENT };
        let fg = if busy {
            ZINC_500().gamma_multiply(0.4)
        } else if hovered || open {
            ZINC_200()
        } else {
            ZINC_500()
        };
        let border = if busy { SURFACE_700().gamma_multiply(0.4) } else { SURFACE_700() };
        ui.painter().rect_filled(rect, egui::CornerRadius::same(4), bg);
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(4),
            egui::Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            if busy { "…" } else { "☰" },
            egui::FontId::proportional(14.0),
            fg,
        );
    }

    if resp.hovered() && !busy {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() && !busy {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
        ui.data_mut(|d| d.remove::<PaneState>(state_id));
    }
    if !open {
        resp = resp.on_hover_text("Card options");
    }

    let (global_refresh, override_refresh, effective_refresh, quiet) =
        card_refresh_state(provider, pulse);
    let global_view = pulse.settings.view_seconds;
    let override_view = pulse.settings.card_views.get(provider).copied().flatten();
    let global_threshold = pulse.settings.alerts.used_pct_threshold;
    let override_threshold = pulse.settings.alerts.cards.get(provider).copied().flatten();
    let alias_now = pulse.settings.alias(provider, account).unwrap_or("").to_string();
    let placeholder = account.unwrap_or(card.map(|c| c.label.as_str()).unwrap_or(provider)).to_string();

    let mut st: PaneState = ui.data(|d| d.get_temp(state_id)).unwrap_or_default();
    let out = show_pane_popup(ui, popup_id, &resp, PANE_WIDTH, |ui| {
        let mut cmd: Option<Command> = None;
        let mut view: Option<Option<i64>> = None;
        let mut close = false;
        let server_busy = busy || read_only;
        egui::Frame::default().inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            let text = st.alias.get_or_insert_with(|| alias_now.clone());
            ui.add_space(4.0);
            let r = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    field_label(ui, "Name");
                    ui.add_enabled(
                        !server_busy,
                        egui::TextEdit::singleline(text)
                            .char_limit(40)
                            .hint_text(placeholder.as_str())
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(8, 4))
                            .font(egui::FontId::proportional(12.0)),
                    )
                })
                .inner;
            let r = r.on_hover_text("A short name shown in place of the account, like Work or Personal");
            if r.lost_focus() {
                let next = text.trim().to_string();
                if next != alias_now {
                    let value = if next.is_empty() { Value::Null } else { json!(next) };
                    cmd = Some(Command::PutSettings(json!({ "account_aliases": { provider: { account.unwrap_or(""): value } } })));
                }
            }

            let refresh_fmt = |v: i64| format_pulse_refresh(v);
            if let Some(v) = choice_field(
                ui,
                &mut st,
                0,
                "Refresh rate",
                &format!("Default ({})", format_pulse_refresh(global_refresh)),
                &PULSE_REFRESH_OPTIONS,
                &refresh_fmt,
                override_refresh,
                server_busy,
            ) {
                cmd = Some(Command::PutSettings(card_refresh_patch(provider, v)));
            }
            if quiet {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.add_space(LABEL_W + 8.0);
                    ui.label(
                        egui::RichText::new(format!("Quiet: every {} for now", format_pulse_refresh(effective_refresh)))
                            .size(10.0)
                            .color(ZINC_500()),
                    );
                });
            }
            let view_fmt = |v: i64| format_pulse_view(v);
            if let Some(v) = choice_field(
                ui,
                &mut st,
                1,
                "Graph view",
                &format!("Default ({})", format_pulse_view(global_view)),
                &PULSE_VIEW_OPTIONS,
                &view_fmt,
                override_view,
                false,
            ) {
                view = Some(v);
            }
            let pct_fmt = |v: i64| format!("{v}%");
            if let Some(v) = choice_field(
                ui,
                &mut st,
                2,
                "Alert at",
                &format!("Default ({global_threshold}%)"),
                &ALERT_THRESHOLD_OPTIONS,
                &pct_fmt,
                override_threshold,
                server_busy,
            ) {
                cmd = Some(Command::PutSettings(card_alert_patch(provider, v)));
            }

            if read_only {
                ui.add_space(6.0);
                ui.label(egui::RichText::new("Read-only link: only Graph view, which is this device's, can change here.").size(10.0).color(AMBER_200()));
            }
            ui.add_space(8.0);
            menu_divider(ui);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let button = |ui: &mut egui::Ui, label: &str, enabled: bool| {
                    ui.add_enabled(enabled && !server_busy, egui::Button::new(egui::RichText::new(label).size(11.0)))
                };
                if button(ui, "↻ Refresh", true).on_hover_text("Re-scrape this provider now").clicked() {
                    cmd = Some(Command::RefreshCard(provider.to_string()));
                    close = true;
                }
                let hide_body = card.and_then(|c| build_card_shown_body(provider, c, false));
                let hide_tip = if hide_body.is_some() {
                    "Hide this card from the dashboard (re-enable in the Cards tab)"
                } else {
                    "No valid card spec available to hide"
                };
                if button(ui, "Hide", hide_body.is_some()).on_hover_text(hide_tip).clicked() {
                    if let Some(body) = hide_body {
                        cmd = Some(Command::SetCardShown { card_id: provider.to_string(), body });
                        close = true;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ok_button(ui) {
                        close = true;
                    }
                });
            });
        });
        (cmd.map(CardMenuAction::Server).or(view.map(CardMenuAction::View)), close)
    });
    if ui.memory(|m| m.is_popup_open(popup_id)) {
        ui.data_mut(|d| d.insert_temp(state_id, st));
    }
    out
}

/// `show_menu_popup` for a pane: picks don't close it, only `close`, Escape
/// or a click outside it (with a list or a box inside it open, a click on the
/// pane itself stays inside).
fn grow_id(vp: egui::ViewportId) -> egui::Id {
    egui::Id::new("lq_popups_grow").with(vp)
}

fn bottom_id(vp: egui::ViewportId) -> egui::Id {
    egui::Id::new("lq_pane_bottom").with(vp)
}

/// Call at the start of a viewport's frame. With `grow`, panes open downward
/// at full height and the window grows to fit them (the small list, the hover
/// card's own window); `pane_bottom` then says how far they reach.
pub fn begin_viewport_frame(ctx: &egui::Context, grow: bool) {
    let vp = ctx.viewport_id();
    let tip_w = (ctx.screen_rect().width() - 24.0).clamp(160.0, 280.0);
    ctx.style_mut(|s| s.spacing.tooltip_width = tip_w);
    ctx.data_mut(|d| {
        d.insert_temp(grow_id(vp), grow);
        d.insert_temp(bottom_id(vp), 0.0_f32);
    });
}

/// A dialog over the window, under its toolbar (not centred, so the small
/// list grows to fit it rather than cutting it off).
pub fn show_dialog<R>(ctx: &egui::Context, title: &str, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let resp = egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, [0.0, 40.0])
        .default_width(width)
        .show(ctx, |ui| {
            let w = width.min(ctx.screen_rect().width() - 40.0).max(160.0);
            ui.set_min_width(w);
            ui.set_max_width(w);
            add(ui)
        })?;
    let vp = ctx.viewport_id();
    let bottom = resp.response.rect.bottom();
    ctx.data_mut(|d| {
        let b: f32 = d.get_temp(bottom_id(vp)).unwrap_or(0.0);
        d.insert_temp(bottom_id(vp), b.max(bottom));
    });
    resp.inner
}

/// How far down open panes reach in a viewport (0 when none is open).
pub fn pane_bottom(ctx: &egui::Context, vp: egui::ViewportId) -> f32 {
    ctx.data(|d| d.get_temp(bottom_id(vp))).unwrap_or(0.0)
}

fn show_pane_popup<T>(
    ui: &mut egui::Ui,
    popup_id: egui::Id,
    trigger_resp: &egui::Response,
    width: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> (Option<T>, bool),
) -> Option<T> {
    if !ui.memory(|m| m.is_popup_open(popup_id)) {
        return None;
    }
    let screen_rect = ui.ctx().screen_rect();
    // Transparent backdrop below the popup (Order::Middle < Foreground) so all
    // mouse-over and click events for the rest of the app are swallowed while
    // this list box / pane popup is open.
    let backdrop_resp = egui::Area::new(popup_id.with("backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen_rect.min)
        .constrain(false)
        .interactable(true)
        .show(ui.ctx(), |ui| {
            ui.allocate_exact_size(screen_rect.size(), egui::Sense::click_and_drag()).1
        })
        .inner;
    let height_id = popup_id.with("height");
    let prev_height = ui.ctx().data_mut(|d| d.get_temp::<f32>(height_id));
    let vp = ui.ctx().viewport_id();
    let grow = ui.ctx().data(|d| d.get_temp::<bool>(grow_id(vp))).unwrap_or(false);
    let mut placement = compute_popup_placement(trigger_resp.rect, screen_rect, prev_height);
    if grow {
        placement.open_up = false;
        placement.pos.y = trigger_resp.rect.bottom() + TRIGGER_GAP;
    } else if !placement.open_up {
        // Opening a list makes the pane taller: keep it on screen.
        let bottom = placement.pos.y + prev_height.unwrap_or(0.0);
        if bottom > screen_rect.bottom() - VIEWPORT_MARGIN {
            placement.pos.y = (screen_rect.bottom() - VIEWPORT_MARGIN - prev_height.unwrap_or(0.0)).max(screen_rect.top() + VIEWPORT_MARGIN);
        }
    }
    let min_x = screen_rect.left() + VIEWPORT_MARGIN;
    let w = width.min((screen_rect.width() - VIEWPORT_MARGIN * 2.0).max(1.0));
    placement.pos.x = (trigger_resp.rect.right() - w).clamp(min_x, (screen_rect.right() - w - VIEWPORT_MARGIN).max(min_x));

    let mut out: (Option<T>, bool) = (None, false);
    let area_resp = egui::Area::new(popup_id)
        .order(egui::Order::Foreground)
        .fixed_pos(placement.pos)
        .interactable(true)
        .show(ui.ctx(), |ui| {
            egui::Frame::default()
                .fill(SURFACE_800())
                .stroke(egui::Stroke::new(1.0_f32, SURFACE_600()))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(0, 4))
                .shadow(ui.style().visuals.popup_shadow)
                .show(ui, |ui| {
                    ui.set_min_width(w);
                    ui.set_max_width(w);
                    // No scroll area: the pane is short, and a scroll area
                    // kept the height it had before a list was opened.
                    out = add_contents(ui);
                });
        });

    if grow {
        let bottom = area_resp.response.rect.bottom();
        ui.ctx().data_mut(|d| {
            let b = d.get_temp_mut_or(bottom_id(vp), 0.0_f32);
            *b = b.max(bottom);
        });
    }
    let actual_height = area_resp.response.rect.height();
    if actual_height > 0.0 {
        ui.ctx().data_mut(|d| d.insert_temp(height_id, actual_height));
        if prev_height.is_none_or(|h| (h - actual_height).abs() > 0.5) {
            ui.ctx().request_repaint();
        }
    }

    // A Custom… pop-up drawn this frame belongs to the pane.
    let custom_id = egui::Id::new("lq_custom_popup").with(vp);
    let custom: Option<egui::Rect> = ui.ctx().data_mut(|d| {
        let r = d.get_temp::<egui::Rect>(custom_id);
        d.remove::<egui::Rect>(custom_id);
        r
    });
    let esc_pressed = custom.is_none() && ui.input(|i| i.key_pressed(egui::Key::Escape));
    let clicked_outside = !trigger_resp.clicked()
        && (backdrop_resp.clicked()
            || ui.input(|i| {
                i.pointer.any_click()
                    && i.pointer
                        .interact_pos()
                        .or_else(|| i.pointer.latest_pos())
                        .is_some_and(|p| !area_resp.response.rect.contains(p) && !custom.is_some_and(|r| r.contains(p)))
            }));

    let (cmd, close) = out;
    if close || esc_pressed || clicked_outside {
        ui.memory_mut(|m| m.close_popup());
    }
    cmd
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PopupPlacement {
    pos: egui::Pos2,
    width: f32,
    max_scroll_height: f32,
    used_height: f32,
    open_up: bool,
}

fn compute_popup_placement(
    trigger_rect: egui::Rect,
    screen_rect: egui::Rect,
    known_height: Option<f32>,
) -> PopupPlacement {
    let avail_w = (screen_rect.width() - VIEWPORT_MARGIN * 2.0).max(1.0);
    let width = MENU_WIDTH.min(avail_w);
    let min_x = screen_rect.left() + VIEWPORT_MARGIN;
    let max_x = (screen_rect.right() - width - VIEWPORT_MARGIN).max(min_x);
    let x = (trigger_rect.right() - width).clamp(min_x, max_x);

    let min_y = screen_rect.top() + VIEWPORT_MARGIN;
    let max_y = (screen_rect.bottom() - VIEWPORT_MARGIN).max(min_y);
    let viewport_h = (max_y - min_y).max(1.0);

    let below_top = trigger_rect.bottom() + TRIGGER_GAP;
    let above_bottom = trigger_rect.top() - TRIGGER_GAP;
    let space_below = (max_y - below_top).max(0.0);
    let space_above = (above_bottom - min_y).max(0.0);

    let open_up = space_above > space_below;
    let avail_h = if open_up { space_above } else { space_below };
    let max_outer_h = avail_h.min(MENU_MAX_HEIGHT).min(viewport_h).max(1.0);
    let max_scroll_height = (max_outer_h - MENU_FRAME_MARGIN_Y).max(1.0);
    let used_height = known_height.unwrap_or(max_outer_h).min(max_outer_h);

    let max_top = (max_y - used_height).max(min_y);
    let raw_y = if open_up {
        above_bottom - used_height
    } else {
        below_top
    };
    let y = raw_y.clamp(min_y, max_top);

    PopupPlacement {
        pos: egui::pos2(x, y),
        width,
        max_scroll_height,
        used_height,
        open_up,
    }
}


fn row_text_rect(row_rect: egui::Rect, right_pad: f32) -> egui::Rect {
    let left = row_rect.left() + 12.0;
    let right = (row_rect.right() - right_pad).max(left);
    egui::Rect::from_min_max(
        egui::pos2(left, row_rect.top()),
        egui::pos2(right, row_rect.bottom()),
    )
}

fn paint_row_text(
    ui: &egui::Ui,
    row_rect: egui::Rect,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    right_pad: f32,
) {
    let text_rect = row_text_rect(row_rect, right_pad);
    let max_w = text_rect.width();
    if max_w <= 0.0 {
        return;
    }
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::text::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap.max_width = max_w;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = ui.fonts(|f| f.layout_job(job));
    let pos = egui::pos2(text_rect.left(), text_rect.center().y - galley.size().y * 0.5);
    ui.painter()
        .with_clip_rect(text_rect)
        .galley(pos, galley, color);
}

fn menu_option(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    show_check: bool,
    disabled: bool,
    tooltip: Option<&str>,
) -> bool {
    let sense = if disabled { egui::Sense::hover() } else { egui::Sense::click() };
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), sense);
    let hovered = resp.hovered() && !disabled;

    if ui.is_rect_visible(rect) {
        if hovered {
            ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, SURFACE_700());
        }
        let mut fg = if active {
            EMERALD_300()
        } else if hovered {
            ZINC_100()
        } else {
            ZINC_300()
        };
        if disabled {
            fg = fg.gamma_multiply(0.4);
        }
        let font = egui::FontId::proportional(11.0);
        let right_pad = if show_check { TICK_COLUMN_PAD } else { TEXT_RIGHT_PAD };
        paint_row_text(ui, rect, label, font.clone(), fg, right_pad);
        if active && show_check {
            let check_fg = if disabled { EMERALD_300().gamma_multiply(0.4) } else { EMERALD_300() };
            ui.painter().text(
                egui::pos2(rect.right() - TEXT_RIGHT_PAD, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                "✓",
                font,
                check_fg,
            );
        }
    }

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if let Some(tip) = tooltip {
        resp = resp.on_hover_text(tip);
    }
    resp.clicked() && !disabled
}


fn menu_divider(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().hline(
            rect.left()..=rect.right(),
            rect.center().y,
            egui::Stroke::new(1.0_f32, palette::rgba(0x23, 0x27, 0x2E, 153)),
        );
    }
    ui.add_space(4.0);
}


fn card_refresh_state(provider: &str, pulse: &PulseSettingsView) -> (i64, Option<i64>, i64, bool) {
    let global = pulse.settings.refresh_seconds;
    let override_s = pulse.settings.cards.get(provider).copied().flatten();
    let sched = pulse.schedule.get(provider);
    let quiet = sched.map(|s| s.quiet).unwrap_or(false);
    let effective = sched
        .map(|s| s.effective_seconds)
        .filter(|&s| s > 0)
        .unwrap_or_else(|| override_s.unwrap_or(global));
    (global, override_s, effective, quiet)
}

fn card_refresh_patch(provider: &str, seconds: Option<i64>) -> Value {
    json!({ "cards": { provider: seconds } })
}

fn card_alert_patch(provider: &str, threshold: Option<i64>) -> Value {
    json!({ "alerts": { "cards": { provider: threshold } } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use llmquota_egui::model::PulseCardSchedule;

    #[test]
    fn custom_values_respect_each_lists_limits() {
        assert_eq!(parse_custom("45", &CUSTOM_SPECS[0]), Some(45));
        assert_eq!(parse_custom("9", &CUSTOM_SPECS[0]), None);
        assert_eq!(parse_custom("301", &CUSTOM_SPECS[0]), None);
        assert_eq!(parse_custom(" 90 ", &CUSTOM_SPECS[1]), Some(5400));
        assert_eq!(parse_custom("4", &CUSTOM_SPECS[1]), None);
        assert_eq!(parse_custom("1440", &CUSTOM_SPECS[1]), Some(86_400));
        assert_eq!(parse_custom("100", &CUSTOM_SPECS[2]), Some(100));
        assert_eq!(parse_custom("0", &CUSTOM_SPECS[2]), None);
        assert_eq!(parse_custom("7.5", &CUSTOM_SPECS[2]), None);
    }

    #[test]
    fn nested_card_alert_and_per_card_patches_match_api_shape() {
        assert_eq!(
            card_alert_patch("claude", Some(75)),
            json!({ "alerts": { "cards": { "claude": 75 } } })
        );
        assert_eq!(
            card_alert_patch("claude", None),
            json!({ "alerts": { "cards": { "claude": null } } })
        );
        assert_eq!(
            card_refresh_patch("openai", Some(60)),
            json!({ "cards": { "openai": 60 } })
        );
        assert_eq!(
            card_refresh_patch("openai", None),
            json!({ "cards": { "openai": null } })
        );
    }

    #[test]
    fn card_refresh_state_handles_override_null_and_quiet_schedule() {
        let mut pulse = PulseSettingsView::default();
        pulse.settings.refresh_seconds = 20;
        pulse.settings.cards.insert("claude".into(), Some(45));
        pulse.settings.cards.insert("openai".into(), None);
        pulse.schedule.insert(
            "claude".into(),
            PulseCardSchedule {
                configured_seconds: 45,
                effective_seconds: 300,
                quiet: true,
            },
        );

        assert_eq!(card_refresh_state("claude", &pulse), (20, Some(45), 300, true));
        assert_eq!(card_refresh_state("openai", &pulse), (20, None, 20, false));
        assert_eq!(card_refresh_state("missing", &pulse), (20, None, 20, false));
    }

    #[test]
    fn build_card_shown_body_preserves_full_valid_card_spec() {
        let card: CardSpec = serde_json::from_str(
            r#"{
              "id": "claude",
              "label": "Claude",
              "company": "Anthropic",
              "url": "https://claude.ai/settings/usage",
              "website": "https://anthropic.com",
              "palette": "orange",
              "order": 10,
              "aliases": ["sonnet", "opus"],
              "shown": true,
              "enabled": true,
              "billing": { "cycle": "monthly", "date": "2026-01-15", "note": "Max" },
              "windows": [
                { "id": "c-5h", "label": "5h session", "kind": "five_hour", "tier": "rolling_window", "hours": 5, "display": "percent" },
                { "id": "c-extra", "label": "Extra", "display": "" }
              ],
              "usage": { "logs": "claude", "catalog": "observed" },
              "agent": { "harness": "claude-code", "serves": ["claude-sonnet"] },
              "notes": "Primary subscription"
            }"#,
        )
        .expect("card fixture parses");

        let body = build_card_shown_body("claude", &card, false).expect("builds body");
        assert_eq!(body["id"], "claude");
        assert_eq!(body["label"], "Claude");
        assert_eq!(body["company"], "Anthropic");
        assert_eq!(body["shown"], false);
        assert!(body.get("enabled").is_none());
        assert_eq!(body["palette"], "orange");
        assert_eq!(body["order"], 10);
        assert_eq!(body["aliases"], json!(["sonnet", "opus"]));
        assert_eq!(body["billing"]["cycle"], "monthly");
        assert_eq!(body["billing"]["date"], "2026-01-15");
        assert_eq!(body["billing"]["note"], "Max");
        assert_eq!(body["windows"][0]["kind"], "five_hour");
        assert_eq!(body["windows"][1]["kind"], "other");
        assert_eq!(body["windows"][1]["display"], "percent");
        assert_eq!(body["usage"]["logs"], "claude");
        assert_eq!(body["agent"]["harness"], "claude-code");
        assert_eq!(body["notes"], "Primary subscription");

        let mut blank_palette: CardSpec = serde_json::from_str(r#"{"id":"x","label":"X"}"#).unwrap();
        let sanitized = build_card_shown_body("x", &blank_palette, false).unwrap();
        assert_eq!(sanitized["palette"], "zinc");

        blank_palette.label.clear();
        assert_eq!(build_card_shown_body("x", &blank_palette, false), None);
    }

    #[test]
    fn popup_placement_right_anchors_flips_up_and_clamps_to_viewport() {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1360.0, 900.0));

        // Top-right trigger opens downwards and aligns right edges.
        let top_trigger = egui::Rect::from_min_size(egui::pos2(1308.0, 40.0), egui::vec2(28.0, 28.0));
        let top_place = compute_popup_placement(top_trigger, screen, Some(400.0));
        assert!(!top_place.open_up);
        assert_eq!(top_place.pos.x + top_place.width, top_trigger.right());
        assert_eq!(top_place.pos.y, top_trigger.bottom() + TRIGGER_GAP);

        // Bottom-right trigger opens upwards when more room is above.
        let bot_trigger = egui::Rect::from_min_size(egui::pos2(1290.0, 820.0), egui::vec2(24.0, 22.0));
        let bot_place = compute_popup_placement(bot_trigger, screen, Some(300.0));
        assert!(bot_place.open_up);
        assert_eq!(bot_place.pos.x + bot_place.width, bot_trigger.right());
        assert_eq!(bot_place.pos.y + bot_place.used_height, bot_trigger.top() - TRIGGER_GAP);

        // Left-edge trigger clamps horizontally within viewport margin.
        let left_trigger = egui::Rect::from_min_size(egui::pos2(20.0, 100.0), egui::vec2(24.0, 22.0));
        let left_place = compute_popup_placement(left_trigger, screen, None);
        assert_eq!(left_place.pos.x, VIEWPORT_MARGIN);

        // Short viewport caps scroll height so outer frame fits inside margins.
        let short_screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 300.0));
        let mid_trigger = egui::Rect::from_min_size(egui::pos2(700.0, 180.0), egui::vec2(24.0, 22.0));
        let short_place = compute_popup_placement(mid_trigger, short_screen, None);
        assert!(short_place.open_up);
        assert!(short_place.pos.y >= VIEWPORT_MARGIN);
        assert!(short_place.max_scroll_height + MENU_FRAME_MARGIN_Y <= 168.0);
    }

    #[test]
    fn row_text_rect_reserves_tick_column_without_inverting() {
        let row = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(MENU_WIDTH, 22.0));
        let checked = row_text_rect(row, TICK_COLUMN_PAD);
        assert_eq!(checked.left(), 22.0);
        assert_eq!(checked.right(), row.right() - TICK_COLUMN_PAD);

        let tiny = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(20.0, 22.0));
        let clamped = row_text_rect(tiny, TICK_COLUMN_PAD);
        assert_eq!(clamped.left(), clamped.right());
    }

    #[test]
    fn sort_controls_popup_and_rollover_fit_in_small_view() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 200.0));

        let run_frame = |events: Vec<egui::Event>| -> (Option<SortControlAction>, egui::Rect, egui::Rect, egui::FullOutput) {
            let mut action = None;
            let mut arrow_rect = egui::Rect::NOTHING;
            let mut mode_rect = egui::Rect::NOTHING;
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| {
                begin_viewport_frame(ctx, true);
                egui::TopBottomPanel::top("tb")
                    .frame(egui::Frame::NONE)
                    .exact_height(28.0)
                    .show(ctx, |ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let right = ui.max_rect().right();
                            arrow_rect = egui::Rect::from_min_size(
                                egui::pos2(right - 28.0, 0.0),
                                egui::vec2(28.0, 28.0),
                            );
                            action = sort_controls(ui, "alpha", false, true, true);
                            mode_rect = egui::Rect::from_min_size(
                                egui::pos2(arrow_rect.left() - 60.0, 0.0),
                                egui::vec2(52.0, 28.0),
                            );
                        });
                    });
            });
            (action, arrow_rect, mode_rect, output)
        };

        let find_text_rect = |out: &egui::FullOutput, needle: &str| -> Option<egui::Rect> {
            for clipped in &out.shapes {
                if let egui::Shape::Text(t) = &clipped.shape {
                    if t.galley.job.text == needle {
                        return Some(t.galley.rect.translate(t.pos.to_vec2()));
                    }
                }
            }
            None
        };

        // Initial layout frame sets clamped tooltip width for small view.
        let (_, arrow_rect, mode_rect, _) = run_frame(vec![]);
        let tip_w = ctx.style().spacing.tooltip_width;
        assert!((160.0..=280.0).contains(&tip_w), "unexpected tooltip_width={tip_w}");

        // Click the Sort mode button to open its popup.
        let mode_pt = mode_rect.center();
        let click_down = |pos| vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
        ];
        let click_up = |pos| vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE },
        ];
        run_frame(click_down(mode_pt));
        run_frame(click_up(mode_pt));
        let (_, _, _, open_out) = run_frame(vec![]);

        let bottom = pane_bottom(&ctx, egui::ViewportId::ROOT);
        assert!(bottom > 170.0, "expected popup + rollover description bottom > 170.0, got {bottom}");
        assert!(ctx.memory(|m| m.any_popup_open()), "expected sort popup to be open");

        // Locate the actual rendered "Availability" label and hover it.
        let avail_rect = find_text_rect(&open_out, "Availability")
            .expect("expected Availability row text to be rendered in popup");
        let avail_pt = avail_rect.center();
        let (_, _, _, hover_out) = run_frame(vec![egui::Event::PointerMoved(avail_pt)]);
        let hover_desc = hover_out.shapes.iter().find_map(|cs| {
            if let egui::Shape::Text(t) = &cs.shape {
                if t.galley.job.text.starts_with("Availability \u{2014}") {
                    return Some(t.galley.rect.translate(t.pos.to_vec2()));
                }
            }
            None
        });
        let desc_rect = hover_desc.expect("expected inline wrapped Availability description on hover");
        assert!(desc_rect.width() >= 140.0, "description too narrow: {desc_rect:?}");
        assert!(desc_rect.left() >= 0.0 && desc_rect.right() <= screen.right(), "description clipped: {desc_rect:?}");
        let bottom_hovered = pane_bottom(&ctx, egui::ViewportId::ROOT);
        assert!(bottom_hovered > 170.0, "expected hovered description area bottom > 170.0, got {bottom_hovered}");

        // Click the Availability row to select it and close the popup.
        run_frame(click_down(avail_pt));
        let (picked, _, _, _) = run_frame(click_up(avail_pt));
        assert_eq!(picked, Some(SortControlAction::Mode("availability".into())));

        // Let egui retire the closed popup backdrop layer before the next click.
        run_frame(vec![]);

        // Click the dual-arrow reverse button.
        let arrow_pt = arrow_rect.center();
        run_frame(click_down(arrow_pt));
        let (rev, _, _, _) = run_frame(click_up(arrow_pt));
        assert_eq!(rev, Some(SortControlAction::ToggleReversed));
    }

    #[test]
    fn sort_popup_swallows_background_hover_and_click() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 220.0));
        let bg_rect = egui::Rect::from_min_size(egui::pos2(16.0, 110.0), egui::vec2(100.0, 40.0));
        let bg_pt = bg_rect.center();

        let run_frame = |events: Vec<egui::Event>| -> (bool, bool, egui::Rect) {
            let mut bg_hovered = false;
            let mut bg_clicked = false;
            let mut mode_rect = egui::Rect::NOTHING;
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                begin_viewport_frame(ctx, true);
                egui::TopBottomPanel::top("tb")
                    .frame(egui::Frame::NONE)
                    .exact_height(28.0)
                    .show(ctx, |ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let right = ui.max_rect().right();
                            let _ = sort_controls(ui, "alpha", false, true, true);
                            mode_rect = egui::Rect::from_min_size(
                                egui::pos2(right - 28.0 - 60.0, 0.0),
                                egui::vec2(52.0, 28.0),
                            );
                        });
                    });
                egui::CentralPanel::default().show(ctx, |ui| {
                    let resp = ui.allocate_rect(bg_rect, egui::Sense::click());
                    bg_hovered = resp.hovered();
                    bg_clicked = resp.clicked();
                });
            });
            (bg_hovered, bg_clicked, mode_rect)
        };

        let click_down = |pos| vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
        ];
        let click_up = |pos| vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE },
        ];

        // Baseline: with popup closed, background widget receives hover.
        run_frame(vec![egui::Event::PointerMoved(bg_pt)]);
        let (hovered_closed, _, mode_rect) = run_frame(vec![egui::Event::PointerMoved(bg_pt)]);
        assert!(hovered_closed, "expected background widget to be hovered when popup is closed");

        // Open the sort popup.
        let mode_pt = mode_rect.center();
        run_frame(click_down(mode_pt));
        run_frame(click_up(mode_pt));
        run_frame(vec![]);
        assert!(ctx.memory(|m| m.any_popup_open()), "expected sort popup to be open");

        // While open, moving over the background widget must swallow hover.
        let (hovered_open_1, _, _) = run_frame(vec![egui::Event::PointerMoved(bg_pt)]);
        let (hovered_open_2, _, _) = run_frame(vec![egui::Event::PointerMoved(bg_pt)]);
        assert!(!hovered_open_1 && !hovered_open_2, "expected popup backdrop to swallow background hover");

        // Clicking outside closes the popup without clicking the background widget.
        run_frame(click_down(bg_pt));
        let (_, clicked_bg, _) = run_frame(click_up(bg_pt));
        assert!(!clicked_bg, "expected popup backdrop to swallow background click");
        assert!(!ctx.memory(|m| m.any_popup_open()), "expected clicking outside to close sort popup");
    }
}
