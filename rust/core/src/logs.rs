//! The daemon's log files: `llmquotad-YYYY-MM-DD_HH-MM-SS.log` in the data
//! folder, one file per period (`hours`), at most `keep` files. Old files go
//! only when a new one is made, oldest first by the date in their names.

use jiff::civil::DateTime;
use std::path::{Path, PathBuf};

pub const PREFIX: &str = "llmquotad-";
pub const SUFFIX: &str = ".log";
const FORMAT: &str = "%Y-%m-%d_%H-%M-%S";

pub const KEEP_DEFAULT: i64 = 3;
pub const KEEP_MIN: f64 = 1.0;
pub const KEEP_MAX: f64 = 100.0;
pub const HOURS_DEFAULT: i64 = 24;
pub const HOURS_MIN: f64 = 1.0;
/// A month: 30 days.
pub const HOURS_MAX: f64 = 720.0;

/// The log settings (`logs` in settings.json).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogSettings {
    pub enabled: bool,
    pub keep: usize,
    pub hours: u32,
}

impl Default for LogSettings {
    fn default() -> Self {
        LogSettings { enabled: true, keep: KEEP_DEFAULT as usize, hours: HOURS_DEFAULT as u32 }
    }
}

/// The file name for a log started at `at`.
pub fn file_name(at: DateTime) -> String {
    format!("{PREFIX}{}{SUFFIX}", at.strftime(FORMAT))
}

/// When a log file's name says it started; None for any other file.
pub fn parse_name(name: &str) -> Option<DateTime> {
    let mid = name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
    DateTime::strptime(FORMAT, mid).ok()
}

/// Every log file in `dir`, oldest first by the date in its name.
pub fn list(dir: &Path) -> Vec<(DateTime, PathBuf)> {
    let mut out: Vec<(DateTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name();
            let at = parse_name(name.to_str()?)?;
            e.file_type().ok()?.is_file().then(|| (at, e.path()))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    out
}

/// Delete the oldest log files until at most `keep` are left. Returns the
/// files it could not delete.
pub fn prune(dir: &Path, keep: usize) -> Vec<(PathBuf, std::io::Error)> {
    let all = list(dir);
    let extra = all.len().saturating_sub(keep.max(1));
    all.into_iter()
        .take(extra)
        .filter_map(|(_, p)| std::fs::remove_file(&p).err().map(|e| (p, e)))
        .collect()
}

/// Is a log started at `start` over its `hours` at `now`?
pub fn is_due(start: DateTime, now: DateTime, hours: u32) -> bool {
    let Ok(span) = start.until(now) else { return true };
    let Ok(total) = span.total(jiff::Unit::Second) else { return true };
    total >= f64::from(hours) * 3600.0 || total < 0.0
}

/// The log to write to at `now`: the newest one if it is still in its period,
/// else None (make a new one).
pub fn current(dir: &Path, now: DateTime, hours: u32) -> Option<(DateTime, PathBuf)> {
    list(dir).pop().filter(|(at, _)| !is_due(*at, now, hours))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(s: &str) -> DateTime {
        DateTime::strptime(FORMAT, s).unwrap()
    }

    #[test]
    fn names_round_trip() {
        let at = dt("2026-12-28_18-03-09");
        assert_eq!(file_name(at), "llmquotad-2026-12-28_18-03-09.log");
        assert_eq!(parse_name(&file_name(at)), Some(at));
        for bad in ["llmquotad.log", "llmquotad.log.old", "llmquotad-2026-12-28.log", "other-2026-12-28_18-03-09.log", "llmquotad-2026-13-28_18-03-09.log"] {
            assert_eq!(parse_name(bad), None, "{bad}");
        }
    }

    #[test]
    fn due_after_its_hours() {
        let start = dt("2026-12-28_00-00-00");
        assert!(!is_due(start, dt("2026-12-28_23-59-59"), 24));
        assert!(is_due(start, dt("2026-12-29_00-00-00"), 24));
        assert!(is_due(start, dt("2026-12-28_01-00-00"), 1));
        // A clock set back: start a new log rather than write into a future one.
        assert!(is_due(start, dt("2026-12-27_12-00-00"), 24));
    }

    #[test]
    fn prune_keeps_the_newest_by_name_date() {
        let dir = std::env::temp_dir().join(format!("lq-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Written out of order, so a modified time could not sort them.
        for s in ["2026-12-27_09-00-00", "2026-12-25_09-00-00", "2026-12-28_09-00-00", "2026-12-26_09-00-00"] {
            std::fs::write(dir.join(file_name(dt(s))), "x").unwrap();
        }
        std::fs::write(dir.join("llmquotad.lock"), "1").unwrap();
        std::fs::write(dir.join("notes.log"), "keep me").unwrap();
        assert!(prune(&dir, 3).is_empty());
        let left: Vec<String> = list(&dir).iter().map(|(_, p)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(left, ["llmquotad-2026-12-26_09-00-00.log", "llmquotad-2026-12-27_09-00-00.log", "llmquotad-2026-12-28_09-00-00.log"]);
        assert!(dir.join("notes.log").exists() && dir.join("llmquotad.lock").exists(), "other files stay");
        assert_eq!(current(&dir, dt("2026-12-28_20-00-00"), 24).map(|c| c.0), Some(dt("2026-12-28_09-00-00")));
        assert_eq!(current(&dir, dt("2026-12-29_10-00-00"), 24), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
