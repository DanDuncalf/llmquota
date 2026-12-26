//! OS glue shared by `llmquotad`, `llmquota-app` and the `llmquota` CLI:
//! Launch at Login, opening a URL, starting the viewer and the tray.

pub mod autostart;
pub mod stop;
pub mod tray;

use std::path::Path;
use std::process::Command;

/// Open `url` with the OS opener, without a console window.
pub fn open_url(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", url]).creation_flags(0x0800_0000).spawn().map(drop)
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
}
