use llmquota_egui::palette;
use eframe::egui;
use llmquota_egui::model::{host_of, palette_chip_style};
use llmquota_egui::service::open_url_detached;
use std::sync::Arc;

#[allow(non_snake_case)]
pub fn SURFACE_950() -> egui::Color32 {
    palette::rgb(0x0E, 0x10, 0x13)
}
#[allow(non_snake_case)]
pub fn SURFACE_900() -> egui::Color32 {
    palette::rgb(0x0A, 0x0C, 0x0E)
}
#[allow(non_snake_case)]
pub fn SURFACE_850() -> egui::Color32 {
    palette::rgb(0x15, 0x18, 0x1D)
}
#[allow(non_snake_case)]
pub fn SURFACE_800() -> egui::Color32 {
    palette::rgb(0x1B, 0x1F, 0x25)
}
#[allow(non_snake_case)]
pub fn SURFACE_700() -> egui::Color32 {
    palette::rgb(0x23, 0x27, 0x2E)
}
#[allow(non_snake_case)]
pub fn SURFACE_600() -> egui::Color32 {
    palette::rgb(0x3A, 0x40, 0x49)
}

#[allow(non_snake_case)]
pub fn ACCENT_400() -> egui::Color32 {
    palette::rgb(0x67, 0xE8, 0xF9)
}
#[allow(non_snake_case)]
pub fn ACCENT_500() -> egui::Color32 {
    palette::rgb(0x22, 0xD3, 0xEE)
}

#[allow(non_snake_case)]
pub fn ZINC_100() -> egui::Color32 {
    palette::rgb(0xF4, 0xF4, 0xF5)
}
#[allow(non_snake_case)]
pub fn ZINC_200() -> egui::Color32 {
    palette::rgb(0xE4, 0xE4, 0xE7)
}
#[allow(non_snake_case)]
pub fn ZINC_300() -> egui::Color32 {
    palette::rgb(0xD4, 0xD4, 0xD8)
}
#[allow(non_snake_case)]
pub fn ZINC_400() -> egui::Color32 {
    palette::rgb(0xA1, 0xA1, 0xAA)
}
#[allow(non_snake_case)]
pub fn ZINC_500() -> egui::Color32 {
    palette::rgb(0x71, 0x71, 0x7A)
}
#[allow(non_snake_case)]
pub fn ZINC_600() -> egui::Color32 {
    palette::rgb(0x52, 0x52, 0x5B)
}

#[allow(non_snake_case)]
pub fn EMERALD_300() -> egui::Color32 {
    palette::rgb(0x6E, 0xE7, 0xB7)
}
#[allow(non_snake_case)]
pub fn EMERALD_500() -> egui::Color32 {
    palette::rgb(0x10, 0xB9, 0x81)
}
#[allow(non_snake_case)]
pub fn SKY_200() -> egui::Color32 {
    palette::rgb(0xBA, 0xE6, 0xFD)
}
#[allow(non_snake_case)]
pub fn SKY_400() -> egui::Color32 {
    palette::rgb(0x38, 0xBD, 0xF8)
}
#[allow(non_snake_case)]
pub fn AMBER_300() -> egui::Color32 {
    palette::rgb(0xFC, 0xD3, 0x4D)
}
#[allow(non_snake_case)]
pub fn RED_300() -> egui::Color32 {
    palette::rgb(0xFC, 0xA5, 0xA5)
}
#[allow(non_snake_case)]
pub fn BLUE_300() -> egui::Color32 {
    palette::rgb(0x93, 0xC5, 0xFD)
}

pub fn rgb(c: [u8; 3]) -> egui::Color32 {
    palette::rgb(c[0], c[1], c[2])
}

pub fn semibold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("Semibold".into()))
}

pub fn mono_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Monospace)
}

fn load_font_bytes(paths: &[&str]) -> Option<Vec<u8>> {
    for path in paths {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(bytes);
        }
    }
    None
}

pub fn setup_fonts_and_theme(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let prop_defaults = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mono_defaults = fonts
        .families
        .get(&egui::FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let mut prop_list = Vec::new();
    if let Some(bytes) = load_font_bytes(&[r"C:\Windows\Fonts\segoeui.ttf"]) {
        fonts
            .font_data
            .insert("segoe".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
        prop_list.push("segoe".to_owned());
    }
    prop_list.extend(prop_defaults.clone());

    let mut mono_list = Vec::new();
    if let Some(bytes) = load_font_bytes(&[r"C:\Windows\Fonts\consola.ttf"]) {
        fonts
            .font_data
            .insert("consolas".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
        mono_list.push("consolas".to_owned());
    }
    mono_list.extend(mono_defaults.clone());

    if let Some(bytes) = load_font_bytes(&[r"C:\Windows\Fonts\seguiemj.ttf"]) {
        fonts
            .font_data
            .insert("segoe-emoji".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
        prop_list.push("segoe-emoji".to_owned());
        mono_list.push("segoe-emoji".to_owned());
    }

    let mut semibold_list = Vec::new();
    if let Some(bytes) = load_font_bytes(&[r"C:\Windows\Fonts\segoeuib.ttf"]) {
        fonts
            .font_data
            .insert("segoe-bold".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
        semibold_list.push("segoe-bold".to_owned());
    }
    semibold_list.extend(prop_list.clone());

    let mut mono_semibold_list = Vec::new();
    if let Some(bytes) = load_font_bytes(&[r"C:\Windows\Fonts\consolab.ttf"]) {
        fonts.font_data.insert(
            "consolas-bold".to_owned(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        mono_semibold_list.push("consolas-bold".to_owned());
    }
    mono_semibold_list.extend(mono_list.clone());

    fonts.families.insert(egui::FontFamily::Proportional, prop_list);
    fonts.families.insert(egui::FontFamily::Monospace, mono_list);
    fonts
        .families
        .insert(egui::FontFamily::Name("Semibold".into()), semibold_list);
    fonts
        .families
        .insert(egui::FontFamily::Name("MonoSemibold".into()), mono_semibold_list);
    ctx.set_fonts(fonts);

    apply_visuals(ctx, false);
}

/// Set the palette's theme and egui's own widget colors to match.
pub fn apply_visuals(ctx: &egui::Context, light: bool) {
    palette::set_light(light);
    ctx.set_theme(if light { egui::ThemePreference::Light } else { egui::ThemePreference::Dark });
    let mut visuals = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
    if light {
        visuals.popup_shadow = egui::Shadow { offset: [0, 4], blur: 12, spread: 0, color: palette::rgba(0, 0, 0, 40) };
        visuals.window_shadow = visuals.popup_shadow;
    }
    visuals.panel_fill = SURFACE_950();
    visuals.window_fill = SURFACE_800();
    visuals.extreme_bg_color = SURFACE_900();
    visuals.faint_bg_color = SURFACE_850();
    visuals.window_stroke = egui::Stroke::new(1.0_f32, SURFACE_600());
    visuals.window_corner_radius = egui::CornerRadius::same(8);
    visuals.menu_corner_radius = egui::CornerRadius::same(8);

    visuals.widgets.noninteractive.bg_fill = SURFACE_850();
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE_850();
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, SURFACE_700());
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, ZINC_400());

    visuals.widgets.inactive.bg_fill = SURFACE_800();
    visuals.widgets.inactive.weak_bg_fill = SURFACE_800();
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, SURFACE_700());
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, ZINC_300());
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = SURFACE_700();
    visuals.widgets.hovered.weak_bg_fill = SURFACE_700();
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, SURFACE_600());
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, ZINC_100());
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.active.bg_fill = SURFACE_700();
    visuals.widgets.active.weak_bg_fill = SURFACE_700();
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, ACCENT_500());
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, ZINC_100());
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(6);

    visuals.selection.bg_fill = palette::rgba(0x22, 0xD3, 0xEE, 50);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, ACCENT_500());
    ctx.set_visuals(visuals);
}

pub fn card_border_stroke() -> egui::Stroke {
    egui::Stroke::new(1.0_f32, SURFACE_700())
}

pub fn card_frame(compact: bool) -> egui::Frame {
    egui::Frame::default()
        .fill(SURFACE_850())
        .stroke(card_border_stroke())
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(if compact { 12 } else { 16 }))
}

pub fn panel_card_frame() -> egui::Frame {
    card_frame(true)
}

fn tint_over(surface: egui::Color32, [r, g, b, alpha]: [u8; 4]) -> egui::Color32 {
    surface.lerp_to_gamma(palette::rgb(r, g, b), f32::from(alpha) / 255.0)
}

fn paint_chip(
    ui: &mut egui::Ui,
    text: &str,
    font: egui::FontId,
    [bg, border, fg]: [egui::Color32; 3],
    padding: egui::Vec2,
    clickable: bool,
) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let sense = if clickable { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(galley.size() + padding * 2.0, sense);
    let brighten = |color: egui::Color32| {
        if clickable && resp.hovered() { color.gamma_multiply(1.25) } else { color }
    };
    ui.painter().rect_filled(rect, egui::CornerRadius::same(6), brighten(bg));
    ui.painter().rect_stroke(
        rect, egui::CornerRadius::same(6), egui::Stroke::new(1.0_f32, brighten(border)),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(rect.min + padding, galley, fg);
    if clickable {
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    }
    resp
}

pub fn draw_provider_chip(
    ui: &mut egui::Ui,
    label: &str,
    palette: &str,
    url: Option<&str>,
    notes: Option<&str>,
    small: bool,
) -> egui::Response {
    let style = palette_chip_style(palette);
    let colors = [
        tint_over(SURFACE_850(), style.bg_rgba),
        tint_over(SURFACE_850(), style.border_rgba),
        rgb(style.text_rgb),
    ];
    let font_size = if small { 10.0 } else { 12.0 };
    let pad = if small { egui::vec2(6.0, 1.0) } else { egui::vec2(8.0, 2.0) };
    let url = url.filter(|s| !s.is_empty());
    let resp = paint_chip(ui, label, semibold_font(font_size), colors, pad, url.is_some());

    if let Some(href) = url {
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            let _ = open_url_detached(href);
        }
        let host = host_of(Some(href));
        let tip = if host.is_empty() {
            format!("Open {label} console in a new tab")
        } else {
            format!("Open {label} — {host}")
        };
        resp.on_hover_text(tip)
    } else if let Some(n) = notes.filter(|s| !s.trim().is_empty()) {
        resp.on_hover_text(n)
    } else {
        resp
    }
}

pub fn web_text_button(
    ui: &mut egui::Ui,
    text: &str,
    active: bool,
    enabled: bool,
    corner_radius: u8,
    pad: egui::Vec2,
    tooltip: &str,
) -> egui::Response {
    let (bg, border, fg) = if active {
        (SURFACE_700(), SURFACE_700(), ZINC_100())
    } else {
        (SURFACE_800(), SURFACE_700(), ZINC_400())
    };
    let btn = egui::Button::new(egui::RichText::new(text).size(12.0).color(fg))
        .fill(bg)
        .stroke(egui::Stroke::new(1.0_f32, border))
        .corner_radius(egui::CornerRadius::same(corner_radius));
    let resp = ui
        .scope(|ui| {
            ui.style_mut().spacing.button_padding = pad;
            ui.add_enabled(enabled, btn)
        })
        .inner;
    if resp.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip)
}

pub fn web_icon_button(
    ui: &mut egui::Ui,
    active: bool,
    enabled: bool,
    tooltip: &str,
    draw_icon: impl FnOnce(&egui::Painter, egui::Rect, egui::Color32),
) -> egui::Response {
    let (bg, border, fg) = if active {
        (
            egui::Color32::from_rgba_unmultiplied(SKY_400().r(), SKY_400().g(), SKY_400().b(), 26),
            egui::Color32::from_rgba_unmultiplied(SKY_400().r(), SKY_400().g(), SKY_400().b(), 128),
            SKY_200(),
        )
    } else {
        (SURFACE_800(), SURFACE_700(), ZINC_300())
    };
    let size = egui::vec2(28.0, 28.0);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let hovered = resp.hovered() && enabled;
    let fill = if !enabled {
        bg.gamma_multiply(0.5)
    } else if hovered {
        if active {
            egui::Color32::from_rgba_unmultiplied(SKY_400().r(), SKY_400().g(), SKY_400().b(), 51)
        } else {
            SURFACE_700()
        }
    } else {
        bg
    };
    let icon_col = if !enabled {
        fg.gamma_multiply(0.5)
    } else if hovered && !active {
        ZINC_100()
    } else {
        fg
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(6), fill);
    // Paint inner border via thin inset segments so we keep egui 0.31 compatibility concise.
    let stroke = egui::Stroke::new(1.0_f32, border);
    let b = rect.shrink(0.5);
    ui.painter().line_segment([b.left_top(), b.right_top()], stroke);
    ui.painter().line_segment([b.right_top(), b.right_bottom()], stroke);
    ui.painter().line_segment([b.right_bottom(), b.left_bottom()], stroke);
    ui.painter().line_segment([b.left_bottom(), b.left_top()], stroke);

    let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(14.0, 14.0));
    draw_icon(ui.painter(), icon_rect, icon_col);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip)
}

fn cubic_pt(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    let tt = t * t;
    let uu = u * u;
    let uuu = uu * u;
    let ttt = tt * t;
    [
        uuu * p0[0] + 3.0 * uu * t * p1[0] + 3.0 * u * tt * p2[0] + ttt * p3[0],
        uuu * p0[1] + 3.0 * uu * t * p1[1] + 3.0 * u * tt * p2[1] + ttt * p3[1],
    ]
}

pub fn draw_threadbull_logo(ui: &mut egui::Ui, rect: egui::Rect, motion: LogoMotion) {
    let scale = rect.width() / 24.0;
    let map = |(x, y): (f32, f32)| egui::pos2(rect.left() + x * scale, rect.top() + y * scale);
    let stroke_w = 2.2 * scale;
    let cap_r = stroke_w * 0.5;
    let (curve, line) = logo_paths(motion.loop_, motion.wave);
    let painter = ui.painter();
    for (pts, col) in [(line, palette::rgba(0x67, 0xE8, 0xF9, 140)), (curve, ACCENT_400())] {
        let pts: Vec<egui::Pos2> = pts.into_iter().map(map).collect();
        if let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
            painter.line(pts, egui::Stroke::new(stroke_w, col));
            painter.circle_filled(first, cap_r, col);
            painter.circle_filled(last, cap_r, col);
        }
    }
}

/// The title mark's hover animation, as on threadbull.com: on hover the
/// thread starts knotted in a loop around the line and untangles while the
/// line turns into a gentle wave; on leave the wave flattens.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LogoMotion {
    pub loop_: f32,
    pub wave: f32,
    pub animating: bool,
}

pub const LOGO_UNTANGLE_SECS: f64 = 0.9;
pub const LOGO_FLATTEN_SECS: f64 = 0.35;

#[derive(Debug, Default)]
pub struct LogoAnimator {
    hover_since: Option<f64>,
    left_at: Option<f64>,
    wave_at_leave: f32,
    last: LogoMotion,
}

impl LogoAnimator {
    pub fn update(&mut self, hovered: bool, now: f64) -> LogoMotion {
        if hovered {
            let since = *self.hover_since.get_or_insert(now);
            self.left_at = None;
            let p = ((now - since) / LOGO_UNTANGLE_SECS).clamp(0.0, 1.0);
            let e = (1.0 - (1.0 - p).powi(3)) as f32;
            self.last = LogoMotion { loop_: 1.0 - e, wave: e, animating: p < 1.0 };
        } else {
            if self.hover_since.take().is_some() {
                self.left_at = Some(now);
                self.wave_at_leave = self.last.wave;
            }
            let q = self.left_at.map_or(1.0, |t| ((now - t) / LOGO_FLATTEN_SECS).clamp(0.0, 1.0));
            self.last = LogoMotion { loop_: 0.0, wave: self.wave_at_leave * (1.0 - q) as f32, animating: q < 1.0 };
        }
        self.last
    }
}

/// A stroke of the mark, in its 24x24 box.
pub type LogoPath = Vec<(f32, f32)>;

/// The mark's two strokes in its 24x24 box: the curve (M3 7 c5 0 6 10 11 10
/// 3 0 4-3 7-3, with a loop wound into its low middle while knotted) and the
/// line (y = 12, waved one full period across).
pub fn logo_paths(loop_: f32, wave: f32) -> (LogoPath, LogoPath) {
    use std::f32::consts::TAU;
    let curve = (0..=96)
        .map(|i| {
            let s = i as f32 / 96.0;
            let [mut x, mut y] = if s < 0.6 {
                cubic_pt([3.0, 7.0], [8.0, 7.0], [9.0, 17.0], [14.0, 17.0], s / 0.6)
            } else {
                cubic_pt([14.0, 17.0], [17.0, 17.0], [18.0, 14.0], [21.0, 14.0], (s - 0.6) / 0.4)
            };
            if loop_ > 0.0 && s > 0.43 && s < 0.67 {
                let w = (s - 0.43) / 0.24;
                let r = 3.4 * loop_;
                x -= r * (TAU * w).sin();
                y -= r * (1.0 - (TAU * w).cos());
            }
            (x, y)
        })
        .collect();
    let line = (0..=24)
        .map(|i| {
            let x = 3.0 + 18.0 * i as f32 / 24.0;
            (x, 12.0 - 1.4 * wave * (TAU * (x - 3.0) / 18.0).sin())
        })
        .collect();
    (curve, line)
}

/// Expand (list -> cards: arrows out) or collapse (cards -> list: arrows in).
pub fn draw_layout_icon(painter: &egui::Painter, rect: egui::Rect, expand: bool, color: egui::Color32) {
    let s = rect.width() / 24.0;
    let p = |x: f32, y: f32| egui::pos2(rect.left() + x * s, rect.top() + y * s);
    let stroke = egui::Stroke::new(2.0 * s, color);
    let segs: [[(f32, f32); 3]; 2] = if expand {
        [[(15.0, 3.0), (21.0, 3.0), (21.0, 9.0)], [(9.0, 21.0), (3.0, 21.0), (3.0, 15.0)]]
    } else {
        [[(14.0, 4.0), (14.0, 10.0), (20.0, 10.0)], [(4.0, 14.0), (10.0, 14.0), (10.0, 20.0)]]
    };
    for seg in segs {
        painter.add(egui::Shape::line(seg.iter().map(|&(x, y)| p(x, y)).collect(), stroke));
    }
    let (a, b) = if expand { ((21.0, 3.0), (14.0, 10.0)) } else { ((14.0, 10.0), (21.0, 3.0)) };
    painter.line_segment([p(a.0, a.1), p(b.0, b.1)], stroke);
    let (a, b) = if expand { ((3.0, 21.0), (10.0, 14.0)) } else { ((10.0, 14.0), (3.0, 21.0)) };
    painter.line_segment([p(a.0, a.1), p(b.0, b.1)], stroke);
}

#[cfg(test)]
mod logo_tests {
    use super::*;

    #[test]
    fn hover_knots_then_untangles_and_leave_flattens() {
        let mut a = LogoAnimator::default();
        assert_eq!(a.update(false, 0.0), LogoMotion::default());
        let m = a.update(true, 1.0);
        assert!((m.loop_ - 1.0).abs() < 1e-6 && m.animating);
        let m = a.update(true, 1.01 + LOGO_UNTANGLE_SECS);
        assert!(m.loop_.abs() < 1e-6 && (m.wave - 1.0).abs() < 1e-6 && !m.animating);
        let m = a.update(false, 3.0);
        assert!((m.wave - 1.0).abs() < 1e-6 && m.animating);
        let m = a.update(false, 3.01 + LOGO_FLATTEN_SECS);
        assert!(m.wave.abs() < 1e-6 && !m.animating);
    }

    #[test]
    fn rest_is_the_plain_mark_and_knotted_swings_back() {
        let (curve, line) = logo_paths(0.0, 0.0);
        assert_eq!(curve.first().copied(), Some((3.0, 7.0)));
        let last = curve.last().copied().unwrap();
        assert!((last.0 - 21.0).abs() < 1e-4 && (last.1 - 14.0).abs() < 1e-4);
        assert!(line.iter().all(|&(_, y)| (y - 12.0).abs() < 1e-6));
        let (k, _) = logo_paths(1.0, 0.0);
        let mid = &k[k.len() / 3..k.len() * 2 / 3];
        assert!(mid.iter().map(|p| p.0).fold(f32::MAX, f32::min) < 9.0);
    }
}

/// Settings: three slider tracks, each broken by its knob at a different
/// place (a cog at this size reads as a brightness sun).
pub fn draw_settings_icon(painter: &egui::Painter, r: egui::Rect, col: egui::Color32, _knob_fill: egui::Color32) {
    let k = r.width() / 14.0;
    for (i, knob) in [0.7_f32, 0.3, 0.55].into_iter().enumerate() {
        let y = (r.top() + r.height() * (0.18 + 0.32 * i as f32)).round() + 0.5;
        let x = (r.left() + r.width() * knob).round() + 0.5;
        let s = egui::Stroke::new(1.3 * k, col);
        painter.line_segment([egui::pos2(r.left() + k, y), egui::pos2(x - 2.0 * k, y)], s);
        painter.line_segment([egui::pos2(x + 2.0 * k, y), egui::pos2(r.right() - k, y)], s);
        painter.line_segment([egui::pos2(x, y - 2.2 * k), egui::pos2(x, y + 2.2 * k)], egui::Stroke::new(1.8 * k, col));
    }
}

/// Sort direction indicator: stacked up/down triangles on one button.
/// The active direction is solid filled; the inactive direction is outlined.
pub fn draw_sort_arrow_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    reversed: bool,
    active_col: egui::Color32,
    inactive_col: egui::Color32,
) {
    let cx = rect.center().x;
    let cy = rect.center().y;
    let hw = rect.width() * 0.28;
    let gap = rect.height() * 0.09;
    let h = rect.height() * 0.30;
    let up = vec![
        egui::pos2(cx, cy - gap - h),
        egui::pos2(cx + hw, cy - gap),
        egui::pos2(cx - hw, cy - gap),
    ];
    let down = vec![
        egui::pos2(cx, cy + gap + h),
        egui::pos2(cx + hw, cy + gap),
        egui::pos2(cx - hw, cy + gap),
    ];
    if reversed {
        painter.add(egui::Shape::convex_polygon(up, active_col, egui::Stroke::new(0.8_f32, active_col)));
        painter.add(egui::Shape::closed_line(down, egui::Stroke::new(1.2_f32, inactive_col)));
    } else {
        painter.add(egui::Shape::closed_line(up, egui::Stroke::new(1.2_f32, inactive_col)));
        painter.add(egui::Shape::convex_polygon(down, active_col, egui::Stroke::new(0.8_f32, active_col)));
    }
}

/// Theme: a circle, its right half filled.
pub fn draw_theme_icon(painter: &egui::Painter, r: egui::Rect, col: egui::Color32) {
    let c = r.center();
    let rad = r.width() * 0.42;
    let half: Vec<egui::Pos2> = (0..=16)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 16.0;
            c + egui::vec2(a.cos(), a.sin()) * rad
        })
        .collect();
    painter.add(egui::Shape::convex_polygon(half, col, egui::Stroke::NONE));
    painter.circle_stroke(c, rad, egui::Stroke::new(1.4_f32, col));
}

pub fn draw_monitor_icon(painter: &egui::Painter, r: egui::Rect, col: egui::Color32) {
    let (w, h) = (r.width(), r.height());
    let screen = egui::Rect::from_min_max(egui::pos2(r.left() + w * 0.06, r.top() + h * 0.12), egui::pos2(r.right() - w * 0.06, r.top() + h * 0.7));
    let s = egui::Stroke::new(1.4_f32, col);
    painter.rect_stroke(screen, egui::CornerRadius::same(1), s, egui::StrokeKind::Middle);
    let cx = r.center().x;
    let base = r.bottom() - h * 0.1;
    painter.line_segment([egui::pos2(cx, screen.bottom()), egui::pos2(cx, base)], s);
    painter.line_segment([egui::pos2(cx - w * 0.22, base), egui::pos2(cx + w * 0.22, base)], s);
}

pub fn draw_sun_icon(painter: &egui::Painter, r: egui::Rect, col: egui::Color32) {
    let c = r.center();
    let k = r.width() / 14.0;
    let s = egui::Stroke::new(1.4_f32, col);
    painter.circle_stroke(c, 2.8 * k, s);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let d = egui::vec2(a.cos(), a.sin());
        painter.line_segment([c + d * 4.6 * k, c + d * 6.2 * k], s);
    }
}

/// A crescent: a circle with a second one cut out of its upper right.
pub fn draw_moon_icon(painter: &egui::Painter, r: egui::Rect, col: egui::Color32) {
    use std::f32::consts::TAU;
    let c = r.center();
    let rad = r.width() * 0.4;
    let cut = c + egui::vec2(rad * 0.55, -rad * 0.45);
    let cut_r = rad * 0.8;
    let mut pts = Vec::new();
    for i in 0..=40 {
        let p = c + egui::Vec2::angled(TAU * i as f32 / 40.0) * rad;
        if (p - cut).length() >= cut_r {
            pts.push(p);
        }
    }
    for i in (0..=40).rev() {
        let p = cut + egui::Vec2::angled(TAU * i as f32 / 40.0) * cut_r;
        if (p - c).length() <= rad {
            pts.push(p);
        }
    }
    painter.add(egui::Shape::closed_line(pts, egui::Stroke::new(1.4_f32, col)));
}
