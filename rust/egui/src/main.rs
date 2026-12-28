#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod pulse_widget;
mod servers_ui;
mod settings_menu;
mod theme;

use llmquota_egui::client::spawn_worker_for;
use llmquota_egui::service::{find_daemon, validate_base_url};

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

struct Args {
    daemon: Option<String>,
    base: String,
    /// `--base-url` was given: use it as is, never endpoint.json.
    base_given: bool,
}

fn parse_args() -> Args {
    let mut daemon: Option<String> = std::env::var("LLMQUOTAD").ok().filter(|s| !s.trim().is_empty());
    let mut base = String::from("http://127.0.0.1:8787");
    let mut base_given = false;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--daemon" => daemon = it.next(),
            "--base-url" => {
                if let Some(v) = it.next() {
                    base = v;
                    base_given = true;
                }
            }
            "--help" | "-h" => {
                #[cfg(windows)]
                attach_parent_console_if_needed();
                println!(
                    "llmquota-egui [--daemon <path>] [--base-url http://127.0.0.1:8787]\n\
                     \x20 --daemon     llmquotad to start when the API is offline (or env LLMQUOTAD; default: next to this exe)\n\
                     \x20 --base-url   loopback API base URL (host must be 127.0.0.1, localhost or [::1])"
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }
    Args { daemon, base, base_given }
}

/// The window's icon on its title bar and taskbar: Ferris the crab (CC0;
/// see assets/README.md), so the Rust app is easy to tell from the C++ one.
fn window_icon() -> std::sync::Arc<eframe::egui::IconData> {
    let logo = llmquota_egui::logos::decode_png(include_bytes!("../assets/ferris-icon.png")).expect("assets/ferris-icon.png decodes");
    std::sync::Arc::new(eframe::egui::IconData { rgba: logo.rgba, width: logo.width as u32, height: logo.height as u32 })
}

fn main() -> eframe::Result<()> {
    let args = parse_args();
    let raw_base = args.base.clone();
    let base_url = match validate_base_url(&raw_base) {
        Ok(b) => b,
        Err(e) => {
            #[cfg(windows)]
            attach_parent_console_if_needed();
            eprintln!("invalid --base-url '{raw_base}': {e}");
            std::process::exit(2);
        }
    };
    let daemon = find_daemon(args.daemon.as_deref(), llmquota_platform::sibling_exe("llmquotad"), &|p| p.is_file());
    let daemon_error = if daemon.is_none() {
        Some(match &args.daemon {
            Some(d) => format!("llmquotad not found at '{d}' - auto-start disabled"),
            None => "llmquotad not found next to this app (pass --daemon or set LLMQUOTAD) - auto-start disabled".into(),
        })
    } else {
        None
    };

    // Preferences live in the daemon's data folder, resolved the same way
    // (in a checkout that is <repo>/data, where they were before).
    let data = llmquota_core::paths::Layout::current().data;
    let prefs_path = Some(data.join("native-egui-ui.json"));
    let has_local = daemon.is_some();
    // With no --base-url, find the local daemon's port in endpoint.json.
    let (base_url, follow) = if args.base_given {
        (base_url, None)
    } else {
        let port = llmquota_platform::local_port(&data);
        (llmquota_egui::client::with_port(&base_url, port), Some(data))
    };
    // Start on the server the app will show: a remote one is never served
    // by starting (or polling) the daemon on this computer.
    let prefs = prefs_path.as_deref().map(llmquota_egui::prefs::load).unwrap_or_default();
    let start = match prefs.active() {
        Some(s) => llmquota_egui::client::Target { base: s.url.clone(), key: Some(s.key.clone()), fp: s.fp.clone() },
        None => llmquota_egui::client::Target::local(base_url.clone()),
    };
    let handle = spawn_worker_for(start, daemon, daemon_error, follow);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([460.0, 600.0]).with_icon(window_icon()),
        ..Default::default()
    };
    let res = eframe::run_native(
        "LLMQuota",
        options,
        Box::new(move |cc| {
            theme::setup_fonts_and_theme(&cc.egui_ctx);
            Ok(Box::new(app::LlmQuotaApp::new(handle, prefs_path, base_url, has_local)))
        }),
    );
    if res.is_err() {
        #[cfg(windows)]
        attach_parent_console_if_needed();
    }
    res
}
