use llmquota_egui::palette;
use eframe::egui;
use llmquota_egui::client::Command;
use llmquota_egui::model::{build_card_shown_body, CardSpec, PulseSettingsView};
use llmquota_egui::pulse::{
    format_pulse_refresh, format_pulse_view, PULSE_REFRESH_OPTIONS, PULSE_VIEW_OPTIONS,
};
use serde_json::{json, Value};

const ALERT_THRESHOLD_OPTIONS: [i64; 6] = [50, 75, 80, 90, 95, 99];
const MENU_WIDTH: f32 = 208.0;
const MENU_MAX_HEIGHT: f32 = 520.0;
const MENU_FRAME_MARGIN_Y: f32 = 8.0;
const VIEWPORT_MARGIN: f32 = 8.0;
const TRIGGER_GAP: f32 = 4.0;
const TICK_COLUMN_PAD: f32 = 28.0;
const TEXT_RIGHT_PAD: f32 = 12.0;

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
fn ZINC_600() -> egui::Color32 {
    palette::rgb(0x52, 0x52, 0x5B)
}
#[allow(non_snake_case)]
fn EMERALD_300() -> egui::Color32 {
    palette::rgb(0x6E, 0xE7, 0xB7)
}

/// What the Settings menu asked for: a server write, or a local choice.
#[derive(Debug)]
pub enum SettingsAction {
    Server(Command),
    Sort(String),
    HideUnavailable(bool),
    Theme(String),
    Reload,
}

/// The local (per-client) choices the Settings menu shows.
pub struct LocalSettings<'a> {
    pub sort_mode: &'a str,
    pub has_custom_order: bool,
    pub hide_unavailable: bool,
    pub theme: &'a str,
    /// Version, data source and fetch age, shown at the bottom.
    pub footer: Vec<String>,
}

const SORT_OPTIONS: [(&str, &str, &str); 5] = [
    ("alpha", "A→Z", "A→Z — alphabetical by provider label"),
    ("availability", "Most available", "Most available — highest remaining % on the plan's highest-level window, then metered balance, then unavailable"),
    ("underutilized", "Most underutilized", "Most underutilized — lowest burn vs. elapsed window time, then metered/exhausted, then unavailable"),
    ("expiring", "Use it or lose it", "Use it or lose it — least window time left with ≥10% free still to use first, then metered, then low-headroom/unknown-reset, then unavailable"),
    ("custom", "Custom order", "Your drag-and-drop order"),
];
const THEME_OPTIONS: [(&str, &str); 3] = [("system", "System"), ("light", "Light"), ("dark", "Dark")];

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
        draw_gear(ui.painter(), rect.center(), fg);
    }

    if resp.hovered() && !busy {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() && !busy {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    resp = resp.on_hover_text("Settings: order, theme, refresh, graph view and alerts");

    let settings = &pulse.settings;
    let alerts = &settings.alerts;

    show_menu_popup(ui, popup_id, &resp, |ui| {
        let mut cmd: Option<Command> = None;
        let mut action: Option<SettingsAction> = None;

        menu_section(ui, "ORDER");
        for (mode, label, title) in SORT_OPTIONS {
            if mode == "custom" && !local.has_custom_order {
                continue;
            }
            if menu_option(ui, label, local.sort_mode == mode, true, false, Some(title)) {
                action = Some(SettingsAction::Sort(mode.to_string()));
            }
        }
        if menu_option(
            ui,
            "Hide unavailable cards",
            local.hide_unavailable,
            true,
            false,
            Some("Leave out cards with no usable window at all (otherwise they sit at the bottom, greyed out)"),
        ) {
            action = Some(SettingsAction::HideUnavailable(!local.hide_unavailable));
        }

        menu_divider(ui);
        menu_section(ui, "THEME");
        for (value, label) in THEME_OPTIONS {
            if menu_option(ui, label, local.theme == value, true, false, None) {
                action = Some(SettingsAction::Theme(value.to_string()));
            }
        }

        menu_divider(ui);
        menu_section(ui, "GLOBAL REFRESH");
        if let Some(custom) = custom_option(settings.refresh_seconds, &PULSE_REFRESH_OPTIONS) {
            let label = format!("{} (settings.json)", format_pulse_refresh(custom));
            if menu_option(ui, &label, true, true, busy, Some("Refresh rate set in data/settings.json")) {
                cmd = Some(Command::PutSettings(json!({ "refresh_seconds": custom })));
            }
        }
        for &seconds in &PULSE_REFRESH_OPTIONS {
            let active = settings.refresh_seconds == seconds;
            let label = format_pulse_refresh(seconds);
            if menu_option(ui, &label, active, true, busy, None) {
                cmd = Some(Command::PutSettings(json!({ "refresh_seconds": seconds })));
            }
        }

        menu_divider(ui);
        menu_section(ui, "GLOBAL GRAPH VIEW");
        if let Some(custom) = custom_option(settings.view_seconds, &PULSE_VIEW_OPTIONS) {
            let label = format!("{} (settings.json)", format_pulse_view(custom));
            if menu_option(ui, &label, true, true, busy, Some("Graph view set in data/settings.json")) {
                cmd = Some(Command::PutSettings(json!({ "view_seconds": custom })));
            }
        }
        for &seconds in &PULSE_VIEW_OPTIONS {
            let active = settings.view_seconds == seconds;
            let label = format_pulse_view(seconds);
            if menu_option(ui, &label, active, true, busy, None) {
                cmd = Some(Command::PutSettings(json!({ "view_seconds": seconds })));
            }
        }

        menu_divider(ui);
        if menu_option(
            ui,
            "Smart quiet (5 min when idle)",
            settings.smart_quiet,
            true,
            busy,
            Some("Slow a card to 5-minute checks after 5 minutes without token movement, until movement or a manual Refresh."),
        ) {
            cmd = Some(Command::PutSettings(json!({ "smart_quiet": !settings.smart_quiet })));
        }

        menu_divider(ui);
        if menu_option(
            ui,
            "Alerts enabled",
            alerts.enabled,
            true,
            busy,
            Some("Compute alerts at all. Off silences notifications; the active set still rides in /api/quota-state and the CLI JSON."),
        ) {
            cmd = Some(Command::PutSettings(json!({ "alerts": { "enabled": !alerts.enabled } })));
        }

        menu_section(ui, "ALERT AT USED %");
        if let Some(custom) = custom_option(alerts.used_pct_threshold, &ALERT_THRESHOLD_OPTIONS) {
            let label = format!("{custom}% (settings.json)");
            if menu_option(ui, &label, true, true, busy, Some("Alert threshold set in data/settings.json")) {
                cmd = Some(Command::PutSettings(json!({ "alerts": { "used_pct_threshold": custom } })));
            }
        }
        for &pct in &ALERT_THRESHOLD_OPTIONS {
            let active = alerts.used_pct_threshold == pct;
            let label = format!("{pct}%");
            if menu_option(ui, &label, active, true, busy, None) {
                cmd = Some(Command::PutSettings(json!({ "alerts": { "used_pct_threshold": pct } })));
            }
        }

        if menu_option(
            ui,
            "Alert when provider unavailable",
            alerts.notify_unavailable,
            true,
            busy,
            Some("Alert when a shown provider has no usable window at all."),
        ) {
            cmd = Some(Command::PutSettings(json!({
                "alerts": { "notify_unavailable": !alerts.notify_unavailable }
            })));
        }

        if menu_option(
            ui,
            "System notification",
            alerts.toast,
            true,
            busy,
            Some("Toggle alerts.toast for new alerts (shown by the web dashboard tab via Web Notification API when open)."),
        ) {
            cmd = Some(Command::PutSettings(json!({ "alerts": { "toast": !alerts.toast } })));
        }

        menu_divider(ui);
        if menu_option(
            ui,
            "Reload data",
            false,
            false,
            false,
            Some("Reload quota state from the daemon — use a card's menu → Refresh to re-poll a provider"),
        ) {
            action = Some(SettingsAction::Reload);
        }
        for line in &local.footer {
            menu_footer(ui, line);
        }

        action.or(cmd.map(SettingsAction::Server))
    })
}

/// A small gear: a ring with eight teeth.
fn draw_gear(painter: &egui::Painter, c: egui::Pos2, col: egui::Color32) {
    let stroke = egui::Stroke::new(1.6_f32, col);
    painter.circle_stroke(c, 3.2, stroke);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let d = egui::vec2(a.cos(), a.sin());
        painter.line_segment([c + d * 4.8, c + d * 6.6], egui::Stroke::new(2.0_f32, col));
    }
}

pub fn card_menu(
    ui: &mut egui::Ui,
    provider: &str,
    card: Option<&CardSpec>,
    pulse: &PulseSettingsView,
    busy: bool,
) -> Option<Command> {
    let sense = if busy { egui::Sense::hover() } else { egui::Sense::click() };
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(24.0, 22.0), sense);
    // Salting by widget ID keeps multi-account cards (same provider) from sharing one popup.
    let popup_id = resp.id.with("popup");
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
    }
    resp = resp.on_hover_text("Card actions");

    let (global_refresh, override_refresh, effective_refresh, quiet) =
        card_refresh_state(provider, pulse);
    let global_view = pulse.settings.view_seconds;
    let override_view = pulse.settings.card_views.get(provider).copied().flatten();
    let global_threshold = pulse.settings.alerts.used_pct_threshold;
    let override_threshold = pulse.settings.alerts.cards.get(provider).copied().flatten();

    show_menu_popup(ui, popup_id, &resp, |ui| {
        let mut cmd: Option<Command> = None;

        if menu_option(
            ui,
            "↻ Refresh",
            false,
            false,
            busy,
            Some("Re-scrape this provider now"),
        ) {
            cmd = Some(Command::RefreshCard(provider.to_string()));
        }

        let hide_body = card.and_then(|c| build_card_shown_body(provider, c, false));
        let hide_tip = if hide_body.is_some() {
            "Hide this card from the dashboard (re-enable in the Cards tab)"
        } else {
            "No valid card spec available to hide"
        };
        if menu_option(ui, "Hide", false, false, busy || hide_body.is_none(), Some(hide_tip)) {
            if let Some(body) = hide_body {
                cmd = Some(Command::SetCardShown {
                    card_id: provider.to_string(),
                    body,
                });
            }
        }

        menu_divider(ui);
        menu_section(ui, if quiet { "REFRESH RATE · QUIET" } else { "REFRESH RATE" });
        let default_refresh_label = format!("Default ({})", format_pulse_refresh(global_refresh));
        if menu_option(
            ui,
            &default_refresh_label,
            override_refresh.is_none(),
            true,
            busy,
            Some("Use the global default refresh rate"),
        ) {
            cmd = Some(Command::PutSettings(card_refresh_patch(provider, None)));
        }
        if let Some(custom) = override_refresh.and_then(|v| custom_option(v, &PULSE_REFRESH_OPTIONS)) {
            let label = format!("{} (settings.json)", format_pulse_refresh(custom));
            if menu_option(ui, &label, true, true, busy, Some("Refresh rate set in data/settings.json")) {
                cmd = Some(Command::PutSettings(card_refresh_patch(provider, Some(custom))));
            }
        }
        for &seconds in &PULSE_REFRESH_OPTIONS {
            let active = override_refresh == Some(seconds);
            let label = format_pulse_refresh(seconds);
            if menu_option(ui, &label, active, true, busy, None) {
                cmd = Some(Command::PutSettings(card_refresh_patch(provider, Some(seconds))));
            }
        }
        let timing_line = if quiet {
            format!("Quiet → every {}", format_pulse_refresh(effective_refresh))
        } else {
            format!("Every {}", format_pulse_refresh(effective_refresh))
        };
        menu_footer(ui, &timing_line);

        menu_divider(ui);
        menu_section(ui, "GRAPH VIEW");
        let default_view_label = format!("Default ({})", format_pulse_view(global_view));
        if menu_option(
            ui,
            &default_view_label,
            override_view.is_none(),
            true,
            busy,
            Some("Use the global default graph range"),
        ) {
            cmd = Some(Command::PutSettings(card_view_patch(provider, None)));
        }
        if let Some(custom) = override_view.and_then(|v| custom_option(v, &PULSE_VIEW_OPTIONS)) {
            let label = format!("{} (settings.json)", format_pulse_view(custom));
            if menu_option(ui, &label, true, true, busy, Some("Graph view set in data/settings.json")) {
                cmd = Some(Command::PutSettings(card_view_patch(provider, Some(custom))));
            }
        }
        for &seconds in &PULSE_VIEW_OPTIONS {
            let active = override_view == Some(seconds);
            let label = format_pulse_view(seconds);
            if menu_option(ui, &label, active, true, busy, None) {
                cmd = Some(Command::PutSettings(card_view_patch(provider, Some(seconds))));
            }
        }

        menu_divider(ui);
        menu_section(ui, "ALERT AT");
        let default_alert_label = format!("Default ({global_threshold}%)");
        if menu_option(
            ui,
            &default_alert_label,
            override_threshold.is_none(),
            true,
            busy,
            Some("Use the global alert threshold"),
        ) {
            cmd = Some(Command::PutSettings(card_alert_patch(provider, None)));
        }
        if let Some(custom) = override_threshold.and_then(|v| custom_option(v, &ALERT_THRESHOLD_OPTIONS)) {
            let label = format!("{custom}% (settings.json)");
            if menu_option(ui, &label, true, true, busy, Some("Alert threshold set in data/settings.json")) {
                cmd = Some(Command::PutSettings(card_alert_patch(provider, Some(custom))));
            }
        }
        for &pct in &ALERT_THRESHOLD_OPTIONS {
            let active = override_threshold == Some(pct);
            let label = format!("{pct}%");
            if menu_option(ui, &label, active, true, busy, None) {
                cmd = Some(Command::PutSettings(card_alert_patch(provider, Some(pct))));
            }
        }

        cmd
    })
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

fn show_menu_popup<T>(
    ui: &mut egui::Ui,
    popup_id: egui::Id,
    trigger_resp: &egui::Response,
    add_contents: impl FnOnce(&mut egui::Ui) -> Option<T>,
) -> Option<T> {
    if !ui.memory(|m| m.is_popup_open(popup_id)) {
        return None;
    }
    let screen_rect = ui.ctx().screen_rect();
    let height_id = popup_id.with("height");
    let prev_height = ui.ctx().data_mut(|d| d.get_temp::<f32>(height_id));
    let placement = compute_popup_placement(trigger_resp.rect, screen_rect, prev_height);

    let mut cmd: Option<T> = None;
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
                    ui.set_min_width(placement.width);
                    ui.set_max_width(placement.width);
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    egui::ScrollArea::vertical()
                        .max_height(placement.max_scroll_height)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            cmd = add_contents(ui);
                        });
                });
        });

    let actual_height = area_resp.response.rect.height();
    if actual_height > 0.0 {
        ui.ctx().data_mut(|d| d.insert_temp(height_id, actual_height));
        // On frame 1 of an upward-opening menu, snap once after ScrollArea reports its true height.
        if placement.open_up && prev_height.is_none_or(|h| (h - actual_height).abs() > 0.5) {
            ui.ctx().request_repaint();
        }
    }

    let esc_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let clicked_outside = !trigger_resp.clicked()
        && ui.input(|i| {
            i.pointer.any_click()
                && i.pointer
                    .interact_pos()
                    .or_else(|| i.pointer.latest_pos())
                    .is_some_and(|p| !area_resp.response.rect.contains(p))
        });

    if cmd.is_some() || esc_pressed || clicked_outside {
        ui.memory_mut(|m| m.close_popup());
    }
    cmd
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

fn menu_section(ui: &mut egui::Ui, title: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_row_text(
            ui,
            rect,
            title,
            egui::FontId::proportional(10.0),
            ZINC_500(),
            TEXT_RIGHT_PAD,
        );
    }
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

fn menu_footer(ui: &mut egui::Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 18.0), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_row_text(
            ui,
            rect,
            text,
            egui::FontId::proportional(10.0),
            ZINC_600(),
            TEXT_RIGHT_PAD,
        );
    }
}

fn custom_option(current: i64, options: &[i64]) -> Option<i64> {
    (!options.contains(&current)).then_some(current)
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

fn card_view_patch(provider: &str, seconds: Option<i64>) -> Value {
    json!({ "card_views": { provider: seconds } })
}

fn card_alert_patch(provider: &str, threshold: Option<i64>) -> Value {
    json!({ "alerts": { "cards": { provider: threshold } } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use llmquota_egui::model::PulseCardSchedule;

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
        assert_eq!(
            card_view_patch("kimi", Some(3600)),
            json!({ "card_views": { "kimi": 3600 } })
        );
        assert_eq!(
            card_view_patch("kimi", None),
            json!({ "card_views": { "kimi": null } })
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
        assert_eq!(custom_option(45, &PULSE_REFRESH_OPTIONS), Some(45));
        assert_eq!(custom_option(60, &PULSE_REFRESH_OPTIONS), None);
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
}
