#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod pulse_widget;
mod settings_menu;
mod theme;

use llmquota_egui::client::spawn_worker;
use llmquota_egui::service::{find_repo_root, validate_base_url};
use std::path::PathBuf;

#[cfg(windows)]
fn attach_parent_console_if_needed() {
    use std::ffi::c_void;

    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const FILE_TYPE_UNKNOWN: u32 = 0;

    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(dw_process_id: u32) -> i32;
        fn GetStdHandle(n_std_handle: u32) -> *mut c_void;
        fn SetStdHandle(n_std_handle: u32, h_handle: *mut c_void) -> i32;
        fn GetFileType(h_file: *mut c_void) -> u32;
    }

    unsafe fn valid_handle(h: *mut c_void) -> bool {
        !h.is_null() && (h as isize) != -1 && GetFileType(h) != FILE_TYPE_UNKNOWN
    }

    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        let err = GetStdHandle(STD_ERROR_HANDLE);
        let out_ok = valid_handle(out);
        let err_ok = valid_handle(err);
        if out_ok && err_ok {
            return;
        }
        if AttachConsole(ATTACH_PARENT_PROCESS) != 0 {
            if out_ok {
                let _ = SetStdHandle(STD_OUTPUT_HANDLE, out);
            }
            if err_ok {
                let _ = SetStdHandle(STD_ERROR_HANDLE, err);
            }
        }
    }
}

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
                #[cfg(windows)]
                attach_parent_console_if_needed();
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
            #[cfg(windows)]
            attach_parent_console_if_needed();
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

    let prefs_path = repo_root
        .as_ref()
        .map(|root| root.join("data").join("native-egui-ui.json"));
    let handle = spawn_worker(base_url, repo_root, repo_error);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1360.0, 900.0]),
        ..Default::default()
    };
    let res = eframe::run_native(
        "LLMQuota",
        options,
        Box::new(move |cc| {
            theme::setup_fonts_and_theme(&cc.egui_ctx);
            Ok(Box::new(app::LlmQuotaApp::new(handle, prefs_path)))
        }),
    );
    if res.is_err() {
        #[cfg(windows)]
        attach_parent_console_if_needed();
    }
    res
}
