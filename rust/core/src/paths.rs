//! Where the daemon finds its files (spec: Data directory).
//!
//! - root: the folder with `config/cards/` and `dist-ui/`. `LLMQUOTA_ROOT`,
//!   else the nearest ancestor of the executable that holds both (a checkout),
//!   else the executable's folder.
//! - data: `--data-dir`, then `LLMQUOTA_DATA`, then a `data/` folder next to the
//!   executable (portable mode), then `<root>/data` when root is a checkout
//!   (so a dev build and the TS server share one snapshot), then the per-user
//!   OS folder: `%LOCALAPPDATA%\llmquota`, `~/Library/Application Support/llmquota`
//!   or `$XDG_DATA_HOME/llmquota` (default `~/.local/share/llmquota`).
//! - `.env`: `QUOTA_ENV_FILE`, else `<root>/.env` in a checkout, else `<data>/.env`.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub root: PathBuf,
    pub data: PathBuf,
    pub env_file: PathBuf,
    /// Root is a source checkout (has `package.json` and `config/cards`).
    pub checkout: bool,
}

fn has_assets(dir: &Path) -> bool {
    dir.join("config").join("cards").is_dir() && dir.join("dist-ui").is_dir()
}

fn is_checkout(dir: &Path) -> bool {
    dir.join("package.json").is_file() && dir.join("config").join("cards").is_dir()
}

/// The per-user OS data folder for llmquota.
pub fn user_data_dir(var: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let non_empty = |k: &str| var(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        non_empty("LOCALAPPDATA").map(|p| p.join("llmquota"))
    } else if cfg!(target_os = "macos") {
        non_empty("HOME").map(|h| h.join("Library").join("Application Support").join("llmquota"))
    } else {
        non_empty("XDG_DATA_HOME").or_else(|| non_empty("HOME").map(|h| h.join(".local").join("share"))).map(|p| p.join("llmquota"))
    }
}

/// Resolve the layout. `exe` is the running executable; `data_flag` is `--data-dir`.
pub fn resolve(exe: &Path, data_flag: Option<&Path>, var: &dyn Fn(&str) -> Option<String>) -> Layout {
    let exe_dir = exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let root = match var("LLMQUOTA_ROOT").filter(|v| !v.is_empty()) {
        Some(r) => PathBuf::from(r),
        None => exe_dir.ancestors().find(|d| has_assets(d)).map(Path::to_path_buf).unwrap_or_else(|| exe_dir.clone()),
    };
    let checkout = is_checkout(&root);
    let data = if let Some(d) = data_flag {
        d.to_path_buf()
    } else if let Some(d) = var("LLMQUOTA_DATA").filter(|v| !v.is_empty()) {
        PathBuf::from(d)
    } else if exe_dir.join("data").is_dir() {
        exe_dir.join("data")
    } else if checkout {
        root.join("data")
    } else {
        user_data_dir(var).unwrap_or_else(|| exe_dir.join("data"))
    };
    let env_file = match var("QUOTA_ENV_FILE").filter(|v| !v.is_empty()) {
        Some(f) => PathBuf::from(f),
        None if checkout => root.join(".env"),
        None => data.join(".env"),
    };
    Layout { root, data, env_file, checkout }
}

impl Layout {
    /// Where an installed daemon unpacks its embedded UI and cards.
    pub fn unpacked_assets(&self) -> PathBuf {
        self.data.join("app").join(crate::text::APP_VERSION)
    }

    /// With no assets above the executable, use the unpacked copy when the
    /// daemon has written one. Returns true when the root changed.
    pub fn use_unpacked_assets(&mut self) -> bool {
        let unpacked = self.unpacked_assets();
        if has_assets(&self.root) || !has_assets(&unpacked) {
            return false;
        }
        self.root = unpacked;
        true
    }

    pub fn has_assets(&self) -> bool {
        has_assets(&self.root)
    }

    /// The process environment with this layout's `.env` filled in underneath.
    pub fn env(&self) -> std::collections::HashMap<String, String> {
        let mut env: std::collections::HashMap<String, String> = std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect();
        if let Ok(text) = std::fs::read_to_string(&self.env_file) {
            crate::env::merge(&mut env, &text);
        }
        env
    }

    /// The layout of the running `llmquota` or `llmquotad` (no `--data-dir`),
    /// using the daemon's unpacked assets when nothing sits above the exe.
    pub fn current() -> Layout {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("llmquota"));
        let mut l = resolve(&exe, None, &process_var);
        l.use_unpacked_assets();
        l
    }
}

/// The real process environment as a lookup.
pub fn process_var(k: &str) -> Option<String> {
    std::env::var(k).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_order() {
        let tmp = std::env::temp_dir().join(format!("llmq-paths-{}", std::process::id()));
        let repo = tmp.join("repo");
        let exe = repo.join("rust/target/release/llmquotad");
        for d in ["config/cards", "dist-ui", "rust/target/release"] {
            std::fs::create_dir_all(repo.join(d)).unwrap();
        }
        std::fs::write(repo.join("package.json"), "{}").unwrap();
        let none = |_: &str| None;
        let l = resolve(&exe, None, &none);
        assert_eq!(l.root, repo);
        assert!(l.checkout);
        assert_eq!(l.data, repo.join("data"));
        assert_eq!(l.env_file, repo.join(".env"));

        let flag = tmp.join("elsewhere");
        assert_eq!(resolve(&exe, Some(&flag), &none).data, flag);
        let env = |k: &str| (k == "LLMQUOTA_DATA").then(|| "/x/y".to_string());
        assert_eq!(resolve(&exe, None, &env).data, PathBuf::from("/x/y"));

        // An installed copy: no assets above the exe, no data/ beside it.
        let lone = tmp.join("apps/llmquotad");
        std::fs::create_dir_all(tmp.join("apps")).unwrap();
        let home = |k: &str| match k {
            "HOME" => Some("/home/u".to_string()),
            "LOCALAPPDATA" => Some("C:\\Users\\u\\AppData\\Local".to_string()),
            _ => None,
        };
        let l = resolve(&lone, None, &home);
        assert!(!l.checkout);
        assert_eq!(l.data, user_data_dir(&home).unwrap());
        assert_eq!(l.env_file, l.data.join(".env"));

        std::fs::create_dir_all(tmp.join("apps/data")).unwrap();
        assert_eq!(resolve(&lone, None, &home).data, tmp.join("apps/data"));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
