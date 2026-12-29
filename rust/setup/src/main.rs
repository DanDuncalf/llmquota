//! `llmquota-setup` — cross-platform interactive installer for LLMQuota.
//!
//! Opens a small egui wizard where the user independently checks/unchecks:
//!   - Core daemon & Web UI (`llmquotad`) — required
//!   - CLI & agent tool (`llmquota`)
//!   - Rust native desktop UI (`llmquota-egui`)
//!   - C++ native desktop UI (`llmquota-imgui`)
//!
//! Also supports headless CLI execution via `--yes` or `--uninstall`.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod install;

use eframe::egui;
use install::{ExistingInstall, Options};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver};
use std::thread;

#[derive(Default)]
struct CliArgs {
    opts_override: Option<Options>,
    headless: bool,
    uninstall: bool,
    remove_data: bool,
    help: bool,
}

fn parse_cli(args: &[String]) -> Result<CliArgs, String> {
    let mut opts = Options::default();
    let mut cli = CliArgs::default();
    let mut has_flags = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--cli" => { opts.cli = true; has_flags = true; }
            "--no-cli" => { opts.cli = false; has_flags = true; }
            "--egui" => { opts.egui = true; has_flags = true; }
            "--no-egui" => { opts.egui = false; has_flags = true; }
            "--imgui" => { opts.imgui = true; has_flags = true; }
            "--no-imgui" => { opts.imgui = false; has_flags = true; }
            "--web-only" => { opts.cli = false; opts.egui = false; opts.imgui = false; has_flags = true; }
            "--all" => { opts.cli = true; opts.egui = true; opts.imgui = true; has_flags = true; }
            "--autostart" => { opts.autostart = true; has_flags = true; }
            "--no-autostart" => { opts.autostart = false; has_flags = true; }
            "--path" => { opts.add_path = true; has_flags = true; }
            "--no-path" => { opts.add_path = false; has_flags = true; }
            "--shortcuts" => { opts.shortcuts = true; has_flags = true; }
            "--no-shortcuts" => { opts.shortcuts = false; has_flags = true; }
            "--no-launch" => { opts.launch = false; opts.open_after = false; has_flags = true; }
            "--yes" => { cli.headless = true; has_flags = true; }
            "--uninstall" => { cli.uninstall = true; cli.headless = true; has_flags = true; }
            "--remove-data" => { cli.remove_data = true; has_flags = true; }
            "--dir" => {
                i += 1;
                opts.install_dir = PathBuf::from(args.get(i).ok_or("--dir needs a path")?);
                has_flags = true;
            }
            s if s.starts_with("--dir=") => {
                opts.install_dir = PathBuf::from(&s["--dir=".len()..]);
                has_flags = true;
            }
            "--from-dir" => {
                i += 1;
                opts.from_dir = Some(PathBuf::from(args.get(i).ok_or("--from-dir needs a path")?));
                has_flags = true;
            }
            s if s.starts_with("--from-dir=") => {
                opts.from_dir = Some(PathBuf::from(&s["--from-dir=".len()..]));
                has_flags = true;
            }
            "--version" => {
                i += 1;
                opts.version = Some(args.get(i).ok_or("--version needs a tag")?.clone());
                has_flags = true;
            }
            s if s.starts_with("--version=") => {
                opts.version = Some(s["--version=".len()..].to_string());
                has_flags = true;
            }
            "--help" | "-h" => { cli.help = true; }
            other => return Err(format!("unknown option: {other}")),
        }
        i += 1;
    }
    if has_flags {
        cli.opts_override = Some(opts);
    }
    Ok(cli)
}

enum WorkerMsg {
    Progress(f32, String),
    Done(Result<String, String>),
}

struct SetupApp {
    opts: Options,
    dir_text: String,
    existing: ExistingInstall,
    confirm_uninstall: bool,
    remove_data: bool,
    busy: bool,
    progress: f32,
    status: String,
    log: Vec<String>,
    finished_ok: bool,
    error: Option<String>,
    rx: Option<Receiver<WorkerMsg>>,
}

impl SetupApp {
    fn new(opts: Options) -> Self {
        let dir_text = opts.install_dir.to_string_lossy().to_string();
        let existing = ExistingInstall::detect(&opts.install_dir);
        Self {
            opts,
            dir_text,
            existing,
            confirm_uninstall: false,
            remove_data: false,
            busy: false,
            progress: 0.0,
            status: String::new(),
            log: Vec::new(),
            finished_ok: false,
            error: None,
            rx: None,
        }
    }

    fn start_install(&mut self, ctx: &egui::Context) {
        self.opts.install_dir = PathBuf::from(self.dir_text.trim());
        let opts = self.opts.clone();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.busy = true;
        self.finished_ok = false;
        self.error = None;
        self.progress = 0.0;
        self.log.clear();
        self.rx = Some(rx);
        thread::spawn(move || {
            let res = install::run_install(&opts, |p, msg| {
                let _ = tx.send(WorkerMsg::Progress(p, msg.to_string()));
                ctx.request_repaint();
            });
            let out = res.map(|files| format!("Installed: {}", files.join(", ")));
            let _ = tx.send(WorkerMsg::Done(out));
            ctx.request_repaint();
        });
    }

    fn start_uninstall(&mut self, ctx: &egui::Context) {
        let dir = PathBuf::from(self.dir_text.trim());
        let remove_data = self.remove_data;
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.busy = true;
        self.confirm_uninstall = false;
        self.finished_ok = false;
        self.error = None;
        self.progress = 0.0;
        self.log.clear();
        self.rx = Some(rx);
        thread::spawn(move || {
            let res = install::run_uninstall(&dir, remove_data, |p, msg| {
                let _ = tx.send(WorkerMsg::Progress(p, msg.to_string()));
                ctx.request_repaint();
            });
            let out = res.map(|()| "LLMQuota has been uninstalled.".to_string());
            let _ = tx.send(WorkerMsg::Done(out));
            ctx.request_repaint();
        });
    }

    fn poll_worker(&mut self) {
        let Some(rx) = &self.rx else { return };
        let mut done = false;
        while let Ok(msg) = rx.try_recv() {
            match msg {
                WorkerMsg::Progress(p, line) => {
                    self.progress = p;
                    self.status = line.clone();
                    if !line.is_empty() {
                        self.log.push(line);
                    }
                }
                WorkerMsg::Done(res) => {
                    done = true;
                    self.busy = false;
                    self.existing = ExistingInstall::detect(&PathBuf::from(self.dir_text.trim()));
                    match res {
                        Ok(summary) => {
                            self.progress = 1.0;
                            self.status = summary.clone();
                            self.log.push(summary);
                            self.finished_ok = true;
                        }
                        Err(e) => {
                            self.error = Some(e.clone());
                            self.status = format!("Failed: {e}");
                            self.log.push(format!("ERROR: {e}"));
                        }
                    }
                }
            }
        }
        if done {
            self.rx = None;
        }
    }
}

impl eframe::App for SetupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = egui::Color32::from_rgb(15, 17, 23);
        ctx.set_visuals(visuals);

        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(egui::Margin::same(20)))
            .show(ctx, |ui| {
                // Header
                ui.horizontal(|ui| {
                    ui.heading(egui::RichText::new("LLMQuota Setup").size(22.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mode = if self.existing.daemon { "Modify / Upgrade" } else { "Fresh install" };
                        let src = if self.opts.from_dir.is_some() { "Offline bundle" } else { "Online" };
                        ui.label(egui::RichText::new(format!("{mode} · {src}")).color(egui::Color32::from_rgb(148, 163, 184)).small());
                    });
                });
                ui.label(egui::RichText::new("Choose which UIs and tools to install. Uncheck all optional items for the Web UI only.").color(egui::Color32::from_rgb(148, 163, 184)));
                ui.add_space(12.0);

                let card = egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(24, 28, 38))
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(45, 52, 68)))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(12));

                // Components card
                card.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("Components");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_enabled(!self.busy, egui::Button::new("Select all").small()).clicked() {
                                self.opts.cli = true;
                                self.opts.egui = true;
                                self.opts.imgui = true;
                            }
                            if ui.add_enabled(!self.busy, egui::Button::new("Web only").small()).clicked() {
                                self.opts.cli = false;
                                self.opts.egui = false;
                                self.opts.imgui = false;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.add_enabled_ui(false, |ui| {
                        let mut required = true;
                        ui.checkbox(&mut required, "Core daemon & Web UI (llmquotad) — required · http://127.0.0.1:8787");
                    });
                    ui.add_enabled_ui(!self.busy, |ui| {
                        ui.checkbox(&mut self.opts.cli, "CLI & agent tool (llmquota)");
                        ui.checkbox(&mut self.opts.egui, "Rust native desktop UI (llmquota-egui)");
                        ui.checkbox(&mut self.opts.imgui, "C++ native desktop UI (llmquota-imgui)");
                    });
                });

                ui.add_space(10.0);

                // Install folder
                ui.horizontal(|ui| {
                    ui.label("Install folder:");
                    let edit = ui.add_enabled(
                        !self.busy,
                        egui::TextEdit::singleline(&mut self.dir_text).desired_width(f32::INFINITY),
                    );
                    if edit.changed() {
                        self.existing = ExistingInstall::detect(&PathBuf::from(self.dir_text.trim()));
                    }
                });

                ui.add_space(10.0);

                // Options card
                card.show(ui, |ui| {
                    ui.strong("Options");
                    ui.add_space(6.0);
                    ui.add_enabled_ui(!self.busy, |ui| {
                        ui.checkbox(&mut self.opts.autostart, "Launch at Login");
                        ui.checkbox(&mut self.opts.add_path, "Add install folder to user PATH");
                        ui.checkbox(&mut self.opts.shortcuts, "Create app shortcuts");
                        ui.checkbox(&mut self.opts.launch, "Start LLMQuota after install");
                    });
                });

                ui.add_space(12.0);

                // Progress / Status
                if self.busy || self.finished_ok || self.error.is_some() {
                    ui.add(egui::ProgressBar::new(self.progress).text(&self.status));
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .max_height(88.0)
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            for line in &self.log {
                                let color = if line.starts_with("ERROR:") {
                                    egui::Color32::from_rgb(248, 113, 113)
                                } else {
                                    egui::Color32::from_rgb(203, 213, 225)
                                };
                                ui.label(egui::RichText::new(line).monospace().small().color(color));
                            }
                        });
                    ui.add_space(8.0);
                }

                // Inline uninstall confirmation
                if self.confirm_uninstall && !self.busy {
                    card.show(ui, |ui| {
                        ui.colored_label(egui::Color32::from_rgb(251, 191, 36), "Uninstall LLMQuota from this folder?");
                        ui.checkbox(&mut self.remove_data, "Also delete user data (.env, cards, settings)");
                        ui.horizontal(|ui| {
                            if ui.button("Confirm uninstall").clicked() {
                                self.start_uninstall(ctx);
                            }
                            if ui.button("Cancel").clicked() {
                                self.confirm_uninstall = false;
                            }
                        });
                    });
                    ui.add_space(8.0);
                }

                // Bottom buttons
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        let primary = if self.existing.daemon { "Update / Apply" } else { "Install" };
                        if ui.add_enabled(!self.busy, egui::Button::new(egui::RichText::new(primary).strong())).clicked() {
                            self.start_install(ctx);
                        }
                        if self.existing.daemon && !self.confirm_uninstall {
                            if ui.add_enabled(!self.busy, egui::Button::new("Uninstall")).clicked() {
                                self.confirm_uninstall = true;
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Close").clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    });
                });
            });
    }
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_cli(&raw_args) {
        Ok(c) => c,
        Err(e) => {
            llmquota_platform::attach_parent_console();
            eprintln!("llmquota-setup: {e}");
            return ExitCode::from(2);
        }
    };
    if cli.help {
        llmquota_platform::attach_parent_console();
        println!(
            "usage: llmquota-setup [--dir <path>] [--from-dir <path>] [--version <tag>] \
             [--cli|--no-cli] [--egui|--no-egui] [--imgui|--no-imgui] [--web-only] [--all] \
             [--autostart|--no-autostart] [--path|--no-path] [--shortcuts|--no-shortcuts] \
             [--no-launch] [--uninstall [--remove-data]] [--yes]"
        );
        return ExitCode::SUCCESS;
    }

    let opts = cli.opts_override.unwrap_or_default();
    if cli.headless {
        llmquota_platform::attach_parent_console();
        let res = if cli.uninstall {
            install::run_uninstall(&opts.install_dir, cli.remove_data, |_, msg| println!("{msg}"))
                .map(|()| "Uninstall complete.".to_string())
        } else {
            install::run_install(&opts, |_, msg| println!("{msg}"))
                .map(|files| format!("Installed: {}", files.join(", ")))
        };
        return match res {
            Ok(msg) => {
                println!("{msg}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("llmquota-setup: {e}");
                ExitCode::from(1)
            }
        };
    }

    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("LLMQuota Setup")
            .with_inner_size([560.0, 500.0])
            .with_min_inner_size([460.0, 420.0]),
        ..Default::default()
    };
    match eframe::run_native("LLMQuota Setup", native, Box::new(move |_cc| Ok(Box::new(SetupApp::new(opts))))) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            llmquota_platform::attach_parent_console();
            eprintln!("llmquota-setup: GUI failed: {e}");
            ExitCode::from(1)
        }
    }
}
