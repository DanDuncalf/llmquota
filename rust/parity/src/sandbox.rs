//! A throwaway copy of the TypeScript runtime with a fixture as its `data/`.
//!
//! The TS server resolves `data/`, `config/cards/` and `dist-ui/` relative to
//! its own source files, so the only way to point it at a fixture without a
//! source change is to give it its own root. `src/` is copied (not linked):
//! Node resolves ESM through real paths, and a symlinked `src/` would send it
//! back to the repo's own `data/`.

use std::collections::BTreeMap;
use std::fs::{self, FileTimes};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, UNIX_EPOCH};

/// `PARITY_NOW`: 2026-12-20T18:00:00.000Z.
pub const PARITY_NOW_MS: i64 = 1_797_789_600_000;

pub struct Sandbox {
    root: PathBuf,
    fixture: PathBuf,
}

impl Sandbox {
    pub fn new(repo: &Path, fixture: &Path) -> io::Result<Sandbox> {
        static SEQ: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "llmquota-parity-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        if root.exists() {
            fs::remove_dir_all(&root)?;
        }
        fs::create_dir_all(&root)?;
        for dir in ["src", "config", "dist-ui"] {
            copy_dir(&repo.join(dir), &root.join(dir))?;
        }
        for file in ["package.json", "tsconfig.json"] {
            fs::copy(repo.join(file), root.join(file))?;
        }
        fs::write(root.join(".env"), "")?;
        fs::create_dir_all(root.join("home"))?;
        // Pinned mtimes make express.static's Last-Modified and mtime-based ETag
        // the same on every machine and every run.
        pin_mtimes(&root.join("dist-ui"), PARITY_NOW_MS)?;
        // Only the TypeScript oracle needs node_modules (golden CI runs without Node).
        let nm = repo.join("node_modules");
        if nm.exists() {
            link_dir(&nm, &root.join("node_modules"))?;
        }
        let sb = Sandbox { root, fixture: fixture.to_path_buf() };
        sb.restore_data()?;
        Ok(sb)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn data(&self) -> PathBuf {
        self.root.join("data")
    }

    /// An empty directory to use as HOME/USERPROFILE, so no real user file is read.
    pub fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    pub fn restore_data(&self) -> io::Result<()> {
        let data = self.data();
        if data.exists() {
            fs::remove_dir_all(&data)?;
        }
        copy_dir(&self.fixture, &data)
    }

    /// Every file under `data/`, keyed by `/`-separated relative path.
    pub fn snapshot_data(&self) -> io::Result<BTreeMap<String, Vec<u8>>> {
        let mut out = BTreeMap::new();
        walk(&self.data(), &self.data(), &mut out)?;
        Ok(out)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        // The node_modules link is removed as a link, never followed.
        let nm = self.root.join("node_modules");
        if nm.symlink_metadata().is_ok() {
            let _ = remove_link(&nm);
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            walk(base, &path, out)?;
        } else {
            let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            out.insert(rel, fs::read(&path)?);
        }
    }
    Ok(())
}

pub fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

fn pin_mtimes(dir: &Path, ms: i64) -> io::Result<()> {
    let t = UNIX_EPOCH + Duration::from_millis(ms as u64);
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            pin_mtimes(&path, ms)?;
        } else {
            fs::File::options().write(true).open(&path)?.set_times(FileTimes::new().set_modified(t))?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn link_dir(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn link_dir(target: &Path, link: &Path) -> io::Result<()> {
    std::os::windows::fs::symlink_dir(target, link)
}

#[cfg(unix)]
fn remove_link(link: &Path) -> io::Result<()> {
    fs::remove_file(link)
}

#[cfg(windows)]
fn remove_link(link: &Path) -> io::Result<()> {
    fs::remove_dir(link)
}
