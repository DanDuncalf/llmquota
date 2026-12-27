//! The port the daemon serves on. When the port it wants is taken by another
//! program, the daemon rolls to the next free one and saves it in
//! `<data>/port.json`, so it keeps the same port on every start and the remote
//! links (which carry the port) stay valid. The saved port counts only while
//! the wanted port (`--port`, `API_PORT`, else 8787) is the one it was saved for.

use std::path::Path;

pub const FILE: &str = "port.json";
/// How many ports past the wanted one the daemon tries.
pub const ROLL_LIMIT: u16 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Saved {
    /// The port to serve on.
    pub port: u16,
    /// The port that was wanted when this one was chosen.
    pub wanted: u16,
    /// The user saw the port and kept it (or typed it).
    pub confirmed: bool,
}

pub fn load(data: &Path) -> Option<Saved> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(data.join(FILE)).ok()?).ok()?;
    let num = |k: &str| v[k].as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0);
    Some(Saved { port: num("port")?, wanted: num("wanted")?, confirmed: v["confirmed"].as_bool().unwrap_or(false) })
}

pub fn save(data: &Path, s: &Saved) -> std::io::Result<()> {
    let text = format!("{{\n  \"port\": {},\n  \"wanted\": {},\n  \"confirmed\": {}\n}}\n", s.port, s.wanted, s.confirmed);
    std::fs::write(data.join(FILE), text)
}

pub fn clear(data: &Path) {
    let _ = std::fs::remove_file(data.join(FILE));
}

/// Where to start: the saved port when it was saved for this wanted port.
pub fn start(wanted: u16, saved: Option<&Saved>) -> u16 {
    saved.filter(|s| s.wanted == wanted).map_or(wanted, |s| s.port)
}

/// Ports to try from `start`: it, then up to `ROLL_LIMIT` after it.
pub fn candidates(start: u16) -> impl Iterator<Item = u16> {
    (0..=ROLL_LIMIT).map_while(move |i| start.checked_add(i))
}

/// What to save after serving on `got` with `wanted` asked for. `None` means
/// the wanted port itself, so nothing is saved. A port the user already
/// confirmed stays confirmed.
pub fn after_bind(wanted: u16, got: u16, saved: Option<&Saved>) -> Option<Saved> {
    if got == wanted {
        return None;
    }
    let confirmed = saved.is_some_and(|s| s.wanted == wanted && s.port == got && s.confirmed);
    Some(Saved { port: got, wanted, confirmed })
}

/// A port the user may type: not a system port.
pub fn valid_choice(p: i64) -> Option<u16> {
    u16::try_from(p).ok().filter(|p| *p >= 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_port_counts_only_for_its_wanted_port() {
        let s = Saved { port: 8790, wanted: 8787, confirmed: true };
        assert_eq!(start(8787, Some(&s)), 8790);
        assert_eq!(start(9000, Some(&s)), 9000, "a new API_PORT or --port wins");
        assert_eq!(start(8787, None), 8787);
    }

    #[test]
    fn after_bind_keeps_confirmation_only_for_the_same_port() {
        let s = Saved { port: 8790, wanted: 8787, confirmed: true };
        assert_eq!(after_bind(8787, 8787, Some(&s)), None);
        assert_eq!(after_bind(8787, 8790, Some(&s)), Some(s));
        assert_eq!(after_bind(8787, 8791, Some(&s)), Some(Saved { port: 8791, wanted: 8787, confirmed: false }));
    }

    #[test]
    fn candidates_stop_at_the_top() {
        assert_eq!(candidates(65534).collect::<Vec<_>>(), vec![65534, 65535]);
        assert_eq!(candidates(8787).count(), 101);
    }

    #[test]
    fn round_trip() {
        let dir = std::env::temp_dir().join(format!("lq-port-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = Saved { port: 8788, wanted: 8787, confirmed: false };
        save(&dir, &s).unwrap();
        assert_eq!(load(&dir), Some(s));
        clear(&dir);
        assert_eq!(load(&dir), None);
        assert_eq!(valid_choice(80), None);
        assert_eq!(valid_choice(8788), Some(8788));
        assert_eq!(valid_choice(70000), None);
    }
}
