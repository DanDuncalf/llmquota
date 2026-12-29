use llmquota_egui::palette;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Id, Key, Layout, Margin, Order,
    Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, WidgetInfo, WidgetType,
};
use eframe::egui::text::{LayoutJob, TextFormat};
use llmquota_egui::model::fmt_tokens;
use llmquota_egui::pulse::{
    PULSE_STACK_SPECS, PulseModelStat, PulseView, XTickAnchor, bar_segment_heights,
    catalog_label_for, fmt_axis_tick, fmt_rate, format_pulse_span, format_pulse_view,
    x_axis_ticks,
};
use std::collections::HashMap;
use std::time::Duration;

const SPARK_W: f32 = 72.0;
const SPARK_H: f32 = 20.0;
const POPUP_WIDTH: f32 = 286.0;
const POPUP_INNER_PAD: i8 = 12;
const POPUP_CHART_RESERVE: f32 = 330.0;
const LEAVE_GRACE_SECS: f64 = 0.150;

const SVG_W: f32 = 262.0;
const SVG_H: f32 = 112.0;
const CHART_TOP: f32 = 4.0;
const CHART_H: f32 = 90.0;
const AXIS_LEFT: f32 = 32.0;
const CHART_W: f32 = SVG_W - AXIS_LEFT - 2.0;
const CHART_BOTTOM: f32 = CHART_TOP + CHART_H;

#[allow(non_snake_case)]
fn SURFACE_900() -> Color32 {
    palette::rgb(0x0A, 0x0C, 0x0E)
}
#[allow(non_snake_case)]
fn SURFACE_800() -> Color32 {
    palette::rgb(0x1B, 0x1F, 0x25)
}
#[allow(non_snake_case)]
fn SURFACE_700() -> Color32 {
    palette::rgb(0x23, 0x27, 0x2E)
}
#[allow(non_snake_case)]
fn SURFACE_600() -> Color32 {
    palette::rgb(0x3A, 0x40, 0x49)
}
#[allow(non_snake_case)]
fn GRID_800() -> Color32 {
    palette::rgb(0x27, 0x27, 0x2A)
}
#[allow(non_snake_case)]
fn AXIS_700() -> Color32 {
    palette::rgb(0x3F, 0x3F, 0x46)
}
#[allow(non_snake_case)]
fn TICK_600() -> Color32 {
    palette::rgb(0x52, 0x52, 0x5B)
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

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct HoverState {
    open: bool,
    close_at: Option<f64>,
    popup_rect: Option<Rect>,
    // Prevents focus from immediately reopening the popup in the same focus session after Esc.
    esc_closed: bool,
}

impl HoverState {
    fn step(&mut self, now: f64, active_hover: bool, focused: bool, esc_pressed: bool) {
        if !focused {
            self.esc_closed = false;
        }
        if esc_pressed && self.open {
            self.open = false;
            self.close_at = None;
            self.popup_rect = None;
            self.esc_closed = focused;
            return;
        }
        if active_hover || (focused && !self.esc_closed) {
            self.open = true;
            self.close_at = None;
            return;
        }
        if self.open {
            match self.close_at {
                None => self.close_at = Some(now + LEAVE_GRACE_SECS),
                Some(t) if now >= t => {
                    self.open = false;
                    self.close_at = None;
                    self.popup_rect = None;
                }
                Some(_) => {}
            }
        }
    }
}

fn clamp_popup_pos(btn_rect: Rect, screen_rect: Rect) -> Pos2 {
    let min_x = screen_rect.left() + 8.0;
    let max_x = (screen_rect.right() - POPUP_WIDTH - 8.0).max(min_x);
    let left = btn_rect.left().clamp(min_x, max_x);

    let min_y = screen_rect.top() + 8.0;
    let max_y = (screen_rect.bottom() - POPUP_CHART_RESERVE).max(min_y);
    let top = (btn_rect.bottom() + 6.0).clamp(min_y, max_y);

    Pos2::new(left, top)
}

fn paint_stacked_bars(painter: &egui::Painter, rect: Rect, view: &PulseView, gap_ratio: f32) {
    let n = view.buckets.len().max(1) as f32;
    let width = rect.width();
    let height = rect.height();
    let unit = width / n;
    let bar_w = (unit * (1.0 - gap_ratio)).max(0.35);
    let scale = if view.peak > 0.0 {
        height / (view.peak as f32)
    } else {
        0.0
    };
    let min_segment = if height < 30.0 { 1.5 } else { 2.5 };

    for (i, b) in view.buckets.iter().enumerate() {
        if !b.total.is_finite() || b.total <= 0.0 {
            continue;
        }
        let x = rect.left() + (i as f32) * unit + (unit - bar_w) / 2.0;
        let bar_h = height.min((b.total as f32) * scale);
        let hs = bar_segment_heights(b.output, b.uncached, b.cached, bar_h, min_segment);

        let mut y = rect.bottom();
        for (idx, (_, _, rgb)) in PULSE_STACK_SPECS.iter().enumerate() {
            let hh = hs[idx];
            if hh <= 0.0 {
                continue;
            }
            let seg_top = y - hh;
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(x, seg_top), Pos2::new(x + bar_w, y)),
                CornerRadius::ZERO,
                palette::rgb(rgb[0], rgb[1], rgb[2]),
            );
            y = seg_top;
        }
    }
}

fn append_span(job: &mut LayoutJob, text: &str, size: f32, family: FontFamily, color: Color32) {
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: FontId::new(size, family),
            color,
            ..Default::default()
        },
    );
}

fn top_models(view: &PulseView) -> Vec<&PulseModelStat> {
    let mut models: Vec<&PulseModelStat> = view
        .models
        .iter()
        .filter(|m| m.total.is_finite() && m.total > 0.0)
        .collect();
    models.sort_by(|a, b| {
        b.total
            .partial_cmp(&a.total)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    models.truncate(4);
    models
}

fn effective_range_seconds(view: &PulseView) -> i64 {
    if view.range_seconds > 0 {
        view.range_seconds
    } else {
        ((view.buckets.len() as u64).saturating_mul(view.bucket_ms) / 1000).max(1) as i64
    }
}

pub fn draw_sparkline(
    ui: &mut eframe::egui::Ui,
    view: &llmquota_egui::pulse::PulseView,
    refresh_note: &str,
    labels: &std::collections::HashMap<String, String>,
) {
    if !view.totals.total.is_finite() || view.totals.total <= 0.0 {
        let state_id = ui.id().with("pulse_hover");
        ui.ctx().data_mut(|d| d.remove::<HoverState>(state_id));
        return;
    }

    let range_seconds = effective_range_seconds(view);
    let span_short = format_pulse_span(range_seconds);
    let span_label = format_pulse_view(range_seconds);
    let span_words = if range_seconds == 900 {
        "15 minutes".to_string()
    } else {
        span_label.clone()
    };

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(SPARK_W, SPARK_H), Sense::click());
    let aria_label = format!(
        "Token activity: peak {} tokens per second over the last {}",
        fmt_rate(view.peak_tok_per_sec),
        span_words
    );
    resp.widget_info(|| {
        let mut info = WidgetInfo::new(WidgetType::Button);
        info.label = Some(aria_label.clone());
        info
    });

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(2), SURFACE_900());
        paint_stacked_bars(painter, rect, view, 0.22);
        painter.rect_stroke(
            rect,
            CornerRadius::same(2),
            Stroke::new(1.0_f32, SURFACE_700()),
            StrokeKind::Inside,
        );
        if resp.has_focus() {
            painter.rect_stroke(
                rect,
                CornerRadius::same(2),
                Stroke::new(1.0_f32, palette::rgba(0x71, 0x71, 0x7A, 153)),
                StrokeKind::Outside,
            );
        }
    }

    let state_id = ui.id().with("pulse_hover");
    let popup_id: Id = ui.id().with("pulse_popup");
    let mut state = ui
        .ctx()
        .data_mut(|d| d.get_temp::<HoverState>(state_id))
        .unwrap_or_default();

    let (now, pointer_pos, esc_pressed) = ui.input(|i| {
        (
            i.time,
            i.pointer.hover_pos(),
            i.key_pressed(Key::Escape),
        )
    });
    let menu_open = ui.memory(|m| m.any_popup_open());
    if menu_open {
        state = HoverState::default();
    } else {
        let over_popup = pointer_pos.is_some_and(|p| {
            state.popup_rect.is_some_and(|rect| rect.contains(p))
                || (state.open && ui.ctx().layer_id_at(p) == Some(egui::LayerId::new(Order::Tooltip, popup_id)))
        });
        let active_hover = resp.hovered() || over_popup;
        state.step(now, active_hover, resp.has_focus(), esc_pressed);
    }

    if state.open {
        if let Some(close_at) = state.close_at {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64((close_at - now).max(0.01)));
        }
        let pos = clamp_popup_pos(rect, ui.ctx().screen_rect());
        let inner_w = POPUP_WIDTH - (POPUP_INNER_PAD as f32) * 2.0;
        let area_resp = egui::Area::new(popup_id)
            .order(Order::Tooltip)
            .fixed_pos(pos)
            .default_size(egui::vec2(POPUP_WIDTH, POPUP_CHART_RESERVE))
            .interactable(true)
            .show(ui.ctx(), |ui| {
                egui::Frame::default()
                    .fill(SURFACE_800())
                    .stroke(Stroke::new(1.0_f32, SURFACE_600()))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(POPUP_INNER_PAD))
                    .shadow(ui.style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.set_min_width(inner_w);
                        ui.set_max_width(inner_w);
                        draw_popup_contents(
                            ui,
                            view,
                            range_seconds,
                            &span_label,
                            &span_short,
                            refresh_note,
                            labels,
                        );
                    });
            });
        state.popup_rect = Some(area_resp.response.rect);
    }

    ui.ctx().data_mut(|d| {
        if state.open || state.esc_closed {
            d.insert_temp(state_id, state);
        } else {
            d.remove::<HoverState>(state_id);
        }
    });
}

fn draw_popup_contents(
    ui: &mut egui::Ui,
    view: &PulseView,
    range_seconds: i64,
    span_label: &str,
    span_short: &str,
    refresh_note: &str,
    labels: &HashMap<String, String>,
) {
    ui.spacing_mut().item_spacing.y = 0.0;

    // Header: range label left, peak rate + sqrt note right.
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("Tokens / s · last {span_label}"))
                .size(10.0)
                .color(ZINC_400()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut job = LayoutJob::default();
            append_span(&mut job, "peak ", 10.0, FontFamily::Proportional, ZINC_500());
            append_span(
                &mut job,
                &fmt_rate(view.peak_tok_per_sec),
                10.0,
                FontFamily::Monospace,
                ZINC_300(),
            );
            append_span(&mut job, " · √ split", 10.0, FontFamily::Proportional, ZINC_600());
            ui.label(job).on_hover_text(
                "Bar height is total tokens/s on a linear scale to the peak bucket; each bar splits by square-root weight so small output/uncached bands stay visible.",
            );
        });
    });

    ui.add_space(6.0);
    draw_popup_chart(ui, view, range_seconds);

    // 3-column Okabe-Ito legend with token totals & percentages.
    ui.add_space(8.0);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.columns(3, |cols| {
            for (col, (key, label, rgb)) in cols.iter_mut().zip(PULSE_STACK_SPECS.iter()) {
                col.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (swatch, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                    ui.painter().rect_filled(
                        swatch,
                        CornerRadius::same(2),
                        palette::rgb(rgb[0], rgb[1], rgb[2]),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(*label).size(10.0).color(ZINC_400()),
                        )
                        .truncate(),
                    );
                });
                let part = match *key {
                    "output" => view.totals.output,
                    "uncached" => view.totals.uncached,
                    _ => view.totals.cached,
                };
                let pct = if view.totals.total > 0.0 {
                    ((part / view.totals.total) * 100.0).round() as i64
                } else {
                    0
                };
                col.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(12.0);
                    let mut job = LayoutJob::default();
                    append_span(&mut job, &fmt_tokens(part), 10.0, FontFamily::Monospace, ZINC_200());
                    append_span(&mut job, &format!(" {pct}%"), 10.0, FontFamily::Proportional, ZINC_600());
                    ui.label(job);
                });
            }
        });
    });

    // Current rate + range total.
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let mut left = LayoutJob::default();
        append_span(&mut left, "now ", 10.0, FontFamily::Proportional, ZINC_500());
        append_span(
            &mut left,
            &fmt_rate(view.now_tok_per_sec),
            10.0,
            FontFamily::Monospace,
            ZINC_300(),
        );
        append_span(&mut left, " tok/s", 10.0, FontFamily::Proportional, ZINC_500());
        ui.label(left);

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut right = LayoutJob::default();
            append_span(
                &mut right,
                &format!("{span_short} total "),
                10.0,
                FontFamily::Proportional,
                ZINC_500(),
            );
            append_span(
                &mut right,
                &fmt_tokens(view.totals.total),
                10.0,
                FontFamily::Monospace,
                ZINC_300(),
            );
            ui.label(right);
        });
    });

    if !refresh_note.is_empty() {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(refresh_note).size(10.0).color(ZINC_600()));
    }

    let models = top_models(view);
    if !models.is_empty() {
        ui.add_space(8.0);
        let div_rect = ui.available_rect_before_wrap();
        ui.painter().line_segment(
            [
                Pos2::new(div_rect.left(), div_rect.top()),
                Pos2::new(div_rect.right(), div_rect.top()),
            ],
            Stroke::new(1.0_f32, palette::rgba(0x23, 0x27, 0x2E, 153)),
        );
        ui.add_space(8.0);

        let per_sec = (view.bucket_ms.max(1) as f64) / 1000.0;
        for (idx, m) in models.iter().enumerate() {
            if idx > 0 {
                ui.add_space(2.0);
            }
            let rate_txt = format!("{} · {}/s", fmt_tokens(m.total), fmt_rate(m.peak / per_sec));
            let label = catalog_label_for(labels, &m.model);
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 14.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.label(
                        egui::RichText::new(rate_txt)
                            .size(10.0)
                            .family(FontFamily::Monospace)
                            .color(ZINC_300()),
                    );
                    ui.add_space(8.0);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(label).size(10.0).color(ZINC_400()),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&m.model);
                    });
                },
            );
        }
    }
}

fn draw_popup_chart(ui: &mut egui::Ui, view: &PulseView, range_seconds: i64) {
    let (svg_rect, _) = ui.allocate_exact_size(Vec2::new(SVG_W, SVG_H), Sense::hover());
    if !ui.is_rect_visible(svg_rect) {
        return;
    }

    let painter = ui.painter();
    let ox = svg_rect.left();
    let oy = svg_rect.top();
    let chart_rect = Rect::from_min_size(
        Pos2::new(ox + AXIS_LEFT, oy + CHART_TOP),
        Vec2::new(CHART_W, CHART_H),
    );
    painter.rect_filled(chart_rect, CornerRadius::same(2), SURFACE_900());

    if view.peak > 0.0 {
        for frac in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
            let y = oy + CHART_BOTTOM - frac * CHART_H;
            if frac > 0.0 {
                painter.line_segment(
                    [Pos2::new(ox + AXIS_LEFT, y), Pos2::new(ox + AXIS_LEFT + CHART_W, y)],
                    Stroke::new(0.75_f32, GRID_800()),
                );
            }
            painter.line_segment(
                [Pos2::new(ox + AXIS_LEFT - 3.0, y), Pos2::new(ox + AXIS_LEFT, y)],
                Stroke::new(0.75_f32, TICK_600()),
            );
            painter.text(
                Pos2::new(ox + AXIS_LEFT - 5.0, y),
                Align2::RIGHT_CENTER,
                fmt_axis_tick(view.peak_tok_per_sec * (frac as f64), view.peak_tok_per_sec),
                FontId::proportional(7.5),
                ZINC_400(),
            );
        }
        painter.text(
            Pos2::new(ox + 1.0, oy + CHART_BOTTOM),
            Align2::LEFT_CENTER,
            "tok/s",
            FontId::proportional(7.0),
            ZINC_500(),
        );
    }

    for t in x_axis_ticks(range_seconds) {
        let x = ox + AXIS_LEFT + t.frac * CHART_W;
        if t.frac > 0.0 && t.frac < 1.0 {
            painter.line_segment(
                [Pos2::new(x, oy + CHART_TOP), Pos2::new(x, oy + CHART_BOTTOM)],
                Stroke::new(0.75_f32, GRID_800()),
            );
        }
        painter.line_segment(
            [Pos2::new(x, oy + CHART_BOTTOM), Pos2::new(x, oy + CHART_BOTTOM + 2.0)],
            Stroke::new(0.75_f32, TICK_600()),
        );
        let anchor = match t.anchor {
            XTickAnchor::Start => Align2::LEFT_BOTTOM,
            XTickAnchor::Middle => Align2::CENTER_BOTTOM,
            XTickAnchor::End => Align2::RIGHT_BOTTOM,
        };
        painter.text(
            Pos2::new(x, oy + SVG_H - 1.0),
            anchor,
            t.label,
            FontId::proportional(8.0),
            ZINC_500(),
        );
    }

    paint_stacked_bars(painter, chart_rect, view, 0.18);

    painter.rect_stroke(
        chart_rect,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, SURFACE_700()),
        StrokeKind::Inside,
    );

    painter.line_segment(
        [
            Pos2::new(ox + AXIS_LEFT, oy + CHART_BOTTOM),
            Pos2::new(ox + AXIS_LEFT + CHART_W, oy + CHART_BOTTOM),
        ],
        Stroke::new(0.75_f32, AXIS_700()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use llmquota_egui::pulse::PulseTotals;

    #[test]
    fn hover_grace_keeps_popup_open_until_150ms_elapsed() {
        let mut s = HoverState::default();
        s.step(1.000, true, false, false);
        assert!(s.open);
        assert_eq!(s.close_at, None);

        // Leave sparkline across gap -> arms 150ms timer.
        s.step(1.050, false, false, false);
        assert!(s.open);
        assert_eq!(s.close_at, Some(1.050 + LEAVE_GRACE_SECS));

        // Still open at +100ms, then re-entering popup cancels timer.
        s.step(1.150, false, false, false);
        assert!(s.open);
        s.step(1.180, true, false, false);
        assert!(s.open);
        assert_eq!(s.close_at, None);

        // Leave popup and wait full 150ms -> closes.
        s.step(2.000, false, false, false);
        assert!(s.open);
        s.step(2.150, false, false, false);
        assert!(!s.open);
        assert_eq!(s.close_at, None);
    }

    #[test]
    fn esc_closes_focused_popup_until_blur() {
        let mut s = HoverState::default();
        s.step(1.0, false, true, false);
        assert!(s.open);

        s.step(1.1, false, true, true);
        assert!(!s.open);
        // Remains closed while focus stays on the button.
        s.step(1.2, false, true, false);
        assert!(!s.open);

        // Blurring and re-focusing opens again.
        s.step(1.3, false, false, false);
        s.step(1.4, false, true, false);
        assert!(s.open);
    }

    #[test]
    fn clamp_popup_pos_keeps_popup_within_screen_margins() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 400.0));
        let near_right_bottom = Rect::from_min_size(Pos2::new(320.0, 360.0), Vec2::new(72.0, 20.0));
        let pos = clamp_popup_pos(near_right_bottom, screen);
        assert_eq!(pos.x, 400.0 - POPUP_WIDTH - 8.0);
        assert_eq!(pos.y, 400.0 - POPUP_CHART_RESERVE);
    }

    #[test]
    fn top_models_sorts_descending_and_caps_at_four() {
        let view = PulseView {
            buckets: vec![],
            models: vec![
                PulseModelStat { model: "a".into(), total: 10.0, ..Default::default() },
                PulseModelStat { model: "b".into(), total: 0.0, ..Default::default() },
                PulseModelStat { model: "c".into(), total: 50.0, ..Default::default() },
                PulseModelStat { model: "d".into(), total: 30.0, ..Default::default() },
                PulseModelStat { model: "e".into(), total: 40.0, ..Default::default() },
                PulseModelStat { model: "f".into(), total: 20.0, ..Default::default() },
            ],
            peak: 0.0,
            peak_tok_per_sec: 0.0,
            now_tok_per_sec: 0.0,
            totals: PulseTotals::default(),
            bucket_ms: 15_000,
            range_seconds: 900,
        };
        let ids: Vec<&str> = top_models(&view).into_iter().map(|m| m.model.as_str()).collect();
        assert_eq!(ids, vec!["c", "e", "d", "f"]);
    }

    #[test]
    fn effective_range_seconds_prefers_configured_range_over_bucket_len() {
        use llmquota_egui::pulse::PulseBucketStat;

        let view = PulseView {
            buckets: vec![PulseBucketStat::default(); 75],
            models: vec![],
            peak: 0.0,
            peak_tok_per_sec: 0.0,
            now_tok_per_sec: 0.0,
            totals: PulseTotals::default(),
            bucket_ms: 15_000,
            range_seconds: 900,
        };
        assert_eq!(effective_range_seconds(&view), 900);

        let fallback = PulseView {
            range_seconds: 0,
            ..view
        };
        assert_eq!(effective_range_seconds(&fallback), 1125);
    }

    #[test]
    fn popup_model_list_does_not_fill_the_available_height() {
        let view = PulseView {
            models: (1..=4).map(|n| PulseModelStat {
                model: format!("model-{n}"),
                total: 100.0,
                ..Default::default()
            }).collect(),
            ..llmquota_egui::pulse::build_pulse_view(&[], 15_000, 60)
        };
        egui::__run_test_ui(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(262.0, 800.0),
                Layout::top_down(Align::Min),
                |ui| {
                    let top = ui.cursor().top();
                    draw_popup_contents(ui, &view, 900, "15 min", "15m", "Refreshing every 20s", &HashMap::new());
                    assert!(ui.cursor().top() - top < POPUP_CHART_RESERVE);
                },
            );
        });
    }
}
