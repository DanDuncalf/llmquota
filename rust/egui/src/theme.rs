use eframe::egui;
use llmquota_egui::model::{host_of, palette_chip_style};
use llmquota_egui::service::open_url_detached;
use std::sync::Arc;

pub const SURFACE_950: egui::Color32 = egui::Color32::from_rgb(0x0E, 0x10, 0x13);
pub const SURFACE_900: egui::Color32 = egui::Color32::from_rgb(0x0A, 0x0C, 0x0E);
pub const SURFACE_850: egui::Color32 = egui::Color32::from_rgb(0x15, 0x18, 0x1D);
pub const SURFACE_800: egui::Color32 = egui::Color32::from_rgb(0x1B, 0x1F, 0x25);
pub const SURFACE_700: egui::Color32 = egui::Color32::from_rgb(0x23, 0x27, 0x2E);
pub const SURFACE_600: egui::Color32 = egui::Color32::from_rgb(0x3A, 0x40, 0x49);

pub const ACCENT_400: egui::Color32 = egui::Color32::from_rgb(0x67, 0xE8, 0xF9);
pub const ACCENT_500: egui::Color32 = egui::Color32::from_rgb(0x22, 0xD3, 0xEE);

pub const ZINC_100: egui::Color32 = egui::Color32::from_rgb(0xF4, 0xF4, 0xF5);
pub const ZINC_200: egui::Color32 = egui::Color32::from_rgb(0xE4, 0xE4, 0xE7);
pub const ZINC_300: egui::Color32 = egui::Color32::from_rgb(0xD4, 0xD4, 0xD8);
pub const ZINC_400: egui::Color32 = egui::Color32::from_rgb(0xA1, 0xA1, 0xAA);
pub const ZINC_500: egui::Color32 = egui::Color32::from_rgb(0x71, 0x71, 0x7A);
pub const ZINC_600: egui::Color32 = egui::Color32::from_rgb(0x52, 0x52, 0x5B);

pub const EMERALD_300: egui::Color32 = egui::Color32::from_rgb(0x6E, 0xE7, 0xB7);
pub const EMERALD_500: egui::Color32 = egui::Color32::from_rgb(0x10, 0xB9, 0x81);
pub const SKY_200: egui::Color32 = egui::Color32::from_rgb(0xBA, 0xE6, 0xFD);
pub const SKY_300: egui::Color32 = egui::Color32::from_rgb(0x7D, 0xD3, 0xFC);
pub const SKY_400: egui::Color32 = egui::Color32::from_rgb(0x38, 0xBD, 0xF8);
pub const AMBER_300: egui::Color32 = egui::Color32::from_rgb(0xFC, 0xD3, 0x4D);
pub const ORANGE_300: egui::Color32 = egui::Color32::from_rgb(0xFD, 0xBA, 0x74);
pub const RED_300: egui::Color32 = egui::Color32::from_rgb(0xFC, 0xA5, 0xA5);
pub const BLUE_300: egui::Color32 = egui::Color32::from_rgb(0x93, 0xC5, 0xFD);

pub fn rgb(c: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(c[0], c[1], c[2])
}

pub fn semibold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("Semibold".into()))
}

pub fn mono_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Monospace)
}

pub fn mono_semibold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("MonoSemibold".into()))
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

    ctx.set_theme(egui::ThemePreference::Dark);
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = SURFACE_950;
    visuals.window_fill = SURFACE_800;
    visuals.extreme_bg_color = SURFACE_900;
    visuals.faint_bg_color = SURFACE_850;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, SURFACE_600);
    visuals.window_corner_radius = egui::CornerRadius::same(8);
    visuals.menu_corner_radius = egui::CornerRadius::same(8);

    visuals.widgets.noninteractive.bg_fill = SURFACE_850;
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE_850;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, SURFACE_700);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, ZINC_400);

    visuals.widgets.inactive.bg_fill = SURFACE_800;
    visuals.widgets.inactive.weak_bg_fill = SURFACE_800;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, SURFACE_700);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, ZINC_300);
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.hovered.bg_fill = SURFACE_700;
    visuals.widgets.hovered.weak_bg_fill = SURFACE_700;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, SURFACE_600);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, ZINC_100);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(6);

    visuals.widgets.active.bg_fill = SURFACE_700;
    visuals.widgets.active.weak_bg_fill = SURFACE_700;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, ACCENT_500);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, ZINC_100);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(6);

    visuals.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(0x22, 0xD3, 0xEE, 50);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, ACCENT_500);
    ctx.set_visuals(visuals);
}

pub fn card_border_stroke() -> egui::Stroke {
    egui::Stroke::new(
        1.0_f32,
        egui::Color32::from_rgba_unmultiplied(0x23, 0x27, 0x2E, 153),
    )
}

pub fn card_frame(compact: bool) -> egui::Frame {
    egui::Frame::default()
        .fill(SURFACE_850)
        .stroke(card_border_stroke())
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(if compact { 12 } else { 16 }))
}

pub fn panel_card_frame() -> egui::Frame {
    card_frame(true)
}

pub fn draw_pill_chip(
    ui: &mut egui::Ui,
    text: &str,
    bg: egui::Color32,
    border: egui::Color32,
    fg: egui::Color32,
    font: egui::FontId,
    tooltip: Option<&str>,
) -> egui::Response {
    let colors = [
        tint_over(SURFACE_950, bg.to_srgba_unmultiplied()),
        tint_over(SURFACE_950, border.to_srgba_unmultiplied()),
        fg,
    ];
    let resp = paint_chip(ui, text, font, colors, egui::vec2(8.0, 2.0), false);
    if let Some(tip) = tooltip {
        resp.on_hover_text(tip)
    } else {
        resp
    }
}

fn tint_over(surface: egui::Color32, [r, g, b, alpha]: [u8; 4]) -> egui::Color32 {
    surface.lerp_to_gamma(egui::Color32::from_rgb(r, g, b), f32::from(alpha) / 255.0)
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
        tint_over(SURFACE_850, style.bg_rgba),
        tint_over(SURFACE_850, style.border_rgba),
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
        (SURFACE_700, SURFACE_700, ZINC_100)
    } else {
        (SURFACE_800, SURFACE_700, ZINC_400)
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
            egui::Color32::from_rgba_unmultiplied(SKY_400.r(), SKY_400.g(), SKY_400.b(), 26),
            egui::Color32::from_rgba_unmultiplied(SKY_400.r(), SKY_400.g(), SKY_400.b(), 128),
            SKY_200,
        )
    } else {
        (SURFACE_800, SURFACE_700, ZINC_300)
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
            egui::Color32::from_rgba_unmultiplied(SKY_400.r(), SKY_400.g(), SKY_400.b(), 51)
        } else {
            SURFACE_700
        }
    } else {
        bg
    };
    let icon_col = if !enabled {
        fg.gamma_multiply(0.5)
    } else if hovered && !active {
        ZINC_100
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

pub fn draw_threadbull_logo(ui: &mut egui::Ui, rect: egui::Rect) {
    let scale = rect.width() / 24.0;
    let map = |x: f32, y: f32| egui::pos2(rect.left() + x * scale, rect.top() + y * scale);
    let stroke_w = 2.2 * scale;
    let cap_r = stroke_w * 0.5;

    let mid_col = egui::Color32::from_rgba_unmultiplied(0x67, 0xE8, 0xF9, 140);
    let p_left = map(3.0, 12.0);
    let p_right = map(21.0, 12.0);
    ui.painter()
        .line_segment([p_left, p_right], egui::Stroke::new(stroke_w, mid_col));
    ui.painter().circle_filled(p_left, cap_r, mid_col);
    ui.painter().circle_filled(p_right, cap_r, mid_col);

    let mut pts = Vec::with_capacity(33);
    for i in 0..=20 {
        let t = i as f32 / 20.0;
        let [x, y] = cubic_pt([3.0, 7.0], [8.0, 7.0], [9.0, 17.0], [14.0, 17.0], t);
        pts.push(map(x, y));
    }
    for i in 1..=12 {
        let t = i as f32 / 12.0;
        let [x, y] = cubic_pt([14.0, 17.0], [17.0, 17.0], [18.0, 14.0], [21.0, 14.0], t);
        pts.push(map(x, y));
    }
    if let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
        ui.painter()
            .line(pts, egui::Stroke::new(stroke_w, ACCENT_400));
        ui.painter().circle_filled(first, cap_r, ACCENT_400);
        ui.painter().circle_filled(last, cap_r, ACCENT_400);
    }
}

pub fn draw_refresh_icon(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let s = rect.width() / 24.0;
    let map = |x: f32, y: f32| egui::pos2(rect.left() + x * s, rect.top() + y * s);
    let sw = 2.0 * s;
    let stroke = egui::Stroke::new(sw, color);

    // M19.1 17.5 A9 9 0 1 1 12.3 3 -> center (12, 12), radius 9, 0.659 rad..4.746 rad
    let start_ang = (17.5_f32 - 12.0).atan2(19.1 - 12.0);
    let end_ang = (3.0_f32 - 12.0).atan2(12.3 - 12.0) + std::f32::consts::TAU;
    let steps = 20;
    let mut arc = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = start_ang + (end_ang - start_ang) * (i as f32 / steps as f32);
        arc.push(map(12.0 + 9.0 * a.cos(), 12.0 + 9.0 * a.sin()));
    }
    if let Some(&first) = arc.first() {
        painter.circle_filled(first, sw * 0.45, color);
    }
    painter.line(arc, stroke);

    // Arrowhead: M21 3v6h-6
    let a1 = map(21.0, 3.0);
    let a2 = map(21.0, 9.0);
    let a3 = map(15.0, 9.0);
    painter.line(vec![a1, a2, a3], stroke);
}

pub fn draw_density_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    compact: bool,
    color: egui::Color32,
) {
    let s = rect.width() / 24.0;
    let tile = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        let min = egui::pos2(rect.left() + x * s, rect.top() + y * s);
        let max = egui::pos2(rect.left() + (x + w) * s, rect.top() + (y + h) * s);
        painter.rect_filled(
            egui::Rect::from_min_max(min, max),
            egui::CornerRadius::same((r * s).round().max(1.0) as u8),
            color,
        );
    };
    if compact {
        for &y in &[3.0, 9.5, 16.0] {
            for &x in &[3.0, 9.5, 16.0] {
                tile(x, y, 5.0, 5.0, 1.0);
            }
        }
    } else {
        for &y in &[3.0, 13.0] {
            for &x in &[3.0, 13.0] {
                tile(x, y, 8.0, 8.0, 1.5);
            }
        }
    }
}
