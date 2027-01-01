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

#[cfg(windows)]
fn apply_exe_icon_to_thread_windows() {
    use std::ffi::c_void;

    const IMAGE_ICON: u32 = 1;
    const LR_SHARED: u32 = 0x8000;
    const SM_CXICON: i32 = 11;
    const SM_CYICON: i32 = 12;
    const SM_CXSMICON: i32 = 49;
    const SM_CYSMICON: i32 = 50;
    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: usize = 0;
    const ICON_BIG: usize = 1;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
    }

    #[link(name = "user32")]
    extern "system" {
        fn EnumThreadWindows(
            dw_thread_id: u32,
            lpfn: Option<unsafe extern "system" fn(*mut c_void, isize) -> i32>,
            l_param: isize,
        ) -> i32;
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn LoadImageW(
            h_inst: *mut c_void,
            name: *const u16,
            r#type: u32,
            cx: i32,
            cy: i32,
            fu_load: u32,
        ) -> *mut c_void;
        fn SendMessageW(h_wnd: *mut c_void, msg: u32, w_param: usize, l_param: isize) -> isize;
    }

    struct Icons {
        big: *mut c_void,
        small: *mut c_void,
    }

    unsafe extern "system" fn enum_cb(hwnd: *mut c_void, l_param: isize) -> i32 {
        let icons = &*(l_param as *const Icons);
        if !icons.big.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG, icons.big as isize);
        }
        if !icons.small.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL, icons.small as isize);
        }
        1
    }

    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        if hinst.is_null() {
            return;
        }
        let big = LoadImageW(
            hinst,
            1usize as *const u16,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_SHARED,
        );
        let small = LoadImageW(
            hinst,
            1usize as *const u16,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        );
        if big.is_null() && small.is_null() {
            return;
        }
        let icons = Icons { big, small };
        EnumThreadWindows(GetCurrentThreadId(), Some(enum_cb), &icons as *const Icons as isize);
    }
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
    let watch_data = follow.clone();
    let watch_prefs = prefs_path.clone();
    let handle = spawn_worker_for(start, daemon, daemon_error, follow);
    // Back where the window was when it last closed (kept in this
    // computer's prefs, like its size).
    let mut viewport = eframe::egui::ViewportBuilder::default().with_inner_size([460.0, 600.0]).with_icon(window_icon());
    if let Some([x, y]) = prefs.window_pos {
        viewport = viewport.with_position([x as f32, y as f32]);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let res = eframe::run_native(
        "LLMQuota",
        options,
        Box::new(move |cc| {
            #[cfg(windows)]
            apply_exe_icon_to_thread_windows();
            theme::setup_fonts_and_theme(&cc.egui_ctx);
            // Close cleanly when this computer's daemon signals shutdown and
            // this window is attached to it (before the daemon exits).
            if let Some(data_dir) = watch_data.clone() {
                let ctx = cc.egui_ctx.clone();
                let prefs_file = watch_prefs.clone();
                std::thread::spawn(move || {
                    let notice = data_dir.join("shutdown-notice");
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(150));
                        let Ok(raw) = std::fs::read_to_string(&notice) else { continue };
                        let Ok(port) = raw.trim().parse::<u16>() else { continue };
                        let target = match prefs_file.as_ref().and_then(|p| llmquota_egui::prefs::load(p).active().map(|s| (s.url.clone(), s.key.clone(), s.fp.clone()))) {
                            Some((base, key, fp)) => llmquota_egui::client::Target { base, key: Some(key), fp },
                            None => llmquota_egui::client::Target::local(format!("http://127.0.0.1:{port}")),
                        };
                        // Ask the server's own /api/health so a remote URL on
                        // another machine with the same port never matches.
                        if llmquota_egui::client::query_server_shutting_down(&target) {
                            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                            ctx.request_repaint();
                        }
                        break;
                    }
                });
            }
            Ok(Box::new(app::LlmQuotaApp::new(handle, prefs_path, base_url, has_local)))
        }),
    );
    if res.is_err() {
        #[cfg(windows)]
        attach_parent_console_if_needed();
    }
    res
}
