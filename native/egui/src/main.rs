mod app;

use llmquota_egui::client::spawn_worker;
use llmquota_egui::service::{find_repo_root, validate_base_url};
use std::path::PathBuf;

fn parse_args() -> (Option<PathBuf>, String) {
    let mut root: Option<String> = std::env::var("LLMQUOTA_ROOT")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let mut base = String::from("http://127.0.0.1:8787");
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--repo-root" => root = it.next(),
            "--base-url" => {
                if let Some(v) = it.next() {
                    base = v;
                }
            }
            "--help" | "-h" => {
                println!(
                    "llmquota-egui [--repo-root <path>] [--base-url http://127.0.0.1:8787]\n\
                     \x20 --repo-root  LLMQuota checkout for auto-starting scripts/service.mjs (or env LLMQUOTA_ROOT)\n\
                     \x20 --base-url   loopback API base URL (host must be 127.0.0.1, localhost or [::1])"
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }
    (root.map(PathBuf::from), base)
}

fn main() -> eframe::Result<()> {
    let (explicit_root, raw_base) = parse_args();
    let base_url = match validate_base_url(&raw_base) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("invalid --base-url '{raw_base}': {e}");
            std::process::exit(2);
        }
    };
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let exe = std::env::current_exe().unwrap_or_else(|_| cwd.join("llmquota-egui"));
    let explicit_str = explicit_root
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());
    let repo_root = find_repo_root(explicit_str.as_deref(), &cwd, &exe, &|p| p.is_file());
    let repo_error = if repo_root.is_none() {
        Some(match &explicit_str {
            Some(r) => format!("Repo root '{r}' lacks scripts/service.mjs - auto-start disabled"),
            None => "Repo root not found (pass --repo-root or set LLMQUOTA_ROOT) - auto-start disabled".into(),
        })
    } else {
        None
    };

    let handle = spawn_worker(base_url, repo_root, repo_error);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1360.0, 900.0]),
        ..Default::default()
    };
    eframe::run_native(
        "LLMQuota",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_theme(eframe::egui::ThemePreference::Dark);
            cc.egui_ctx.set_visuals(eframe::egui::Visuals::dark());
            Ok(Box::new(app::LlmQuotaApp::new(handle)))
        }),
    )
}
