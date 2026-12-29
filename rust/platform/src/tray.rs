//! The tray: a notification-area icon on Windows, a menu bar extra on macOS
//! (no Dock icon) and a StatusNotifierItem on Linux, all with one menu.
//!
//! `run` blocks the calling thread (the main thread on Windows and macOS)
//! until Quit is chosen or `stop` is set by the daemon.
//! shortcut: the spec's one-time Windows Firewall note is a log line for now.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct TrayConfig {
    /// `http://127.0.0.1:<port>/`
    pub url: String,
    /// The daemon executable that Launch at Login starts.
    pub daemon_exe: PathBuf,
    /// Allow LAN Connections and Copy Read-only Link.
    pub lan: LanControl,
}

/// How the tray reads and flips LAN mode, owned by the server.
pub struct LanControl {
    pub is_on: Box<dyn Fn() -> bool + Send + Sync>,
    pub set: Box<dyn Fn(bool) -> Result<(), String> + Send + Sync>,
    /// The read-only link to the primary LAN address, while LAN is on.
    pub read_link: Box<dyn Fn() -> Option<String> + Send + Sync>,
}

/// Flip LAN mode and return what it now is.
fn toggle_lan(cfg: &TrayConfig) -> bool {
    let want = !(cfg.lan.is_on)();
    if let Err(e) = (cfg.lan.set)(want) {
        eprintln!("tray: Allow LAN Connections: {e}");
    } else if want && cfg!(windows) {
        println!("tray: LAN on. Windows Firewall may ask to allow llmquotad on private networks; that needs an administrator.");
    }
    (cfg.lan.is_on)()
}

fn copy_read_link(cfg: &TrayConfig) {
    if let Some(link) = (cfg.lan.read_link)() {
        if let Err(e) = crate::copy_text(&link) {
            eprintln!("tray: cannot copy the read-only link: {e}");
        }
    }
}

/// The dashboard's Remote access settings, where the admin link and both
/// resets sit next to their warnings (so the tray needs no dialogs).
fn open_remote_access(cfg: &TrayConfig) {
    let url = format!("{}#remote-access", cfg.url);
    if let Err(e) = crate::open_url(&url) {
        eprintln!("tray: cannot open {url}: {e}");
    }
}

pub const TITLE: &str = "LLM Quota Dashboard";

fn open_browser(cfg: &TrayConfig) {
    if let Err(e) = crate::open_url(&cfg.url) {
        eprintln!("tray: cannot open {}: {e}", cfg.url);
    }
}

fn open_sibling_client(name: &str) {
    match crate::sibling_exe(name) {
        Some(exe) => {
            if let Err(e) = crate::spawn_detached(&exe, &[]) {
                eprintln!("tray: cannot start {}: {e}", exe.display());
            }
        }
        None => eprintln!("tray: {name} is not next to llmquotad"),
    }
}

/// Flip Launch at Login and return what the OS now says.
fn toggle_autostart(cfg: &TrayConfig) -> bool {
    let res = if crate::autostart::is_enabled() { crate::autostart::disable() } else { crate::autostart::enable(&cfg.daemon_exe) };
    if let Err(e) = res {
        eprintln!("tray: Launch at Login: {e}");
    }
    crate::autostart::is_enabled()
}

/// Run the tray until Quit (then `on_quit` is called) or until `stop` is set.
pub fn run(cfg: TrayConfig, stop: Arc<AtomicBool>, on_quit: impl Fn() + Send + 'static) -> Result<(), String> {
    imp::run(cfg, stop, Box::new(on_quit))
}

#[cfg(any(windows, target_os = "macos"))]
mod imp {
    use super::*;
    use std::time::{Duration, Instant};
    use tao::event::{Event, StartCause};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::platform::run_return::EventLoopExtRunReturn;
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIconBuilder};

    pub fn run(cfg: TrayConfig, stop: Arc<AtomicBool>, on_quit: Box<dyn Fn() + Send>) -> Result<(), String> {
        let mut el = EventLoopBuilder::new().build();
        #[cfg(target_os = "macos")]
        {
            use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
            el.set_activation_policy(ActivationPolicy::Accessory);
        }
        let open = MenuItem::new("Open in Browser", true, None);
        let app_egui = MenuItem::new("Open Rust App (egui)", crate::sibling_exe("llmquota-egui").is_some(), None);
        let app_cpp = MenuItem::new("Open C++ App (ImGui)", crate::sibling_exe("llmquota-imgui").is_some(), None);
        let lan_on = (cfg.lan.is_on)();
        let lan = CheckMenuItem::new("Allow LAN Connections", true, lan_on, None);
        let copy = MenuItem::new("Copy Read-only Link", lan_on, None);
        let remote = MenuItem::new("Remote Access\u{2026}", true, None);
        let login = CheckMenuItem::new("Launch at Login", true, crate::autostart::is_enabled(), None);
        let quit = MenuItem::new("Quit", true, None);
        let menu = Menu::new();
        menu.append_items(&[&open, &app_egui, &app_cpp, &PredefinedMenuItem::separator(), &lan, &copy, &remote, &PredefinedMenuItem::separator(), &login, &PredefinedMenuItem::separator(), &quit]).map_err(|e| e.to_string())?;
        let (rgba, w, h) = crate::icon_rgba();
        let icon = Icon::from_rgba(rgba, w, h).map_err(|e| e.to_string())?;
        let mut menu = Some(menu);
        let mut icon = Some(icon);
        let mut tray = None;
        let mut error = None;
        el.run_return(|event, _, cf| {
            *cf = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(250));
            if let Event::NewEvents(StartCause::Init) = event {
                // macOS wants the status item created once the loop runs.
                match TrayIconBuilder::new().with_menu(Box::new(menu.take().unwrap())).with_icon(icon.take().unwrap()).with_tooltip(TITLE).build() {
                    Ok(t) => tray = Some(t),
                    Err(e) => {
                        error = Some(e.to_string());
                        *cf = ControlFlow::Exit;
                        return;
                    }
                }
            }
            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                if ev.id == *open.id() {
                    open_browser(&cfg);
                } else if ev.id == *app_egui.id() {
                    open_sibling_client("llmquota-egui");
                } else if ev.id == *app_cpp.id() {
                    open_sibling_client("llmquota-imgui");
                } else if ev.id == *lan.id() {
                    let on = toggle_lan(&cfg);
                    lan.set_checked(on);
                    copy.set_enabled(on);
                } else if ev.id == *copy.id() {
                    copy_read_link(&cfg);
                } else if ev.id == *remote.id() {
                    open_remote_access(&cfg);
                } else if ev.id == *login.id() {
                    login.set_checked(toggle_autostart(&cfg));
                } else if ev.id == *quit.id() {
                    on_quit();
                    stop.store(true, Ordering::SeqCst);
                }
            }
            if stop.load(Ordering::SeqCst) {
                tray.take();
                *cf = ControlFlow::Exit;
            }
        });
        error.map_or(Ok(()), Err)
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::*;
    use ksni::blocking::TrayMethods;
    use ksni::menu::{CheckmarkItem, MenuItem, StandardItem};
    use std::time::Duration;

    struct Tray {
        cfg: TrayConfig,
        stop: Arc<AtomicBool>,
        on_quit: Box<dyn Fn() + Send>,
        icon: ksni::Icon,
    }

    impl ksni::Tray for Tray {
        fn id(&self) -> String {
            "llmquota".into()
        }
        fn title(&self) -> String {
            TITLE.into()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            vec![self.icon.clone()]
        }
        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip { title: TITLE.into(), ..Default::default() }
        }
        fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
            open_browser(&self.cfg);
        }
        fn menu(&self) -> Vec<MenuItem<Self>> {
            vec![
                StandardItem { label: "Open in Browser".into(), activate: Box::new(|t: &mut Self, _: Option<String>| open_browser(&t.cfg)), ..Default::default() }.into(),
                StandardItem {
                    label: "Open Rust App (egui)".into(),
                    enabled: crate::sibling_exe("llmquota-egui").is_some(),
                    activate: Box::new(|_: &mut Self, _: Option<String>| open_sibling_client("llmquota-egui")),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: "Open C++ App (ImGui)".into(),
                    enabled: crate::sibling_exe("llmquota-imgui").is_some(),
                    activate: Box::new(|_: &mut Self, _: Option<String>| open_sibling_client("llmquota-imgui")),
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                CheckmarkItem {
                    label: "Allow LAN Connections".into(),
                    checked: (self.cfg.lan.is_on)(),
                    activate: Box::new(|t: &mut Self, _: Option<String>| {
                        toggle_lan(&t.cfg);
                    }),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: "Copy Read-only Link".into(),
                    enabled: (self.cfg.lan.is_on)(),
                    activate: Box::new(|t: &mut Self, _: Option<String>| copy_read_link(&t.cfg)),
                    ..Default::default()
                }
                .into(),
                StandardItem { label: "Remote Access\u{2026}".into(), activate: Box::new(|t: &mut Self, _: Option<String>| open_remote_access(&t.cfg)), ..Default::default() }.into(),
                MenuItem::Separator,
                CheckmarkItem {
                    label: "Launch at Login".into(),
                    checked: crate::autostart::is_enabled(),
                    activate: Box::new(|t: &mut Self, _: Option<String>| {
                        toggle_autostart(&t.cfg);
                    }),
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                StandardItem {
                    label: "Quit".into(),
                    activate: Box::new(|t: &mut Self, _: Option<String>| {
                        (t.on_quit)();
                        t.stop.store(true, Ordering::SeqCst);
                    }),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    /// RGBA to the ARGB32 network byte order StatusNotifierItem wants.
    fn argb(rgba: &[u8]) -> Vec<u8> {
        rgba.chunks(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).collect()
    }

    pub fn run(cfg: TrayConfig, stop: Arc<AtomicBool>, on_quit: Box<dyn Fn() + Send>) -> Result<(), String> {
        let (rgba, w, h) = crate::icon_rgba();
        let icon = ksni::Icon { width: w as i32, height: h as i32, data: argb(&rgba) };
        // At login the panel may start after us: keep the item registered and let
        // the host pick it up when it appears, instead of failing now.
        let handle = Tray { cfg, stop: stop.clone(), on_quit, icon }.assume_sni_available(true).spawn().map_err(|e| e.to_string())?;
        while !stop.load(Ordering::SeqCst) && !handle.is_stopped() {
            std::thread::sleep(Duration::from_millis(250));
        }
        handle.shutdown().wait();
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn argb_moves_alpha_first() {
        assert_eq!(argb(&[1, 2, 3, 4]), vec![4, 1, 2, 3]);
    }
}
