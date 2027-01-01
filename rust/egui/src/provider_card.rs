use crate::palette;
use crate::model::{
    bar_elapsed_pct, catalog_source_label, countdown_kind, describe_window,
    dial, display_of, fmt_pct, is_dial_window, fmt_tokens, fmt_tokens_short, format_credits, format_hms, format_usd,
    host_of, is_next_pick, lead_bucket, marker_color_for, now_epoch, palette_chip_style,
    reset_seconds, resolve_renewal, status_bar_stops, status_kind, status_meta, tally_title, today_naive_date,
    trim_num, Bucket, Capacity, CardGroup, CardSpec, CardWindow, ProviderModels, ResolvedRenewal,
    StatusMetaView, UsageResetCredit,
};
use crate::pulse::catalog_label_for;
use crate::service::open_url_detached;
use chrono::{Datelike, Local, NaiveDate};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Margin, Mesh, Pos2, Rect, Response,
    RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder,
};
use std::collections::BTreeMap;

#[allow(non_snake_case)]
fn SURFACE_850() -> Color32 {
    palette::rgb(0x15, 0x18, 0x1D)
}
const SURFACE_700_60: [u8; 4] = [0x23, 0x27, 0x2E, 153];
const SURFACE_700_50: [u8; 4] = [0x23, 0x27, 0x2E, 128];
const SURFACE_700_40: [u8; 4] = [0x23, 0x27, 0x2E, 102];

#[allow(non_snake_case)]
fn ZINC_100() -> Color32 {
    palette::rgb(0xF4, 0xF4, 0xF5)
}
#[allow(non_snake_case)]
fn ZINC_200() -> Color32 {
    palette::rgb(0xE4, 0xE4, 0xE7)
}
#[allow(non_snake_case)]
fn ZINC_300() -> Color32 {
    palette::rgb(0xD4, 0xD4, 0xD8)
}
#[allow(non_snake_case)]
fn ZINC_400() -> Color32 {
    palette::rgb(0xA1, 0xA1, 0xAA)
}
#[allow(non_snake_case)]
fn ZINC_500() -> Color32 {
    palette::rgb(0x71, 0x71, 0x7A)
}
#[allow(non_snake_case)]
fn ZINC_600() -> Color32 {
    palette::rgb(0x52, 0x52, 0x5B)
}
const ZINC_600_80: [u8; 4] = [0x52, 0x52, 0x5B, 204];
#[allow(non_snake_case)]
fn ZINC_700() -> Color32 {
    palette::rgb(0x3F, 0x3F, 0x46)
}

#[allow(non_snake_case)]
fn AMBER_200() -> Color32 {
    palette::rgb(0xFD, 0xE6, 0x8A)
}
#[allow(non_snake_case)]
fn AMBER_300() -> Color32 {
    palette::rgb(0xFC, 0xD3, 0x4D)
}
const AMBER_300_80: [u8; 4] = [0xFC, 0xD3, 0x4D, 204];
const AMBER_400_70: [u8; 4] = [0xFB, 0xBF, 0x24, 179];
const EMERALD_400_70: [u8; 4] = [0x34, 0xD3, 0x99, 179];
#[allow(non_snake_case)]
fn BLUE_300() -> Color32 {
    palette::rgb(0x93, 0xC5, 0xFD)
}

const FOOTER_HEIGHT: f32 = 26.0;

pub struct CardView<'a> {
    pub group: &'a CardGroup,
    pub spec: Option<&'a CardSpec>,
    pub top: Option<&'a Bucket>,
    pub models: Option<&'a ProviderModels>,
    pub compact: bool,
    pub width: f32,
    pub height: f32,
    pub dragging: bool,
    pub drop_target: bool,
    /// The account's display name (settings `account_aliases`), if any.
    pub alias: Option<&'a str>,
    /// The company / open console line (the small list's row logo opens the
    /// console instead, so its hover card leaves it out).
    pub footer: bool,
    /// Floating translucent copy drawn under the cursor while dragging.
    pub ghost: bool,
    /// Settings → Card style is Dials: percent windows show as gauges.
    pub dials: bool,
    /// The card's alert threshold (% used), marked on each dial; None when
    /// alerts are off.
    pub alert_used_pct: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum MeteredHeadline {
    BalanceUsd(f64),
    Credits(f64),
    SpendUsd(f64),
    None,
}

fn c3(rgb: [u8; 3]) -> Color32 {
    palette::rgb(rgb[0], rgb[1], rgb[2])
}

fn c4([r, g, b, alpha]: [u8; 4]) -> Color32 {
    SURFACE_850().lerp_to_gamma(palette::rgb(r, g, b), f32::from(alpha) / 255.0)
}

fn scale_rgb(rgb: [u8; 3], factor: f32) -> Color32 {
    let scale = |v: u8| ((v as f32 * factor).round().clamp(0.0, 255.0)) as u8;
    palette::rgb(scale(rgb[0]), scale(rgb[1]), scale(rgb[2]))
}

fn non_empty(opt: Option<&str>) -> Option<&str> {
    opt.filter(|s| !s.is_empty())
}

fn spec_window<'a>(spec: Option<&'a CardSpec>, b: &Bucket) -> Option<&'a CardWindow> {
    spec?.windows.iter().find(|w| w.id == b.model_id)
}

fn unavailable_reason(b: &Bucket) -> &str {
    non_empty(b.unavailable_reason.as_deref())
        .or_else(|| non_empty(b.notes.as_deref()))
        .unwrap_or("unavailable")
}

fn finite_opt(v: Option<f64>) -> Option<f64> {
    v.filter(|n| n.is_finite())
}

fn metered_headline(cap: &Capacity) -> MeteredHeadline {
    if let Some(v) = finite_opt(cap.balance_usd) {
        MeteredHeadline::BalanceUsd(v)
    } else if let Some(v) = finite_opt(cap.balance_credits) {
        MeteredHeadline::Credits(v)
    } else if let Some(v) = finite_opt(cap.spend_usd) {
        MeteredHeadline::SpendUsd(v)
    } else {
        MeteredHeadline::None
    }
}

fn short_model_id(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}

fn short_date(date: NaiveDate, today: NaiveDate) -> String {
    if date.year() == today.year() {
        format!("{} {}", date.format("%b"), date.day())
    } else {
        format!("{} {}, {}", date.format("%b"), date.day(), date.year())
    }
}

fn reset_credits_of(buckets: &[Bucket]) -> Vec<&UsageResetCredit> {
    let mut by_id: BTreeMap<&str, &UsageResetCredit> = BTreeMap::new();
    for b in buckets {
        for c in &b.reset_credits {
            by_id.insert(c.id.as_str(), c);
        }
    }
    let mut list: Vec<&UsageResetCredit> = by_id.into_values().collect();
    list.sort_by_key(|c| {
        c.expires_at
            .as_deref()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.timestamp())
            .unwrap_or(i64::MAX)
    });
    list
}

/// The age of the card's oldest reading when it is cached or 5+ minutes old
/// (`readingFreshness` in src/lib/freshness.ts); fresh cards say nothing.
fn stale_age(buckets: &[Bucket], now_secs: i64) -> Option<String> {
    let mut worst: Option<(i64, bool)> = None;
    for b in buckets.iter().filter(|b| !b.unavailable) {
        let Some(ts) = chrono::DateTime::parse_from_rfc3339(&b.last_updated).ok().map(|d| d.timestamp()) else { continue };
        let cached = b.notes.as_deref().is_some_and(|n| n.len() >= 6 && n[..6].eq_ignore_ascii_case("cached"));
        let stale = cached || now_secs - ts >= 300;
        if stale && worst.is_none_or(|(w, _)| ts < w) {
            worst = Some((ts, cached));
        }
    }
    let (ts, cached) = worst?;
    let secs = (now_secs - ts).max(0);
    let age = if secs < 60 {
        format!("{secs}s ago")
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else {
        format!("{}h ago", secs / 3600)
    };
    Some(if cached { format!("cached · {age}") } else { age })
}

fn format_short_duration(secs: i64) -> String {
    if secs <= 0 {
        return "0m".into();
    }
    let d = secs / 86_400;
    let h = (secs % 86_400) / 3_600;
    let m = (secs % 3_600) / 60;
    if d > 0 {
        if h > 0 { format!("{d}d {h}h") } else { format!("{d}d") }
    } else if h > 0 {
        if m > 0 { format!("{h}h {m}m") } else { format!("{h}h") }
    } else {
        format!("{m}m")
    }
}

fn draw_chip_box(
    ui: &mut Ui,
    bg: Color32,
    border: Color32,
    margin: Margin,
    sense: Sense,
    add_contents: impl FnOnce(&mut Ui),
) -> Response {
    let bg_idx = ui.painter().add(Shape::Noop);
    let border_idx = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::default()
        .inner_margin(margin)
        .show(ui, add_contents);
    let rect = inner.response.rect;
    let resp = ui.interact(
        rect,
        ui.make_persistent_id(("chip", rect.min.x.to_bits(), rect.min.y.to_bits())),
        sense,
    );
    ui.painter().set(
        bg_idx,
        Shape::rect_filled(rect, CornerRadius::same(6), bg),
    );
    ui.painter().set(
        border_idx,
        Shape::rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0_f32, border), StrokeKind::Inside),
    );
    resp
}

fn draw_status_chip(ui: &mut Ui, status: &StatusMetaView, detail: Option<&str>) {
    let resp = draw_chip_box(
        ui,
        c4(status.bg_rgba),
        c4(status.border_rgba),
        Margin::symmetric(8, 2),
        Sense::hover(),
        |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let accent = c3(status.accent_rgb);
                match status.emoji {
                    "🟢" | "⚪" | "🔴" => {
                        let (icon, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), Sense::hover());
                        ui.painter().circle_filled(icon.center(), 5.0, accent);
                    }
                    "🟧" | "🟦" => {
                        let (icon, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), Sense::hover());
                        ui.painter().rect_filled(icon.shrink(1.0), CornerRadius::same(1), accent);
                    }
                    // Drawn, not typed: the coin and the others are missing
                    // from some emoji fonts and showed as an empty box.
                    emoji => {
                        let (icon, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), Sense::hover());
                        draw_status_glyph(ui.painter(), icon, emoji, accent);
                    }
                }
                ui.add(
                    egui::Label::new(RichText::new(status.label).size(11.5).color(c3(status.text_rgb)))
                        .selectable(false),
                );
            });
        },
    );
    let tip = match detail {
        Some(d) => format!("{} · {d}", status.description),
        None => status.description.to_string(),
    };
    resp.on_hover_text(tip);
}

/// The 🪙 ⚡ ⚠️ ℹ️ status icons, drawn in a 12 px box.
fn draw_status_glyph(p: &egui::Painter, r: Rect, emoji: &str, accent: Color32) {
    let c = r.center();
    let at = |x: f32, y: f32| Pos2::new(r.left() + x, r.top() + y);
    match emoji {
        "🪙" => {
            p.circle_filled(c, 5.0, palette::rgb(0xFB, 0xBF, 0x24));
            p.circle_stroke(c, 3.0, Stroke::new(1.0_f32, palette::rgba(0, 0, 0, 90)));
        }
        "⚡" => {
            let pts = [at(7.0, 0.5), at(1.8, 7.0), at(5.2, 7.0), at(4.6, 11.5), at(10.2, 5.0), at(6.6, 5.0)];
            p.add(Shape::convex_polygon(vec![pts[0], pts[1], pts[2], pts[5]], accent, Stroke::NONE));
            p.add(Shape::convex_polygon(vec![pts[5], pts[2], pts[3], pts[4]], accent, Stroke::NONE));
        }
        "⚠️" => {
            p.add(Shape::convex_polygon(vec![at(6.0, 0.8), at(11.4, 10.7), at(0.6, 10.7)], accent, Stroke::NONE));
            p.rect_filled(Rect::from_min_max(at(5.4, 4.2), at(6.6, 7.6)), CornerRadius::ZERO, SURFACE_850());
            p.rect_filled(Rect::from_min_max(at(5.4, 8.4), at(6.6, 9.6)), CornerRadius::ZERO, SURFACE_850());
        }
        _ => {
            p.circle_filled(c, 5.5, accent);
            p.rect_filled(Rect::from_min_max(at(5.4, 5.0), at(6.6, 9.0)), CornerRadius::ZERO, SURFACE_850());
            p.rect_filled(Rect::from_min_max(at(5.4, 2.8), at(6.6, 4.0)), CornerRadius::ZERO, SURFACE_850());
        }
    }
}

fn mono_semibold_font(ui: &Ui, size: f32) -> egui::FontId {
    let family = egui::FontFamily::Name("MonoSemibold".into());
    if ui.fonts(|f| f.families().contains(&family)) {
        egui::FontId::new(size, family)
    } else {
        egui::FontId::new(size, egui::FontFamily::Monospace)
    }
}

fn text_width(ui: &Ui, text: &str, font_id: egui::FontId) -> f32 {
    ui.fonts(|f| {
        f.layout_no_wrap(text.to_owned(), font_id, Color32::WHITE)
            .size()
            .x
    })
}

fn draw_split_row(
    ui: &mut Ui,
    left_w: f32,
    right_w: f32,
    right_align: Align,
    draw_left: impl FnOnce(&mut Ui),
    draw_right: impl FnOnce(&mut Ui, bool),
) {
    if left_w + 8.0 + right_w <= ui.available_width() {
        ui.horizontal(|ui| {
            draw_left(ui);
            ui.with_layout(Layout::right_to_left(right_align), |ui| {
                draw_right(ui, false);
            });
        });
    } else {
        ui.horizontal(|ui| {
            draw_left(ui);
        });
        ui.horizontal_wrapped(|ui| {
            draw_right(ui, true);
        });
    }
}

fn table_col_widths(avail_w: f32, compact: bool) -> (f32, f32, f32, f32, f32) {
    let total_w = avail_w.max(120.0);
    let (mut w1, mut w5, mut w24) = if compact {
        (40.0_f32, 40.0_f32, 44.0_f32)
    } else {
        (48.0_f32, 48.0_f32, 56.0_f32)
    };
    let min_model_w = 48.0_f32;
    let cols_w = w1 + w5 + w24;
    if total_w < min_model_w + cols_w {
        let scale = (total_w - min_model_w).max(60.0) / cols_w;
        w1 *= scale;
        w5 *= scale;
        w24 *= scale;
    }
    let w_model = (total_w - w1 - w5 - w24).max(24.0);
    (total_w, w_model, w1, w5, w24)
}

fn draw_provider_chip(ui: &mut Ui, view: &CardView<'_>) -> Rect {
    let style = palette_chip_style(&view.group.palette);
    let label = view
        .spec
        .and_then(|s| non_empty(Some(s.label.as_str())))
        .unwrap_or(&view.group.sort_label);
    let url = view
        .spec
        .and_then(|s| non_empty(s.url.as_deref()))
        .or_else(|| {
            if view.spec.is_none() {
                non_empty(view.group.console_url.as_deref())
            } else {
                None
            }
        });

    let id = ui.make_persistent_id("provider_chip");
    let bg_idx = ui.painter().add(Shape::Noop);
    let border_idx = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::default()
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let text = RichText::new(label).size(12.0).color(c3(style.text_rgb));
                if url.is_some() {
                    let [r, g, b] = style.text_rgb;
                    let arrow_rt = RichText::new("↗")
                        .size(11.0)
                        .color(palette::rgba(r, g, b, 153));
                    let arrow_w = text_width(ui, "↗", egui::FontId::proportional(11.0));
                    let label_max_w = (ui.available_width() - arrow_w - 4.0).max(0.0);
                    if label_max_w >= 6.0 {
                        ui.scope(|ui| {
                            ui.set_max_width(label_max_w);
                            ui.add(egui::Label::new(text).truncate().selectable(false));
                        });
                    }
                    ui.add(egui::Label::new(arrow_rt).selectable(false));
                } else {
                    ui.add(egui::Label::new(text).truncate().selectable(false));
                }
            });
        });
    let rect = inner.response.rect;
    let sense = if url.is_some() { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rect, id, sense);
    let bright = if url.is_some() && resp.hovered() { 1.25 } else { 1.0 };
    let bg = c4(style.bg_rgba).gamma_multiply(bright);
    let border = c4(style.border_rgba).gamma_multiply(bright);
    ui.painter().set(bg_idx, Shape::rect_filled(rect, CornerRadius::same(6), bg));
    ui.painter().set(
        border_idx,
        Shape::rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0_f32, border), StrokeKind::Inside),
    );

    if let Some(target) = url {
        let host = host_of(Some(target));
        let tip = if host.is_empty() {
            format!("Open {label} console in a new tab")
        } else {
            format!("Open {label} — {host}")
        };
        let resp = resp.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            let _ = open_url_detached(target);
        }
    } else if let Some(notes) = view.spec.and_then(|s| non_empty(s.notes.as_deref())) {
        resp.on_hover_text(notes);
    }
    rect
}

fn draw_renewal_line(ui: &mut Ui, r: &ResolvedRenewal, today: NaiveDate) {
    let days = (r.date - today).num_days();
    let urgent = (0..=3).contains(&days);
    let ends = r.auto_renew == Some(false);
    let date_short = short_date(r.date, today);
    let rel = if days > 0 {
        format!("in {days}d")
    } else if days == 0 {
        "today".into()
    } else {
        "past due".into()
    };
    let tilde = if r.source == "derived" { "~" } else { "" };

    let resp = ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        ui.add(
            egui::Label::new(
                RichText::new("⟳")
                    .size(10.0)
                    .color(if urgent { AMBER_300() } else { ZINC_600() }),
            )
            .selectable(false),
        );
        ui.add(
            egui::Label::new(
                RichText::new(if ends { "ends" } else { "renews" })
                    .size(10.0)
                    .color(ZINC_500()),
            )
            .selectable(false),
        );
        ui.add(
            egui::Label::new(
                RichText::new(format!("{tilde}{date_short}"))
                    .size(10.0)
                    .color(if urgent { AMBER_200() } else { ZINC_300() }),
            )
            .selectable(false),
        );
        if let Some(cycle) = non_empty(r.cycle.as_deref()) {
            ui.add(
                egui::Label::new(RichText::new(format!("· {cycle}")).size(10.0).color(ZINC_600()))
                    .selectable(false),
            );
        }
        ui.add(
            egui::Label::new(
                RichText::new(format!("· {rel}"))
                    .size(10.0)
                    .color(if urgent { c4(AMBER_300_80) } else { ZINC_600() }),
            )
            .selectable(false),
        );
    });

    let full_date = format!("{} {}, {}", r.date.format("%a, %b"), r.date.day(), r.date.year());
    let src = match r.source {
        "provider_api" => "reported by the provider",
        "declared" => "set on the card",
        _ => "estimated",
    };
    let mut parts = vec![format!("{} {full_date}", if ends { "Ends" } else { "Renews" })];
    if let Some(c) = non_empty(r.cycle.as_deref()) {
        parts.push(c.to_string());
    }
    if let Some(p) = non_empty(r.plan.as_deref()) {
        parts.push(p.to_string());
    }
    if let Some(n) = non_empty(r.note.as_deref()) {
        parts.push(n.to_string());
    }
    parts.push(src.to_string());
    resp.response.on_hover_text(parts.join(" · "));
}

fn draw_capacity_bar(ui: &mut Ui, used_pct: f64, elapsed_pct: Option<f64>, detail: &str, stops: ([u8; 3], [u8; 3])) {
    let pct = used_pct.clamp(0.0, 100.0);
    let elapsed = elapsed_pct.map(|e| e.clamp(0.0, 100.0));
    let bar_w = ui.available_width().max(20.0);
    let (track_rect, bar_resp) = ui.allocate_exact_size(egui::vec2(bar_w, 10.0), Sense::hover());

    // Rounded track
    ui.painter().rect_filled(
        track_rect,
        CornerRadius::same(5),
        c4(SURFACE_700_60),
    );

    // Gradient fill with CSS brightness(0.8) parity
    let fill_w = (track_rect.width() * (pct as f32 / 100.0)).min(track_rect.width());
    if fill_w > 0.5 {
        let (s0, s1) = stops;
        let c0 = scale_rgb(s0, 0.8);
        let c1 = scale_rgb(s1, 0.8);
        let fill_right = track_rect.left() + fill_w;
        let cap_w = fill_w.min(5.0);
        let left_cap = Rect::from_min_max(
            track_rect.min,
            Pos2::new(track_rect.left() + cap_w, track_rect.bottom()),
        );
        ui.painter().rect_filled(
            left_cap,
            CornerRadius { nw: 5, sw: 5, ne: 0, se: 0 },
            c0,
        );
        if fill_w > 5.0 {
            let right_trim = if pct >= 99.5 { (fill_w - 5.0).min(5.0) } else { 0.0 };
            let mid_left = track_rect.left() + 5.0;
            let mid_right = (fill_right - right_trim).max(mid_left);
            if mid_right > mid_left {
                let t0 = (5.0 / fill_w).clamp(0.0, 1.0);
                let t1 = ((fill_w - right_trim) / fill_w).clamp(0.0, 1.0);
                let lerp = |t: f32| {
                    palette::rgb(
                        (c0.r() as f32 + (c1.r() as f32 - c0.r() as f32) * t).round() as u8,
                        (c0.g() as f32 + (c1.g() as f32 - c0.g() as f32) * t).round() as u8,
                        (c0.b() as f32 + (c1.b() as f32 - c0.b() as f32) * t).round() as u8,
                    )
                };
                let lc = lerp(t0);
                let rc = lerp(t1);
                let mut mesh = Mesh::default();
                mesh.colored_vertex(Pos2::new(mid_left, track_rect.top()), lc);
                mesh.colored_vertex(Pos2::new(mid_right, track_rect.top()), rc);
                mesh.colored_vertex(Pos2::new(mid_right, track_rect.bottom()), rc);
                mesh.colored_vertex(Pos2::new(mid_left, track_rect.bottom()), lc);
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                ui.painter().add(Shape::mesh(mesh));
            }
            if right_trim > 0.0 {
                let right_cap = Rect::from_min_max(
                    Pos2::new(fill_right - right_trim, track_rect.top()),
                    Pos2::new(fill_right, track_rect.bottom()),
                );
                ui.painter().rect_filled(
                    right_cap,
                    CornerRadius { nw: 0, sw: 0, ne: 5, se: 5 },
                    c1,
                );
            }
        }
    }

    // 100% right guideline
    ui.painter().line_segment(
        [
            Pos2::new(track_rect.right() - 0.5, track_rect.top()),
            Pos2::new(track_rect.right() - 0.5, track_rect.bottom()),
        ],
        Stroke::new(1.0_f32, c4(ZINC_600_80)),
    );

    // Elapsed needle + triangle marker
    let marker_hovered = if let Some(el) = elapsed {
        let mx = (track_rect.left() + track_rect.width() * (el as f32 / 100.0))
            .clamp(track_rect.left(), track_rect.right());
        let mc = c3(marker_color_for(stops));
        let shadow = palette::rgba(0, 0, 0, 200);

        let hit_rect = Rect::from_min_max(
            Pos2::new(mx - 5.0, track_rect.top() - 6.0),
            Pos2::new(mx + 5.0, track_rect.bottom() + 2.0),
        );
        let m_resp = ui.interact(
            hit_rect,
            ui.make_persistent_id("elapsed_marker"),
            Sense::hover(),
        );

        ui.painter().line_segment(
            [Pos2::new(mx, track_rect.top()), Pos2::new(mx, track_rect.bottom())],
            Stroke::new(3.0_f32, shadow),
        );
        ui.painter().add(Shape::convex_polygon(
            vec![
                Pos2::new(mx - 4.0, track_rect.top() - 5.0),
                Pos2::new(mx + 4.0, track_rect.top() - 5.0),
                Pos2::new(mx, track_rect.top() + 1.0),
            ],
            shadow,
            Stroke::NONE,
        ));
        ui.painter().line_segment(
            [Pos2::new(mx, track_rect.top()), Pos2::new(mx, track_rect.bottom())],
            Stroke::new(1.0_f32, mc),
        );
        ui.painter().add(Shape::convex_polygon(
            vec![
                Pos2::new(mx - 3.0, track_rect.top() - 4.0),
                Pos2::new(mx + 3.0, track_rect.top() - 4.0),
                Pos2::new(mx, track_rect.top()),
            ],
            mc,
            Stroke::NONE,
        ));

        let rel = if pct > el {
            "ahead of"
        } else if pct < el {
            "behind"
        } else {
            "on"
        };
        let hovered = m_resp.hovered();
        m_resp.on_hover_text(format!(
            "{} of the window has elapsed · {} used — {rel} the clock",
            fmt_pct(el, 0),
            fmt_pct(pct, 0)
        ));
        hovered
    } else {
        false
    };

    if !marker_hovered {
        let tip = if detail.is_empty() {
            format!("{} of this window's allowance is used", fmt_pct(pct, 1))
        } else {
            format!("{} of this window's allowance is used — {detail}", fmt_pct(pct, 1))
        };
        bar_resp.on_hover_text(tip);
    }
}

fn draw_caption(ui: &mut Ui, caption: Option<&str>, compact: bool) {
    let Some(cap) = non_empty(caption) else {
        return;
    };
    ui.add_space(2.0);
    let label = egui::Label::new(RichText::new(cap).size(10.0).color(ZINC_500())).selectable(false);
    let resp = if compact {
        ui.add(label)
    } else {
        ui.add(label.truncate())
    };
    resp.on_hover_text(cap);
}

fn draw_currency_body(ui: &mut Ui, b: &Bucket, caption: Option<&str>, compact: bool) {
    let bal = finite_opt(b.capacity.balance_usd);
    let spend = finite_opt(b.capacity.spend_usd);
    let num_size = if compact { 16.0 } else { 18.0 };
    let num_font = mono_semibold_font(ui, num_size);

    match (bal, spend) {
        (Some(b_usd), Some(s_usd)) => {
            let val_txt = format_usd(b_usd);
            let left_w = text_width(ui, &val_txt, num_font.clone());
            let right_w = text_width(ui, "BALANCE", egui::FontId::proportional(10.0));
            draw_split_row(
                ui,
                left_w,
                right_w,
                Align::BOTTOM,
                |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(val_txt.as_str()).font(num_font).color(BLUE_300()),
                        )
                        .selectable(false),
                    );
                },
                |ui, _| {
                    ui.add(
                        egui::Label::new(
                            RichText::new("BALANCE").size(10.0).color(ZINC_500()),
                        )
                        .selectable(false),
                    );
                },
            );
            ui.add_space(4.0);
            let resp = ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let period = non_empty(b.capacity.spend_period_label.as_deref())
                    .map(|p| format!("spent {p}"))
                    .unwrap_or_else(|| "spent".into());
                ui.add(
                    egui::Label::new(RichText::new(period).size(11.0).color(ZINC_500()))
                        .selectable(false),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(" · {}", format_usd(s_usd)))
                            .size(11.0)
                            .monospace()
                            .color(ZINC_300()),
                    )
                    .selectable(false),
                );
                if let Some(cap) = non_empty(caption) {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(" · {cap}")).size(11.0).color(ZINC_600()),
                        )
                        .selectable(false),
                    );
                }
            });
            if let Some(cap) = non_empty(caption) {
                resp.response.on_hover_text(cap);
            }
        }
        _ => match metered_headline(&b.capacity) {
            MeteredHeadline::Credits(cr) => {
                let val_txt = format_credits(cr);
                let left_w = text_width(ui, &val_txt, num_font.clone());
                let right_w = text_width(ui, "CREDITS", egui::FontId::proportional(10.0));
                draw_split_row(
                    ui,
                    left_w,
                    right_w,
                    Align::BOTTOM,
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(val_txt.as_str()).font(num_font).color(BLUE_300()),
                            )
                            .selectable(false),
                        );
                    },
                    |ui, _| {
                        ui.add(
                            egui::Label::new(RichText::new("CREDITS").size(10.0).color(ZINC_500()))
                                .selectable(false),
                        );
                    },
                );
                draw_caption(ui, caption, compact);
            }
            MeteredHeadline::BalanceUsd(v) | MeteredHeadline::SpendUsd(v) => {
                let tag = if bal.is_some() { "BALANCE" } else { "SPENT" };
                let val_txt = format_usd(v);
                let left_w = text_width(ui, &val_txt, num_font.clone());
                let right_w = text_width(ui, tag, egui::FontId::proportional(10.0));
                draw_split_row(
                    ui,
                    left_w,
                    right_w,
                    Align::BOTTOM,
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(val_txt.as_str()).font(num_font).color(BLUE_300()),
                            )
                            .selectable(false),
                        );
                    },
                    |ui, _| {
                        ui.add(
                            egui::Label::new(RichText::new(tag).size(10.0).color(ZINC_500()))
                                .selectable(false),
                        );
                    },
                );
                draw_caption(ui, caption, compact);
            }
            MeteredHeadline::None => {
                let text = non_empty(caption)
                    .or_else(|| non_empty(b.notes.as_deref()))
                    .unwrap_or("—");
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.0).color(ZINC_400()))
                        .selectable(false),
                );
            }
        },
    }
}

fn draw_percent_body(
    ui: &mut Ui,
    spec: Option<&CardSpec>,
    b: &Bucket,
    caption: Option<&str>,
    compact: bool,
    detail: &str,
    now_secs: i64,
) {
    let elapsed = bar_elapsed_pct(spec, b, now_secs);
    let kind = status_kind(b);
    let tip = format!("{} · {detail}", status_meta(kind).label.to_lowercase());
    draw_capacity_bar(ui, b.capacity.used_pct, elapsed, &tip, status_bar_stops(kind));
    ui.add_space(if compact { 3.0 } else { 4.0 });

    let num_size = if compact { 20.0 } else { 24.0 };
    let num_font = mono_semibold_font(ui, num_size);
    let pct_txt = format!("{:.1}", b.capacity.used_pct);
    let left_w = text_width(ui, &pct_txt, num_font.clone())
        + text_width(ui, " % used", egui::FontId::proportional(11.0));

    let reset_unknown = b.capacity.reset_unknown.unwrap_or(false);
    let (hms_txt, c_col, reset_tip) = if reset_unknown {
        (String::new(), ZINC_500(), None)
    } else {
        let rem = reset_seconds(&b.capacity, now_secs);
        let col = match countdown_kind(rem) {
            crate::model::CountdownKind::Expired => ZINC_500(),
            crate::model::CountdownKind::Urgent => AMBER_300(),
            crate::model::CountdownKind::Normal => ZINC_300(),
        };
        let tip = non_empty(b.capacity.resets_at.as_deref())
            .and_then(|iso| chrono::DateTime::parse_from_rfc3339(iso).ok())
            .map(|dt| format!("Resets at {}", dt.with_timezone(&Local).format("%Y-%m-%d %H:%M:%S")));
        (format_hms(rem), col, tip)
    };
    let right_w = if reset_unknown {
        text_width(ui, "reset unknown", egui::FontId::proportional(11.0))
    } else {
        text_width(ui, "resets", egui::FontId::proportional(11.0)) + 3.0
            + text_width(ui, &hms_txt, egui::FontId::new(11.0, egui::FontFamily::Monospace))
    };

    draw_split_row(
        ui,
        left_w,
        right_w,
        Align::BOTTOM,
        |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add(
                egui::Label::new(
                    RichText::new(pct_txt.as_str()).font(num_font).color(ZINC_100()),
                )
                .selectable(false),
            );
            ui.add(
                egui::Label::new(RichText::new(" % used").size(11.0).color(ZINC_500()))
                    .selectable(false),
            );
        },
        |ui, wrapped| {
            ui.spacing_mut().item_spacing.x = 3.0;
            if reset_unknown {
                ui.add(
                    egui::Label::new(RichText::new("reset unknown").size(11.0).color(ZINC_500()))
                        .selectable(false),
                );
            } else {
                let draw_resets = |ui: &mut Ui| {
                    ui.add(
                        egui::Label::new(RichText::new("resets").size(11.0).color(ZINC_500()))
                            .selectable(false),
                    );
                };
                let draw_timer = |ui: &mut Ui| {
                    let timer_resp = ui.add(
                        egui::Label::new(
                            RichText::new(hms_txt.as_str())
                                .size(11.0)
                                .monospace()
                                .color(c_col),
                        )
                        .selectable(false),
                    );
                    if let Some(tip) = &reset_tip {
                        timer_resp.on_hover_text(tip.as_str());
                    }
                };
                if wrapped {
                    draw_resets(ui);
                    draw_timer(ui);
                } else {
                    draw_timer(ui);
                    draw_resets(ui);
                }
            }
        },
    );

    draw_caption(ui, caption, compact);
}

/// A run of percent windows as dials, as many to a line as fit, each line
/// centred (docs/dashboard.md#dials).
fn draw_dial_grid(
    ui: &mut Ui,
    spec: Option<&CardSpec>,
    rows: &[&crate::model::CardRow],
    top: Option<&Bucket>,
    alert_used_pct: Option<f64>,
    now_secs: i64,
) {
    let body_w = ui.available_width();
    let cols = dial::columns(body_w);
    for line in rows.chunks(cols) {
        let line_w = line.len() as f32 * dial::CELL_W;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(body_w, dial::CELL_H), Sense::hover());
        let x0 = rect.left() + ((body_w - line_w) / 2.0).max(0.0);
        for (i, row) in line.iter().enumerate() {
            let cell = Rect::from_min_size(Pos2::new(x0 + i as f32 * dial::CELL_W, rect.top()), egui::vec2(dial::CELL_W, dial::CELL_H));
            draw_dial(ui, cell, spec, &row.bucket, &row.label, is_next_pick(&row.bucket, top), alert_used_pct, now_secs);
        }
    }
}

/// One gauge: the window's name, the arc of what's used with its tick ring
/// and the alert mark, "22% used" inside, the time to the reset under it.
#[allow(clippy::too_many_arguments)]
fn draw_dial(
    ui: &mut Ui,
    cell: Rect,
    spec: Option<&CardSpec>,
    b: &Bucket,
    label: &str,
    is_next: bool,
    alert_used_pct: Option<f64>,
    now_secs: i64,
) {
    let p = ui.painter_at(cell.expand(2.0));
    let kind = status_kind(b);
    let fill = c3(status_bar_stops(kind).1);
    // Title: the window's name, amber with a star when it's the next pick.
    let title_col = if is_next { AMBER_200() } else { ZINC_200() };
    let title = if is_next { format!("\u{2605} {label}") } else { label.to_string() };
    p.text(Pos2::new(cell.center().x, cell.top() + 8.0), egui::Align2::CENTER_CENTER, title, egui::FontId::proportional(12.0), title_col);

    let c = Pos2::new(cell.center().x, cell.top() + dial::TITLE_H + dial::SIZE / 2.0);
    let pt = |deg: f32, r: f32| {
        let a = deg.to_radians();
        Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
    };
    let arc = |from: f32, to: f32| -> Vec<Pos2> {
        let steps = (((to - from).abs() / 4.0).ceil() as usize).max(2);
        (0..=steps).map(|i| pt(from + (to - from) * i as f32 / steps as f32, dial::RADIUS)).collect()
    };
    for i in 0..dial::TICKS {
        let deg = dial::angle_at(i as f64 / (dial::TICKS - 1) as f64);
        p.line_segment([pt(deg, dial::TICK_IN), pt(deg, dial::TICK_OUT)], Stroke::new(1.0_f32, ZINC_600()));
    }
    let end = dial::START_DEG + dial::SWEEP_DEG;
    p.add(Shape::line(arc(dial::START_DEG, end), Stroke::new(dial::STROKE, c4(SURFACE_700_50))));
    let used = dial::used_pct(b.capacity.used_pct);
    if used > 0.0 {
        let to = dial::angle_at(used / 100.0);
        p.add(Shape::line(arc(dial::START_DEG, to), Stroke::new(dial::STROKE, fill)));
    }
    if let Some(t) = alert_used_pct {
        let deg = dial::angle_at(dial::used_pct(t) / 100.0);
        let half = dial::STROKE / 2.0 + 2.0;
        // Drawn before the digits so they sit on top of it.
        p.line_segment([pt(deg, dial::MARK_IN), pt(deg, dial::RADIUS + half)], Stroke::new(2.0_f32, palette::rgb(0xF5, 0x9E, 0x0B)));
    }
    let num = format!("{used:.0}%");
    let num_font = mono_semibold_font(ui, 22.0);
    p.text(Pos2::new(c.x, c.y - 4.0), egui::Align2::CENTER_CENTER, num, num_font, ZINC_100());
    p.text(Pos2::new(c.x, c.y + 14.0), egui::Align2::CENTER_CENTER, "used", egui::FontId::proportional(11.0), ZINC_400());

    let reset = if b.capacity.reset_unknown.unwrap_or(false) {
        "reset unknown".to_string()
    } else {
        format!("reset in {}", format_short_duration(reset_seconds(&b.capacity, now_secs)))
    };
    p.text(Pos2::new(c.x, c.y + dial::RESET_DY), egui::Align2::CENTER_CENTER, reset, egui::FontId::proportional(11.0), ZINC_500());

    let resp = ui.interact(cell, ui.id().with(("dial", &b.model_id)), Sense::hover());
    let st = status_meta(kind);
    resp.on_hover_text(format!(
        "{label}: {:.1}% used, {:.0}% left \u{2014} {}\n{}",
        b.capacity.used_pct,
        100.0 - used,
        st.label.to_lowercase(),
        describe_window(spec, b)
    ));
}

#[allow(clippy::too_many_arguments)]
fn draw_window_row(
    ui: &mut Ui,
    spec: Option<&CardSpec>,
    b: &Bucket,
    label: &str,
    is_next: bool,
    compact: bool,
    now_secs: i64,
    first: bool,
    hide_label: bool,
) {
    if !first {
        ui.add_space(3.0);
        let y = ui.cursor().top();
        let x0 = ui.max_rect().left();
        let x1 = ui.max_rect().right();
        ui.painter()
            .line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(1.0_f32, c4(SURFACE_700_50)));
        ui.add_space(5.0);
    }

    let detail = describe_window(spec, b);
    let caption = non_empty(b.capacity.limit_label.as_deref())
        .or_else(|| spec_window(spec, b).and_then(|w| non_empty(w.limit_label.as_deref())));

    ui.push_id(&b.model_id, |ui| {
        // Status is said once, under the card name: a window shows its own
        // status as its bar color and in the hover text.
        let st = status_meta(status_kind(b));
        let hover = format!("{label} — {} — {detail}", st.label.to_lowercase());
        let draw_next = |ui: &mut Ui| {
            draw_chip_box(
                ui,
                palette::rgba(0xFB, 0xBF, 0x24, 51),
                palette::rgba(0xFB, 0xBF, 0x24, 128),
                Margin::symmetric(6, 1),
                Sense::hover(),
                |ui| {
                    ui.add(egui::Label::new(RichText::new("★ NEXT").size(10.5).color(AMBER_200())).selectable(false));
                },
            )
            .on_hover_text("Next pick: the window to use next");
        };
        if !hide_label {
            let left_w = text_width(ui, label, egui::FontId::proportional(12.0));
            let right_w = if is_next { text_width(ui, "★ NEXT", egui::FontId::proportional(10.5)) + 12.0 } else { 0.0 };
            draw_split_row(
                ui,
                left_w,
                right_w,
                Align::Center,
                |ui| {
                    ui.add(egui::Label::new(RichText::new(label).size(12.0).color(ZINC_200())).truncate().selectable(false))
                        .on_hover_cursor(CursorIcon::Help)
                        .on_hover_text(hover.as_str());
                },
                |ui, _| {
                    if is_next {
                        draw_next(ui);
                    }
                },
            );
        } else if is_next {
            ui.horizontal(|ui| draw_next(ui));
        }

        if !hide_label || is_next {
            ui.add_space(4.0);
        }
        if b.unavailable {
            ui.add(
                egui::Label::new(
                    RichText::new(unavailable_reason(b))
                        .size(11.0)
                        .italics()
                        .color(ZINC_500()),
                )
                .selectable(false),
            );
        } else if b.info_only {
            let text = match finite_opt(b.capacity.balance_count) {
                Some(n) => {
                    let unit = non_empty(b.capacity.balance_unit_label.as_deref())
                        .unwrap_or("remaining");
                    format!("{} {unit}", trim_num(n))
                }
                None => non_empty(b.notes.as_deref())
                    .or(caption)
                    .unwrap_or("—")
                    .to_string(),
            };
            ui.add(
                egui::Label::new(RichText::new(text).size(11.0).color(ZINC_300())).selectable(false),
            );
        } else {
            match display_of(spec, b) {
                "currency" => draw_currency_body(ui, b, caption, compact),
                "note" => {
                    let text = non_empty(b.notes.as_deref()).or(caption).unwrap_or("—");
                    ui.add(
                        egui::Label::new(RichText::new(text).size(11.0).color(ZINC_400()))
                            .selectable(false),
                    );
                }
                _ => draw_percent_body(ui, spec, b, caption, compact, &detail, now_secs),
            }
        }
        ui.add_space(2.0);
    });
}

fn draw_metered_line(
    ui: &mut Ui,
    spec: Option<&CardSpec>,
    b: &Bucket,
    label: &str,
    compact: bool,
    first: bool,
) {
    if !first {
        ui.add_space(4.0);
        let y = ui.cursor().top();
        let x0 = ui.max_rect().left();
        let x1 = ui.max_rect().right();
        ui.painter()
            .line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(1.0_f32, c4(SURFACE_700_50)));
        ui.add_space(if compact { 4.0 } else { 5.0 });
    }

    let detail = describe_window(spec, b);
    let caption = non_empty(b.capacity.limit_label.as_deref())
        .or_else(|| spec_window(spec, b).and_then(|w| non_empty(w.limit_label.as_deref())));

    ui.push_id(&b.model_id, |ui| {
        let stat_font = mono_semibold_font(ui, if compact { 16.0 } else { 18.0 });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add(
                egui::Label::new(RichText::new(label).size(12.0).color(ZINC_200())).selectable(false),
            )
            .on_hover_cursor(CursorIcon::Help)
            .on_hover_text(format!("{label} — {detail}"));

            if b.unavailable {
                let reason = unavailable_reason(b);
                ui.add(
                    egui::Label::new(
                        RichText::new(reason).size(11.0).italics().color(ZINC_500()),
                    )
                    .truncate()
                    .selectable(false),
                )
                .on_hover_text(reason);
                return;
            }

            let stat = match metered_headline(&b.capacity) {
                MeteredHeadline::BalanceUsd(v) => Some((format_usd(v), None)),
                MeteredHeadline::Credits(v) => Some((format_credits(v), Some("CREDITS"))),
                MeteredHeadline::SpendUsd(v) => Some((format_usd(v), Some("SPENT"))),
                MeteredHeadline::None => None,
            };
            if let Some((val, unit)) = stat {
                ui.add(
                    egui::Label::new(RichText::new(val).font(stat_font).color(BLUE_300()))
                        .selectable(false),
                );
                if let Some(u) = unit {
                    ui.add(
                        egui::Label::new(RichText::new(u).size(9.0).color(ZINC_500()))
                            .selectable(false),
                    );
                }
                if let Some(cap) = caption {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("· {cap}")).size(10.0).color(ZINC_500()),
                        )
                        .truncate()
                        .selectable(false),
                    )
                    .on_hover_text(cap);
                }
            } else {
                let text = caption.or_else(|| non_empty(b.notes.as_deref())).unwrap_or("—");
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.0).color(ZINC_400()))
                        .truncate()
                        .selectable(false),
                );
            }
        });
        ui.add_space(if compact { 4.0 } else { 6.0 });
    });
}

fn draw_section_divider(ui: &mut Ui) {
    ui.add_space(6.0);
    let y = ui.cursor().top();
    let x0 = ui.max_rect().left();
    let x1 = ui.max_rect().right();
    ui.painter()
        .line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(1.0_f32, c4(SURFACE_700_50)));
    ui.add_space(6.0);
}

fn draw_reset_credits(ui: &mut Ui, credits: &[&UsageResetCredit], today: NaiveDate, now_secs: i64) {
    draw_section_divider(ui);
    let chip_txt = format!("↺ {} available", credits.len());
    let hdr_left_w = text_width(ui, "USAGE LIMIT RESETS", egui::FontId::proportional(10.0));
    let hdr_right_w = text_width(ui, &chip_txt, egui::FontId::proportional(10.0)) + 12.0;
    draw_split_row(
        ui,
        hdr_left_w,
        hdr_right_w,
        Align::Center,
        |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new("USAGE LIMIT RESETS").size(10.0).color(ZINC_500()),
                )
                .selectable(false),
            );
        },
        |ui, _| {
            draw_chip_box(
                ui,
                palette::rgba(0xFB, 0xBF, 0x24, 26),
                palette::rgba(0xFB, 0xBF, 0x24, 77),
                Margin::symmetric(6, 1),
                Sense::hover(),
                |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(chip_txt.as_str()).size(10.0).color(AMBER_200()),
                        )
                        .selectable(false),
                    );
                },
            )
            .on_hover_text("Banked usage-limit resets available to redeem");
        },
    );
    ui.add_space(6.0);

    for c in credits {
        let title = non_empty(c.title.as_deref()).unwrap_or("Rate-limit reset");
        let desc = non_empty(c.description.as_deref()).unwrap_or(title);
        let left_w = text_width(ui, title, egui::FontId::proportional(11.0));
        enum ExpiryDisplay {
            None,
            Raw(String),
            Parsed {
                date_str: String,
                rem_str: String,
                urgent: bool,
                tip: String,
            },
        }
        let exp = match non_empty(c.expires_at.as_deref()) {
            None => ExpiryDisplay::None,
            Some(iso) => match chrono::DateTime::parse_from_rfc3339(iso) {
                Err(_) => ExpiryDisplay::Raw(format!("expires {iso}")),
                Ok(dt) => {
                    let local = dt.with_timezone(&Local);
                    let secs = dt.timestamp() - now_secs;
                    let urgent = (0..3 * 86_400).contains(&secs);
                    let rem = if secs > 0 {
                        format!("in {}", format_short_duration(secs))
                    } else {
                        "expired".into()
                    };
                    ExpiryDisplay::Parsed {
                        date_str: short_date(local.date_naive(), today),
                        rem_str: format!(" · {rem}"),
                        urgent,
                        tip: format!("Expires {}", local.format("%Y-%m-%d %H:%M:%S")),
                    }
                }
            },
        };
        let exp_font = egui::FontId::proportional(11.0);
        let right_w = match &exp {
            ExpiryDisplay::None => text_width(ui, "expires no expiry", exp_font),
            ExpiryDisplay::Raw(s) => text_width(ui, s, exp_font),
            ExpiryDisplay::Parsed { date_str, rem_str, .. } => {
                text_width(ui, "expires ", exp_font.clone())
                    + text_width(ui, date_str, exp_font.clone())
                    + text_width(ui, rem_str, exp_font)
            }
        };

        draw_split_row(
            ui,
            left_w,
            right_w,
            Align::Center,
            |ui| {
                ui.add(
                    egui::Label::new(RichText::new(title).size(11.0).color(ZINC_300()))
                        .truncate()
                        .selectable(false),
                )
                .on_hover_text(desc);
            },
            |ui, wrapped| {
                ui.spacing_mut().item_spacing.x = 0.0;
                match &exp {
                    ExpiryDisplay::None => {
                        ui.add(
                            egui::Label::new(
                                RichText::new("expires no expiry").size(11.0).color(ZINC_500()),
                            )
                            .selectable(false),
                        )
                        .on_hover_text("No expiry reported");
                    }
                    ExpiryDisplay::Raw(s) => {
                        ui.add(
                            egui::Label::new(RichText::new(s.as_str()).size(11.0).color(ZINC_500()))
                                .selectable(false),
                        );
                    }
                    ExpiryDisplay::Parsed {
                        date_str,
                        rem_str,
                        urgent,
                        tip,
                    } => {
                        let draw_rem = |ui: &mut Ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(rem_str.as_str())
                                        .size(11.0)
                                        .color(if *urgent { AMBER_300() } else { ZINC_500() }),
                                )
                                .selectable(false),
                            )
                            .on_hover_text(tip.as_str());
                        };
                        let draw_date = |ui: &mut Ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(date_str.as_str()).size(11.0).color(ZINC_300()),
                                )
                                .selectable(false),
                            )
                            .on_hover_text(tip.as_str());
                        };
                        let draw_prefix = |ui: &mut Ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new("expires ").size(11.0).color(ZINC_500()),
                                )
                                .selectable(false),
                            )
                            .on_hover_text(tip.as_str());
                        };
                        if wrapped {
                            draw_prefix(ui);
                            draw_date(ui);
                            draw_rem(ui);
                        } else {
                            draw_rem(ui);
                            draw_date(ui);
                            draw_prefix(ui);
                        }
                    }
                }
            },
        );
    }
}

fn draw_usage_table(
    ui: &mut Ui,
    models: &ProviderModels,
    compact: bool,
    _catalog_open: &mut bool,
    _now_secs: i64,
) -> Option<Rect> {
    // Nothing used in 24h and no monthly total: the section would only say so.
    if models.usage.is_empty() && models.monthly.is_none() {
        return None;
    }
    draw_section_divider(ui);
    let n_models = models.catalog.len();
    let plural_models = if n_models == 1 { "1 model".into() } else { format!("{n_models} models") };
    let sub_txt = format!(
        "{plural_models} · {}",
        catalog_source_label(&models.catalog_source)
    );
    let hdr_left_w = text_width(ui, "TOKEN USAGE", egui::FontId::proportional(10.0));
    let hdr_right_w = text_width(ui, &sub_txt, egui::FontId::proportional(10.0));
    draw_split_row(
        ui,
        hdr_left_w,
        hdr_right_w,
        Align::Center,
        |ui| {
            ui.add(
                egui::Label::new(RichText::new("TOKEN USAGE").size(10.0).color(ZINC_500()))
                    .selectable(false),
            );
        },
        |ui, wrapped| {
            let lbl = egui::Label::new(RichText::new(sub_txt.as_str()).size(10.0).color(ZINC_600()))
                .selectable(false);
            if wrapped {
                ui.add(lbl.truncate());
            } else {
                ui.add(lbl);
            }
        },
    );

    if models.usage.is_empty() {
    } else {
        ui.add_space(6.0);
        let (total_w, w_model, w1, w5, w24) = table_col_widths(ui.available_width(), compact);
        let num_size = if compact { 10.0 } else { 11.0 };

        let draw_row_cells = |ui: &mut Ui,
                              model_text: &str,
                              model_tip: Option<&str>,
                              model_col: Color32,
                              c1: (&str, Option<String>, Color32),
                              c5: (&str, Option<String>, Color32),
                              c24: (&str, Option<String>, Color32),
                              header: bool| {
            let row_h = if header { 16.0 } else { 20.0 };
            let (row_rect, _) = ui.allocate_exact_size(egui::vec2(total_w, row_h), Sense::hover());
            if !header {
                ui.painter().line_segment(
                    [row_rect.left_top(), row_rect.right_top()],
                    Stroke::new(1.0_f32, c4(SURFACE_700_40)),
                );
            }
            let x_model = row_rect.left();
            let x1 = x_model + w_model;
            let x5 = x1 + w1;
            let x24 = x5 + w5;
            let font_sz = if header { 10.0 } else { 11.0 };

            let cell_rect = |x0: f32, w: f32| {
                Rect::from_min_max(
                    Pos2::new(x0, row_rect.top()),
                    Pos2::new(x0 + w, row_rect.bottom()),
                )
            };

            let m_rect = cell_rect(x_model, (w_model - 6.0).max(0.0));
            let mut m_ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(m_rect)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            m_ui.set_clip_rect(m_rect);
            let mr = m_ui.add(
                egui::Label::new(RichText::new(model_text).size(font_sz).color(model_col))
                    .truncate()
                    .selectable(false),
            );
            if let Some(tip) = model_tip {
                mr.on_hover_text(tip);
            }

            for ((x0, w), (txt, tip, col)) in
                [(x1, w1), (x5, w5), (x24, w24)].into_iter().zip([c1, c5, c24])
            {
                let c_rect = cell_rect(x0, w);
                let mut c_ui = ui.new_child(
                    UiBuilder::new()
                        .max_rect(c_rect)
                        .layout(Layout::right_to_left(Align::Center)),
                );
                c_ui.set_clip_rect(c_rect);
                let mut rt = RichText::new(txt)
                    .size(if header { 10.0 } else { num_size })
                    .color(col);
                if !header {
                    rt = rt.monospace();
                }
                let r = c_ui.add(egui::Label::new(rt).selectable(false));
                if let Some(t) = tip {
                    r.on_hover_text(t);
                }
            }
        };

        draw_row_cells(
            ui,
            "MODEL",
            None,
            ZINC_500(),
            ("1H", Some("Tokens used in the last hour".into()), ZINC_500()),
            ("5H", Some("Tokens used in the last 5 hours".into()), ZINC_500()),
            ("24H", Some("Tokens used in the last 24 hours".into()), ZINC_500()),
            true,
        );

        for u in &models.usage {
            let label = catalog_label_for(&models.catalog_labels, &u.model);
            let t1 = fmt_tokens_short(u.windows.h1.total);
            let t5 = fmt_tokens_short(u.windows.h5.total);
            let t24 = fmt_tokens_short(u.windows.h24.total);
            draw_row_cells(
                ui,
                &label,
                Some(&u.model),
                ZINC_300(),
                (&t1, Some(tally_title(&u.windows.h1)), ZINC_400()),
                (&t5, Some(tally_title(&u.windows.h5)), ZINC_300()),
                (&t24, Some(tally_title(&u.windows.h24)), ZINC_200()),
                false,
            );
        }
    }

    if let Some(monthly) = &models.monthly {
        ui.add_space(6.0);
        let top_models: Vec<String> = monthly
            .models
            .iter()
            .take(2)
            .map(|m| format!("{} {}", short_model_id(&m.model), fmt_tokens(m.tokens)))
            .collect();
        let resp = ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add(
                egui::Label::new(
                    RichText::new(format!("monthly {}: ", monthly.period))
                        .size(11.0)
                        .color(ZINC_500()),
                )
                .selectable(false),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(fmt_tokens(monthly.total_tokens))
                        .size(11.0)
                        .monospace()
                        .color(ZINC_200()),
                )
                .selectable(false),
            );
            if !top_models.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(" · {}", top_models.join(", ")))
                            .size(11.0)
                            .color(ZINC_500()),
                    )
                    .selectable(false),
                );
            }
        });
        resp.response
            .on_hover_text(format!("Total tokens recorded in {}", monthly.period));
    }

    let toggle_rect = None;
    if !models.usage.is_empty() {
        if let Some(note) = non_empty(models.note.as_deref()) {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(RichText::new(note).size(10.0).color(ZINC_600()))
                    .selectable(false),
            );
        }
    }

    toggle_rect
}

fn draw_footer(ui: &mut Ui, rect: Rect, view: &CardView<'_>) -> Vec<Rect> {
    let mut link_rects = Vec::new();
    ui.painter().line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0_f32, c4(SURFACE_700_50)),
    );
    let content_rect = Rect::from_min_max(
        Pos2::new(rect.left(), rect.top() + 8.0),
        rect.right_bottom(),
    );

    let console_url = view
        .spec
        .and_then(|s| non_empty(s.url.as_deref()))
        .or_else(|| {
            if view.spec.is_none() {
                non_empty(view.group.console_url.as_deref())
            } else {
                None
            }
        });
    let company_href = view
        .spec
        .and_then(|s| non_empty(s.website.as_deref()).or_else(|| non_empty(s.url.as_deref())))
        .or_else(|| non_empty(view.group.console_url.as_deref()));
    let host = host_of(console_url);
    let label = view
        .spec
        .and_then(|s| non_empty(Some(s.label.as_str())))
        .unwrap_or(&view.group.sort_label);
    let company_name = view
        .spec
        .and_then(|s| non_empty(s.company.as_deref()))
        .or_else(|| view.spec.and_then(|s| non_empty(Some(s.label.as_str()))))
        .unwrap_or_else(|| {
            if !host.is_empty() {
                host.as_str()
            } else {
                view.group.provider.as_str()
            }
        });

    let right_w = if console_url.is_some() { 92.0 } else { 86.0 };
    let left_rect = Rect::from_min_max(
        content_rect.min,
        Pos2::new((content_rect.right() - right_w).max(content_rect.left() + 40.0), content_rect.bottom()),
    );
    let right_rect = Rect::from_min_max(
        Pos2::new(left_rect.right(), content_rect.top()),
        content_rect.right_bottom(),
    );

    let mut left_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(left_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    left_ui.set_clip_rect(left_rect);
    let style = palette_chip_style(&view.group.palette);
    let (badge_rect, _) = left_ui.allocate_exact_size(egui::vec2(13.0, 13.0), Sense::hover());
    left_ui.painter().rect_filled(
        badge_rect,
        CornerRadius::same(3),
        c4(style.bg_rgba),
    );
    let initial = company_name
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase().to_string())
        .unwrap_or_default();
    left_ui.painter().text(
        badge_rect.center(),
        egui::Align2::CENTER_CENTER,
        initial,
        egui::FontId::proportional(8.5),
        c3(style.text_rgb),
    );

    if let Some(href) = company_href {
        let hovered_id = left_ui.make_persistent_id("footer_company");
        let prev_hover = left_ui.data(|d| d.get_temp::<bool>(hovered_id)).unwrap_or(false);
        let comp_resp = left_ui
            .add(
                egui::Label::new(
                    RichText::new(company_name)
                        .size(10.0)
                        .color(if prev_hover { ZINC_300() } else { ZINC_600() }),
                )
                .truncate()
                .selectable(false)
                .sense(Sense::click()),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(format!("Open {company_name} — {}", host_of(Some(href))));
        left_ui.data_mut(|d| d.insert_temp(hovered_id, comp_resp.hovered()));
        link_rects.push(comp_resp.rect);
        if comp_resp.clicked() {
            let _ = open_url_detached(href);
        }
    } else {
        let comp_resp = left_ui.add(
            egui::Label::new(RichText::new(company_name).size(10.0).color(ZINC_600()))
                .truncate()
                .selectable(false),
        );
        if let Some(notes) = view.spec.and_then(|s| non_empty(s.notes.as_deref())) {
            comp_resp.on_hover_text(notes);
        }
    }

    let mut right_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(right_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    right_ui.set_clip_rect(right_rect);
    if let Some(url) = console_url {
        let hovered_id = right_ui.make_persistent_id("footer_console");
        let prev_hover = right_ui.data(|d| d.get_temp::<bool>(hovered_id)).unwrap_or(false);
        let con_resp = right_ui
            .add(
                egui::Label::new(
                    RichText::new("open console ↗")
                        .size(10.0)
                        .color(if prev_hover { ZINC_100() } else { ZINC_400() }),
                )
                .selectable(false)
                .sense(Sense::click()),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(format!("Open the {label} console ({host}) in a new tab"));
        right_ui.data_mut(|d| d.insert_temp(hovered_id, con_resp.hovered()));
        link_rects.push(con_resp.rect);
        if con_resp.clicked() {
            let _ = open_url_detached(url);
        }
    } else {
        right_ui.add(
            egui::Label::new(RichText::new("no console url").size(10.0).color(ZINC_700()))
                .selectable(false),
        );
    }

    link_rects
}

pub fn draw_card(
    ui: &mut Ui,
    view: CardView<'_>,
    catalog_open: &mut bool,
    header_controls: impl FnOnce(&mut Ui),
) -> Response {
    let card_size = egui::vec2(view.width.max(1.0), view.height.max(1.0));

    ui.push_id(&view.group.key, |ui| {
        let (card_rect, base_resp) = ui.allocate_exact_size(card_size, Sense::hover());
        let mut card_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(card_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        if view.dragging {
            card_ui.multiply_opacity(0.4);
        }

        let lead = lead_bucket(&view.group.all_buckets);
        let lead_status = lead.map(|b| status_meta(status_kind(b)));
        let any_next = view
            .group
            .all_buckets
            .iter()
            .any(|b| is_next_pick(b, view.top));

        // Card surface + clipped left accent stripe + next/drop ring
        card_ui
            .painter()
            .rect_filled(card_rect, CornerRadius::same(12), SURFACE_850());

        let accent_rgb = lead_status
            .map(|s| s.accent_rgb)
            .unwrap_or([0x52, 0x52, 0x5B]);
        let accent_clip = Rect::from_min_max(
            card_rect.min,
            Pos2::new(card_rect.min.x + 2.0, card_rect.max.y),
        );
        card_ui
            .painter()
            .with_clip_rect(accent_clip)
            .rect_filled(card_rect, CornerRadius::same(12), c3(accent_rgb));

        let border_stroke = if view.ghost {
            Stroke::new(
                1.5_f32,
                if any_next {
                    c4(AMBER_400_70)
                } else {
                    ZINC_400().gamma_multiply(0.55)
                },
            )
        } else if view.drop_target {
            Stroke::new(2.0_f32, c4(EMERALD_400_70))
        } else if any_next {
            Stroke::new(2.0_f32, c4(AMBER_400_70))
        } else {
            Stroke::new(1.0_f32, c4(SURFACE_700_60))
        };
        card_ui.painter().rect_stroke(
            card_rect,
            CornerRadius::same(12),
            border_stroke,
            StrokeKind::Inside,
        );

        let pad = if view.compact { 12.0 } else { 16.0 };
        let no_drag_id = card_ui.make_persistent_id("no_drag_rects");
        let (block_bg_drag, bg_drag) = if view.ghost {
            (true, None)
        } else {
            let prev_no_drag: Vec<Rect> = card_ui
                .data(|d| d.get_temp::<Vec<Rect>>(no_drag_id))
                .unwrap_or_default();
            let block = card_ui.input(|i| {
                let pos = i.pointer.press_origin().or_else(|| i.pointer.hover_pos());
                pos.is_some_and(|p| prev_no_drag.iter().any(|r| r.contains(p)))
            });
            let body_drag_rect = Rect::from_min_max(
                Pos2::new(card_rect.left(), card_rect.top() + pad + 24.0),
                card_rect.right_bottom(),
            );
            let mut drag = card_ui.interact(
                body_drag_rect,
                card_ui.make_persistent_id("card_bg_drag"),
                if block { Sense::hover() } else { Sense::drag() },
            );
            if !block {
                let bg_cursor = if drag.dragged() || view.dragging {
                    CursorIcon::Grabbing
                } else {
                    CursorIcon::Grab
                };
                drag = drag.on_hover_cursor(bg_cursor);
            }
            (block, Some(drag))
        };

        let inner_rect = card_rect.shrink(pad);
        let footer_rect = Rect::from_min_max(
            Pos2::new(inner_rect.left(), (inner_rect.bottom() - if view.footer { FOOTER_HEIGHT } else { 0.0 }).max(inner_rect.top())),
            inner_rect.right_bottom(),
        );
        let top_rect = Rect::from_min_max(
            inner_rect.min,
            Pos2::new(inner_rect.right(), (footer_rect.top() - 6.0).max(inner_rect.top())),
        );

        let mut body_ui = card_ui.new_child(
            UiBuilder::new()
                .max_rect(top_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        body_ui.set_clip_rect(top_rect);

        // Header row: reserve right controls first so chip truncates before its arrow without colliding.
        let (header_rect, _) =
            body_ui.allocate_exact_size(egui::vec2(top_rect.width(), 24.0), Sense::hover());
        let ctrl_w_id = egui::Id::new(("card_header_ctrl_w", &view.group.key));
        let prev_ctrl_w = body_ui.data(|d| d.get_temp::<f32>(ctrl_w_id)).unwrap_or(102.0);
        let drag_hover_id = body_ui.make_persistent_id("header_drag_hover");
        let prev_drag_hover = body_ui
            .data(|d| d.get_temp::<bool>(drag_hover_id))
            .unwrap_or(false);

        let handle_rect = Rect::from_min_max(
            header_rect.min,
            Pos2::new((header_rect.left() + 14.0).min(header_rect.right()), header_rect.bottom()),
        );
        let handle_color = if prev_drag_hover || view.dragging || view.ghost { ZINC_300() } else { ZINC_600() };
        for x in [-2.0, 2.0] {
            for y in [-4.0, 0.0, 4.0] {
                body_ui.painter().circle_filled(handle_rect.center() + egui::vec2(x, y), 1.15, handle_color);
            }
        }

        let left_start = (handle_rect.right() + 4.0).min(header_rect.right());
        let reserved_ctrl_w = prev_ctrl_w.min((header_rect.right() - left_start).max(0.0));
        let ctrl_left = (header_rect.right() - reserved_ctrl_w).max(left_start);
        let ctrl_rect = Rect::from_min_max(
            Pos2::new(ctrl_left, header_rect.top()),
            header_rect.right_bottom(),
        );
        let mut ctrl_ui = body_ui.new_child(
            UiBuilder::new()
                .max_rect(ctrl_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        header_controls(&mut ctrl_ui);
        let actual_ctrl_w = ctrl_ui.min_rect().width();
        if !view.ghost && (actual_ctrl_w - prev_ctrl_w).abs() > 0.5 {
            body_ui.data_mut(|d| d.insert_temp(ctrl_w_id, actual_ctrl_w));
            body_ui.ctx().request_repaint();
        }
        let actual_ctrl_rect = ctrl_ui.min_rect().intersect(header_rect);

        let left_max = (ctrl_left - 6.0).max(left_start);
        let left_rect = Rect::from_min_max(
            Pos2::new(left_start, header_rect.top()),
            Pos2::new(left_max, header_rect.bottom()),
        );
        let mut left_ui = body_ui.new_child(
            UiBuilder::new()
                .max_rect(left_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        left_ui.set_clip_rect(left_rect);
        let chip_rect = if left_rect.width() >= 22.0 {
            Some(draw_provider_chip(&mut left_ui, &view))
        } else {
            None
        };
        let left_end_x = left_ui.min_rect().right().min(left_max);

        let (handle_resp, ws_resp) = if view.ghost {
            (None, None)
        } else {
            let cursor = if bg_drag.as_ref().is_some_and(Response::dragged) || view.dragging {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            };
            let h_resp = body_ui
                .interact(
                    handle_rect,
                    body_ui.make_persistent_id("drag_handle"),
                    Sense::drag(),
                )
                .on_hover_cursor(cursor)
                .on_hover_text("Drag to reorder the cards");
            let ws_rect = Rect::from_min_max(
                Pos2::new(left_end_x, header_rect.top()),
                Pos2::new(ctrl_left.max(left_end_x), header_rect.bottom()),
            );
            let w_resp = if ws_rect.width() > 2.0 {
                Some(
                    body_ui
                        .interact(
                            ws_rect,
                            body_ui.make_persistent_id("drag_ws"),
                            Sense::drag(),
                        )
                        .on_hover_cursor(cursor),
                )
            } else {
                None
            };
            let is_drag_hover = h_resp.hovered()
                || w_resp.as_ref().is_some_and(Response::hovered)
                || (!block_bg_drag && bg_drag.as_ref().is_some_and(Response::hovered));
            body_ui.data_mut(|d| d.insert_temp(drag_hover_id, is_drag_hover));
            (Some(h_resp), w_resp)
        };

        let today = today_naive_date();
        let now_secs = now_epoch();
        let billing = view.spec.and_then(|s| s.billing.as_ref());
        let reset_credits = reset_credits_of(&view.group.all_buckets);
        let has_non_currency = view
            .group
            .all_buckets
            .iter()
            .any(|b| b.info_only || display_of(view.spec, b) != "currency");

        let body_max_h = (top_rect.bottom() - body_ui.cursor().top()).max(0.0);
        let mut toggle_rect = None;

        let scroll_out = ScrollArea::vertical()
            .id_salt("body_scroll")
            .max_height(body_max_h)
            .auto_shrink([false, true])
            .drag_to_scroll(false)
            .enable_scrolling(!view.ghost)
            .scroll_bar_visibility(if view.ghost {
                egui::scroll_area::ScrollBarVisibility::AlwaysHidden
            } else {
                egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
            })
            .show(&mut body_ui, |ui| {
                // One status chip, directly under the name (metered cards
                // too), with the age of the oldest reading when it is stale.
                if let Some(ls) = lead_status {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        draw_status_chip(ui, &ls, None);
                        if let Some(age) = stale_age(&view.group.all_buckets, now_secs) {
                            ui.add(egui::Label::new(RichText::new(age).size(10.0).color(AMBER_300())).selectable(false))
                                .on_hover_text("The newest reading on this card is this old");
                        }
                    });
                }

                let acct = non_empty(view.group.account.as_deref());
                if let Some(shown) = non_empty(view.alias).or(acct) {
                    ui.add_space(4.0);
                    let named = non_empty(view.alias).is_some();
                    let text = RichText::new(shown).size(10.0);
                    let text = if named { text.strong().color(ZINC_200()) } else { text.color(ZINC_400()) };
                    let resp = ui.add(egui::Label::new(text).truncate().selectable(false));
                    if let Some(a) = acct {
                        resp.on_hover_text(a);
                    }
                }

                if let Some(r) = resolve_renewal(&view.group.all_buckets, billing, today) {
                    ui.add_space(4.0);
                    draw_renewal_line(ui, &r, today);
                }

                ui.add_space(8.0);
                if view.group.rows.is_empty() {
                    let msg = if view.group.all_buckets.is_empty() {
                        "waiting for the scraper to report this card…"
                    } else {
                        "no windows reported"
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(msg).size(11.0).italics().color(ZINC_500()),
                        )
                        .selectable(false),
                    );
                } else {
                    // Dials: each run of percent windows is a grid of gauges.
                    let mut dial_run: Vec<usize> = Vec::new();
                    let flush = |ui: &mut Ui, run: &mut Vec<usize>| {
                        if !run.is_empty() {
                            let rows: Vec<_> = run.iter().map(|&i| &view.group.rows[i]).collect();
                            draw_dial_grid(ui, view.spec, &rows, view.top, view.alert_used_pct, now_secs);
                            run.clear();
                        }
                    };
                    for (idx, row) in view.group.rows.iter().enumerate() {
                        let b = &row.bucket;
                        let first = idx == 0;
                        if view.dials && is_dial_window(view.spec, b) {
                            dial_run.push(idx);
                            continue;
                        }
                        flush(ui, &mut dial_run);
                        if !b.info_only && has_non_currency && display_of(view.spec, b) == "currency" {
                            draw_metered_line(ui, view.spec, b, &row.label, view.compact, first);
                        } else {
                            draw_window_row(
                                ui,
                                view.spec,
                                b,
                                &row.label,
                                is_next_pick(b, view.top),
                                view.compact,
                                now_secs,
                                first,
                                !has_non_currency && view.group.rows.len() == 1,
                            );
                        }
                    }
                    flush(ui, &mut dial_run);
                }

                if !reset_credits.is_empty() {
                    draw_reset_credits(ui, &reset_credits, today, now_secs);
                }

                if let Some(models) = view.models {
                    toggle_rect = draw_usage_table(ui, models, view.compact, catalog_open, now_secs);
                }
            });

        let overflows = scroll_out.content_size.y > scroll_out.inner_rect.height() + 0.5;
        let mut footer_ui = card_ui.new_child(
            UiBuilder::new()
                .max_rect(footer_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        let mut no_drag_rects = if view.footer { draw_footer(&mut footer_ui, footer_rect, &view) } else { Vec::new() };
        if view.ghost {
            return base_resp;
        }
        if actual_ctrl_rect.width() > 0.0 && actual_ctrl_rect.height() > 0.0 {
            no_drag_rects.push(actual_ctrl_rect);
        }
        if let Some(r) = chip_rect {
            no_drag_rects.push(r);
        }
        if let Some(r) = toggle_rect {
            let visible = r.intersect(scroll_out.inner_rect);
            if visible.width() > 0.0 && visible.height() > 0.0 {
                no_drag_rects.push(visible);
            }
        }
        if overflows {
            no_drag_rects.push(Rect::from_min_max(
                Pos2::new(
                    (top_rect.right() - 16.0).max(top_rect.left()),
                    scroll_out.inner_rect.top(),
                ),
                Pos2::new(top_rect.right(), scroll_out.inner_rect.bottom()),
            ));
        }
        card_ui.data_mut(|d| d.insert_temp(no_drag_id, no_drag_rects));

        let mut drag_resp = bg_drag.expect("non-ghost card has bg_drag").union(handle_resp.expect("non-ghost card has handle_resp"));
        if let Some(ws) = ws_resp {
            drag_resp = drag_resp.union(ws);
        }
        drag_resp.rect = card_rect;
        drag_resp
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_credit(id: &str, expires_at: Option<&str>) -> UsageResetCredit {
        UsageResetCredit {
            id: id.into(),
            title: Some(id.into()),
            expires_at: expires_at.map(str::to_owned),
            ..Default::default()
        }
    }

    #[test]
    fn reset_credits_dedupes_and_sorts_soonest_first() {
        let mut b1 = Bucket {
            model_id: "w1".into(),
            provider: "openai".into(),
            account: None,
            display_name: String::new(),
            window_label: None,
            tier_type: "periodic_fixed".into(),
            capacity: Capacity::default(),
            waste_risk: "NONE".into(),
            waste_score: 0.0,
            routing_priority: 10,
            last_updated: String::new(),
            unavailable: false,
            unavailable_reason: None,
            info_only: false,
            notes: None,
            renewal: None,
            reset_credits: vec![
                mk_credit("later", Some("2026-05-01T00:00:00Z")),
                mk_credit("noexp", None),
            ],
        };
        let mut b2 = b1.clone();
        b2.reset_credits = vec![
            mk_credit("later", Some("2026-05-01T00:00:00Z")),
            mk_credit("soon", Some("2026-04-01T00:00:00Z")),
        ];
        b1.model_id = "w2".into();

        let buckets = [b1, b2];
        let merged = reset_credits_of(&buckets);
        let ids: Vec<&str> = merged.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["soon", "later", "noexp"]);
    }

    #[test]
    fn metered_headline_and_short_date_follow_web_precedence() {
        let mut cap = Capacity {
            spend_usd: Some(2.5),
            balance_credits: Some(100.0),
            balance_usd: Some(4.73),
            ..Default::default()
        };
        assert_eq!(metered_headline(&cap), MeteredHeadline::BalanceUsd(4.73));
        cap.balance_usd = None;
        assert_eq!(metered_headline(&cap), MeteredHeadline::Credits(100.0));
        cap.balance_credits = None;
        assert_eq!(metered_headline(&cap), MeteredHeadline::SpendUsd(2.5));
        cap.spend_usd = None;
        assert_eq!(metered_headline(&cap), MeteredHeadline::None);

        let today = NaiveDate::from_ymd_opt(2026, 3, 15).unwrap();
        assert_eq!(
            short_date(NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(), today),
            "Dec 8"
        );
        assert_eq!(
            short_date(NaiveDate::from_ymd_opt(2027, 1, 5).unwrap(), today),
            "Jan 5, 2027"
        );
        assert_eq!(short_model_id("kimi-code/k3"), "k3");
    }

    #[test]
    fn table_col_widths_fit_within_narrow_available_width() {
        let (total, w_model, w1, w5, w24) = table_col_widths(160.0, true);
        assert_eq!(total, 160.0);
        assert!((w_model + w1 + w5 + w24 - total).abs() < 0.01);
        assert!(w_model >= 48.0);
    }

    #[test]
    fn draw_card_compact_narrow_overflow_keeps_card_rect_and_font_fallback() {
        use crate::model::{CardRow, ModelUsage};

        let b = Bucket {
            model_id: "claude-5h".into(),
            provider: "claude".into(),
            account: Some("user@example.com".into()),
            display_name: "5-hour rolling window".into(),
            window_label: None,
            tier_type: "periodic_fixed".into(),
            capacity: Capacity {
                used_pct: 42.5,
                reset_in_seconds: 3600,
                ..Default::default()
            },
            waste_risk: "MODERATE".into(),
            waste_score: 0.0,
            routing_priority: 10,
            last_updated: String::new(),
            unavailable: false,
            unavailable_reason: None,
            info_only: false,
            notes: None,
            renewal: None,
            reset_credits: vec![mk_credit("rc1", Some("2026-05-01T00:00:00Z"))],
        };
        let group = CardGroup {
            key: "claude:".into(),
            provider: "claude".into(),
            account: Some("user@example.com".into()),
            title: "Very Long Provider Name".into(),
            sort_label: "Very Long Provider Name".into(),
            palette: "orange".into(),
            console_url: Some("https://console.anthropic.com".into()),
            rows: vec![CardRow {
                bucket: b.clone(),
                label: "5-hour rolling window".into(),
            }],
            all_buckets: vec![b],
        };
        let models = ProviderModels {
            provider: "claude".into(),
            catalog: (0..12).map(|i| format!("model-{i}")).collect(),
            usage: vec![ModelUsage {
                model: "model-0".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut catalog_open = true;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let view = CardView {
                    group: &group,
                    spec: None,
                    top: None,
                    models: Some(&models),
                    compact: true,
                    width: 210.0,
                    height: 220.0,
                    dragging: false,
                    drop_target: false,
                    alias: None,
                    footer: true,
                    ghost: false,
                    dials: false,
                    alert_used_pct: None,
                };
                let resp = draw_card(ui, view, &mut catalog_open, |ui| {
                    let _ = ui.allocate_exact_size(egui::vec2(72.0, 20.0), Sense::click());
                    let _ = ui.allocate_exact_size(egui::vec2(24.0, 22.0), Sense::click());
                });
                assert_eq!(resp.rect.size(), egui::vec2(210.0, 220.0));
            });
        });
    }

    #[test]
    fn ghost_card_renders_in_tooltip_area() {
        let b = Bucket {
            model_id: "5h".into(),
            provider: "claude".into(),
            account: None,
            display_name: "5h".into(),
            window_label: Some("5h".into()),
            tier_type: "periodic_fixed".into(),
            capacity: Capacity::default(),
            waste_risk: "NONE".into(),
            waste_score: 0.0,
            routing_priority: 10,
            last_updated: String::new(),
            unavailable: false,
            unavailable_reason: None,
            info_only: false,
            notes: None,
            renewal: None,
            reset_credits: Vec::new(),
        };
        let group = CardGroup {
            key: "claude".into(),
            provider: "claude".into(),
            account: None,
            title: "Claude".into(),
            sort_label: "Claude".into(),
            palette: "orange".into(),
            console_url: Some("https://console.anthropic.com".into()),
            rows: vec![crate::model::CardRow {
                bucket: b.clone(),
                label: "5-hour rolling window".into(),
            }],
            all_buckets: vec![b],
        };
        let ctx = egui::Context::default();
        let mut catalog_open = false;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::Area::new(egui::Id::new("test_ghost"))
                .order(egui::Order::Tooltip)
                .interactable(false)
                .fixed_pos(egui::pos2(24.0, 32.0))
                .show(ctx, |ui| {
                    let view = CardView {
                        group: &group,
                        spec: None,
                        top: None,
                        models: None,
                        compact: true,
                        width: 210.0,
                        height: 220.0,
                        dragging: false,
                        drop_target: false,
                        alias: None,
                        footer: true,
                        ghost: true,
                        dials: false,
                        alert_used_pct: None,
                    };
                    let resp = draw_card(ui, view, &mut catalog_open, |ui| {
                        let _ = ui.allocate_exact_size(egui::vec2(72.0, 20.0), Sense::click());
                        let _ = ui.allocate_exact_size(egui::vec2(24.0, 22.0), Sense::click());
                    });
                    assert_eq!(resp.rect.size(), egui::vec2(210.0, 220.0));
                });
        });
    }
}
