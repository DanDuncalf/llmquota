//! OS glue shared by `llmquotad`, `llmquota-app` and the `llmquota` CLI:
//! Launch at Login, opening a URL, starting the viewer and the tray.

pub mod autostart;
pub mod stop;
pub mod tray;

use std::path::Path;
use std::process::Command;

fn is_http_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// Open `url` in the default browser/handler, without a console window.
pub fn open_url(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        if !is_http_url(url) {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "only http(s) URLs can be opened"));
        }
        let verb: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        let result = unsafe { ShellExecuteW(None, PCWSTR(verb.as_ptr()), PCWSTR(wide.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        if result.0 as usize > 32 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(url).spawn().map(drop)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Command::new("xdg-open").arg(url).spawn().map(drop)
    }
}

/// Put `text` on the clipboard.
pub fn copy_text(text: &str) -> Result<(), String> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        arboard::Clipboard::new().and_then(|mut c| c.set_text(text.to_string())).map_err(|e| e.to_string())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        // The X11 and Wayland clipboards belong to a running owner; hand the
        // text to the usual tools, which keep serving it.
        use std::io::Write;
        let tools: [(&str, &[&str]); 3] = [("wl-copy", &[]), ("xclip", &["-selection", "clipboard"]), ("xsel", &["--clipboard", "--input"])];
        for (tool, args) in tools {
            let child = Command::new(tool).args(args).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
            if let Ok(mut child) = child {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(text.as_bytes());
                }
                if child.wait().is_ok_and(|s| s.success()) {
                    return Ok(());
                }
            }
        }
        Err("no clipboard tool found (install wl-clipboard or xclip)".into())
    }
}

/// Start another program detached from this one (no console, own group).
pub fn spawn_detached(exe: &Path, args: &[&str]) -> std::io::Result<()> {
    let mut cmd = Command::new(exe);
    cmd.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW
        cmd.creation_flags(0x0000_0008 | 0x0000_0200 | 0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn().map(drop)
}

/// Start `llmquotad` without waiting for it: through the Launch at Login
/// entry when there is one (so its restart policy applies), else detached
/// with `--background`. A custom data folder always starts directly, because
/// the OS entry would start the default one.
pub fn launch_daemon(daemon: &Path, data_dir: Option<&Path>) -> std::io::Result<()> {
    if data_dir.is_none() && autostart::start_now() {
        return Ok(());
    }
    let data = data_dir.map(|d| d.to_string_lossy().into_owned());
    let mut args = vec!["--background"];
    if let Some(d) = &data {
        args.extend(["--data-dir", d.as_str()]);
    }
    spawn_detached(daemon, &args)
}

/// `API_PORT`, default 8787, from an environment lookup.
pub fn api_port(var: &dyn Fn(&str) -> Option<String>) -> u16 {
    var("API_PORT").and_then(|p| p.trim().parse().ok()).unwrap_or(8787)
}

/// The port the daemon last served, from `<data>/endpoint.json`. Clients use
/// this rather than read `.env`, which holds provider keys.
pub fn endpoint_port(data: &std::path::Path) -> Option<u16> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(data.join("endpoint.json")).ok()?).ok()?;
    v["port"].as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0)
}

/// Where a local client finds the daemon: `endpoint.json`, else `API_PORT`
/// from the process environment, else 8787.
pub fn local_port(data: &std::path::Path) -> u16 {
    endpoint_port(data).unwrap_or_else(|| api_port(&|k| std::env::var(k).ok()))
}

/// A sibling executable of the running one (`llmquota-app` next to `llmquotad`).
pub fn sibling_exe(name: &str) -> Option<std::path::PathBuf> {
    let me = std::env::current_exe().ok()?;
    let p = me.parent()?.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    p.is_file().then_some(p)
}

/// The app icon as RGBA pixels, decoded from the shipped favicon.
pub fn icon_rgba() -> (Vec<u8>, u32, u32) {
    static PNG: &[u8] = include_bytes!("../../../public/favicon-32x32.png");
    let mut dec = png::Decoder::new(std::io::Cursor::new(PNG));
    dec.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = dec.read_info().expect("favicon decodes");
    let mut buf = vec![0; reader.output_buffer_size().expect("favicon size")];
    let info = reader.next_frame(&mut buf).expect("favicon frame");
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::GrayscaleAlpha => buf.chunks(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        _ => buf,
    };
    (rgba, info.width, info.height)
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_decodes_to_rgba() {
        let (px, w, h) = super::icon_rgba();
        assert_eq!((w, h), (32, 32));
        assert_eq!(px.len(), 32 * 32 * 4);
    }

    #[test]
    fn http_urls_accepted_other_schemes_rejected() {
        assert!(super::is_http_url("https://www.kimi.ai/settings/subscription?tab=quota"));
        assert!(super::is_http_url("http://127.0.0.1:8787/"));
        assert!(!super::is_http_url("javascript:alert(1)"));
        assert!(!super::is_http_url("file:///C:/Windows/win.ini"));
    }
}

/// What answers on `127.0.0.1:<port>`.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Probe {
    /// llmquota's `/api/health` shape.
    Ours,
    /// Something else holds the port.
    Other,
    Nothing,
}

/// `GET /api/health` on loopback, as the viewer and `llmquotad` check it.
pub fn probe(port: u16, timeout: std::time::Duration) -> Probe {
    use std::io::{Read, Write};
    let Ok(mut s) = std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), timeout) else { return Probe::Nothing };
    let _ = s.set_read_timeout(Some(timeout));
    let _ = s.set_write_timeout(Some(timeout));
    if s.write_all(format!("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").as_bytes()).is_err() {
        return Probe::Other;
    }
    let mut buf = Vec::new();
    let _ = s.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf);
    if text.starts_with("HTTP/1.1 200") && text.contains("\"state_present\"") && text.contains("\"card_count\"") {
        Probe::Ours
    } else {
        Probe::Other
    }
}

/// Linux: is WebKitGTK 4.1 installed? The viewer links it, so without it the
/// tray opens the browser instead. Always true elsewhere.
pub fn webview_runtime_present() -> bool {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dirs = ["/usr/lib", "/usr/lib64", "/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu", "/usr/local/lib"];
        if dirs.iter().any(|d| Path::new(d).join("libwebkit2gtk-4.1.so.0").exists()) {
            return true;
        }
        Command::new("ldconfig").arg("-p").output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("libwebkit2gtk-4.1.so.0"))
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        true
    }
}
