use llmquota_egui::client::{Command, WorkerEvent, WorkerHandle};
use llmquota_egui::model::{
    bar_rgb, build_groups, format_reset_label, now_epoch, palette_rgb, row_note, row_value_text,
    status_kind, status_label, status_rgb, trim_num, Bucket, CardGroup, DashboardResponse,
};
use llmquota_egui::service::open_url_detached;
use eframe::egui;
use std::collections::HashSet;
use std::time::Duration;

pub fn column_count(avail_w: f32) -> usize {
    if !avail_w.is_finite() || avail_w <= 0.0 {
        return 1;
    }
    ((avail_w / 360.0).floor() as usize).clamp(1, 4)
}

pub struct LlmQuotaApp {
    handle: WorkerHandle,
    snapshot: Option<DashboardResponse>,
    groups: Vec<CardGroup>,
    status_text: String,
    ready: bool,
    notice: String,
    inflight: HashSet<String>,
}

impl LlmQuotaApp {
    pub fn new(handle: WorkerHandle) -> Self {
        Self {
            handle,
            snapshot: None,
            groups: Vec::new(),
            status_text: "Connecting to LLMQuota API on 127.0.0.1 ...".into(),
            ready: false,
            notice: String::new(),
            inflight: HashSet::new(),
        }
    }

    fn drain_events(&mut self) {
        while let Ok(ev) = self.handle.rx.try_recv() {
            match ev {
                WorkerEvent::Status { text, ready } => {
                    self.status_text = text;
                    self.ready = ready;
                }
                WorkerEvent::Snapshot(d) => {
                    self.groups = build_groups(&d.cards, &d.state.buckets);
                    self.snapshot = Some(*d);
                    self.ready = true;
                }
                WorkerEvent::ActionDone { card_id, message } => {
                    if let Some(id) = card_id {
                        self.inflight.remove(&id);
                    }
                    self.notice = message;
                }
            }
        }
    }
}

impl eframe::App for LlmQuotaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();
        ctx.request_repaint_after(Duration::from_millis(500));

        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.heading("LLMQuota");
                let st_col = if self.ready {
                    egui::Color32::from_rgb(16, 185, 129)
                } else {
                    egui::Color32::from_rgb(245, 158, 11)
                };
                ui.colored_label(st_col, self.status_text.as_str());
                if ui.button("Refresh now").clicked() {
                    let _ = self.handle.tx.send(Command::FetchNow);
                }
                if ui.button("Retry service").on_hover_text("Re-check API and spawn service.mjs immediately if offline").clicked() {
                    let _ = self.handle.tx.send(Command::RetryService);
                }
                if let Some(d) = &self.snapshot {
                    if d.state.source == "mock" {
                        ui.colored_label(egui::Color32::from_rgb(245, 158, 11), "MOCK DATA");
                    }
                    ui.weak(format!("snapshot {}", d.state.generated_at));
                }
            });

            if let Some(d) = &self.snapshot {
                let s = &d.summary;
                let groups_info = [
                    ("Available", s.available.count, [16, 185, 129]),
                    ("Backup", s.backup.count, [59, 130, 246]),
                    ("Critical", s.critical.count, [245, 158, 11]),
                    ("High", s.high.count, [249, 115, 22]),
                    ("Exhausted", s.exhausted.count, [239, 68, 68]),
                    ("Unavailable", s.unavailable.count, [113, 113, 122]),
                    ("Metered", s.metered.count, [59, 130, 246]),
                ];
                ui.horizontal_wrapped(|ui| {
                    for (i, (name, count, rgb)) in groups_info.iter().enumerate() {
                        ui.colored_label(egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]), format!("{name} {count}"));
                        if i + 1 < groups_info.len() {
                            ui.weak("|");
                        }
                    }
                });
                if let Some(top) = &d.summary.top_recommendation {
                    let free = (100.0 - top.capacity.used_pct).max(0.0);
                    let wl = top.window_label.as_deref().unwrap_or(&top.model_id);
                    ui.colored_label(
                        egui::Color32::from_rgb(110, 231, 183),
                        format!("Next pick: {} | {} | {}% free", top.display_name, wl, trim_num(free)),
                    );
                }
                if !d.alerts.is_empty() {
                    egui::CollapsingHeader::new(format!("Active alerts ({})", d.alerts.len()))
                        .default_open(true)
                        .show(ui, |ui| {
                            for a in &d.alerts {
                                ui.colored_label(
                                    egui::Color32::from_rgb(252, 211, 77),
                                    format!("- {}", a.message),
                                );
                            }
                        });
                }
            }
            if !self.notice.is_empty() {
                ui.weak(format!("Last action: {}", self.notice));
            }
            ui.add_space(4.0);
        });

        let mut refresh_req: Option<String> = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if self.groups.is_empty() {
                    ui.add_space(24.0);
                    if self.ready {
                        ui.label("Connected — no visible cards have buckets yet.");
                    } else {
                        ui.label("Waiting for LLMQuota data. If the service is not running, it is being started automatically (first scrape can take 30-60s).");
                    }
                }
                let avail_w = ui.available_width();
                let cols = column_count(avail_w);
                let card_w = ((avail_w - 12.0 * (cols as f32 - 1.0)) / cols as f32).max(320.0);
                let inner_w = (card_w - 44.0).max(280.0);
                egui::Grid::new("cards_grid")
                    .num_columns(cols)
                    .spacing([12.0, 12.0])
                    .show(ui, |ui| {
                        for (i, g) in self.groups.iter().enumerate() {
                            draw_card(ui, g, inner_w, &self.inflight, &mut refresh_req);
                            if (i + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                    });
            });
        });

        if let Some(id) = refresh_req {
            if self.handle.tx.send(Command::RefreshCard(id.clone())).is_ok() {
                self.inflight.insert(id);
            }
        }
    }
}

fn draw_card(ui: &mut egui::Ui, g: &CardGroup, inner_w: f32, inflight: &HashSet<String>, refresh_req: &mut Option<String>) {
    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                ui.horizontal_wrapped(|ui| {
                    let p = palette_rgb(&g.palette);
                    ui.colored_label(egui::Color32::from_rgb(p[0], p[1], p[2]), g.title.as_str());
                    if let Some(url) = &g.console_url {
                        if ui.small_button("Console").clicked() {
                            let _ = open_url_detached(url);
                        }
                    }
                    let busy = inflight.contains(&g.provider);
                    let label = if busy { "Scraping..." } else { "Refresh" };
                    if ui
                        .add_enabled(!busy, egui::Button::new(label).small())
                        .on_hover_text(format!("Re-scrape provider '{}'", g.provider))
                        .clicked()
                    {
                        *refresh_req = Some(g.provider.clone());
                    }
                });
                ui.separator();
                if g.rows.is_empty() {
                    ui.weak("No windows reported.");
                }
                for row in &g.rows {
                    draw_row(ui, &row.bucket, row.label.as_str(), inner_w);
                }
            });
        });
}

fn draw_row(ui: &mut egui::Ui, b: &Bucket, label: &str, inner_w: f32) {
    ui.vertical(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(label).strong());
            let st = status_kind(b);
            let sc = status_rgb(st);
            ui.colored_label(egui::Color32::from_rgb(sc[0], sc[1], sc[2]), status_label(st));
        });
        let is_plan = !b.unavailable && !b.info_only && b.tier_type != "metered";
        if is_plan {
            let pct = b.capacity.used_pct.clamp(0.0, 100.0);
            let width = inner_w;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 8.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, ui.visuals().extreme_bg_color);
            let fill_w = rect.width() * (pct / 100.0) as f32;
            if fill_w > 0.0 {
                let fr = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
                let c = bar_rgb(pct);
                ui.painter().rect_filled(fr, egui::CornerRadius::ZERO, egui::Color32::from_rgb(c[0], c[1], c[2]));
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(row_value_text(b));
            if is_plan {
                ui.weak(format!("resets {}", format_reset_label(&b.capacity, now_epoch())));
            }
            if let Some(w) = &b.capacity.limit_label {
                if !w.is_empty() {
                    ui.weak(w.as_str());
                }
            }
        });
        if let Some(note) = row_note(b) {
            ui.weak(note);
        }
        ui.separator();
    });
}

#[cfg(test)]
mod tests {
    use super::column_count;

    #[test]
    fn column_count_clamps_between_1_and_4() {
        assert_eq!(column_count(100.0), 1);
        assert_eq!(column_count(720.0), 2);
        assert_eq!(column_count(1080.0), 3);
        assert_eq!(column_count(5000.0), 4);
        assert_eq!(column_count(f32::NAN), 1);
    }
}
