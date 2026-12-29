//! Pure install, modify, and uninstall engine for `llmquota-setup`.
//!
//! Works offline (from a sibling bundle or `--from-dir`) or online (downloading
//! only the checked per-OS binaries from GitHub Releases).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const REPO: &str = "DanDuncalf/llmquota";

pub fn exe_ext() -> &'static str {
    if cfg!(windows) { ".exe" } else { "" }
}

pub fn platform_tag() -> &'static str {
    if cfg!(windows) {
        "windows-x64"
    } else if cfg!(target_os = "macos") {
        "macos-arm64"
    } else {
        "linux-x64"
    }
}

pub fn default_install_dir() -> PathBuf {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        var("LOCALAPPDATA")
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Programs")
            .join("LLMQuota")
    } else if cfg!(target_os = "macos") {
        var("HOME")
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Applications")
            .join("llmquota")
    } else {
        var("HOME")
            .unwrap_or_else(|| PathBuf::from("."))
            .join(".local")
            .join("share")
            .join("llmquota")
            .join("bin")
    }
}

/// If `llmquotad<ext>` sits right beside this setup executable, use offline mode.
pub fn sibling_source_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.to_path_buf();
    let daemon = dir.join(format!("llmquotad{}", exe_ext()));
    daemon.is_file().then_some(dir)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExistingInstall {
    pub daemon: bool,
    pub cli: bool,
    pub egui: bool,
    pub imgui: bool,
}

impl ExistingInstall {
    pub fn detect(dir: &Path) -> Self {
        let ext = exe_ext();
        let has = |name: &str| dir.join(format!("{name}{ext}")).is_file();
        Self {
            daemon: has("llmquotad"),
            cli: has("llmquota"),
            egui: has("llmquota-egui"),
            imgui: has("llmquota-imgui"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    pub install_dir: PathBuf,
    pub from_dir: Option<PathBuf>,
    pub version: Option<String>,
    pub cli: bool,
    pub egui: bool,
    pub imgui: bool,
    pub autostart: bool,
    pub add_path: bool,
    pub shortcuts: bool,
    pub launch: bool,
    pub open_after: bool,
}

impl Default for Options {
    fn default() -> Self {
        let install_dir = default_install_dir();
        let existing = ExistingInstall::detect(&install_dir);
        let (cli, egui, imgui) = if existing.daemon {
            (existing.cli, existing.egui, existing.imgui)
        } else {
            (true, false, false)
        };
        Self {
            install_dir,
            from_dir: sibling_source_dir(),
            version: None,
            cli,
            egui,
            imgui,
            autostart: true,
            add_path: true,
            shortcuts: true,
            launch: true,
            open_after: true,
        }
    }
}

fn hidden_cmd(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

fn run_hidden(program: &Path, args: &[&str]) -> bool {
    hidden_cmd(program).args(args).status().is_ok_and(|s| s.success())
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(path)
        .map_err(|e| format!("stat {}: {e}", path.display()))?
        .permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(path, perms)
        .map_err(|e| format!("chmod {}: {e}", path.display()))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<(), String> {
    Ok(())
}

fn copy_atomic(src: &Path, dst: &Path) -> Result<(), String> {
    let tmp = dst.with_extension("tmp-setup");
    std::fs::copy(src, &tmp)
        .map_err(|e| format!("copy {} -> {}: {e}", src.display(), tmp.display()))?;
    make_executable(&tmp)?;
    if dst.exists() {
        let _ = std::fs::remove_file(dst);
    }
    std::fs::rename(&tmp, dst)
        .map_err(|e| format!("install {}: {e}", dst.display()))?;
    Ok(())
}

fn latest_release_tag() -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let resp = ureq::get(&url)
        .set("User-Agent", "llmquota-setup")
        .call()
        .map_err(|e| format!("failed to look up latest release: {e}"))?;
    let body = resp
        .into_string()
        .map_err(|e| format!("failed to read release metadata: {e}"))?;
    let v: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| format!("invalid release JSON: {e}"))?;
    v["tag_name"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .ok_or_else(|| "release response missing tag_name".into())
}

fn download_atomic(url: &str, dst: &Path, make_exec: bool) -> Result<(), String> {
    let resp = ureq::get(url)
        .set("User-Agent", "llmquota-setup")
        .call()
        .map_err(|e| format!("download failed ({url}): {e}"))?;
    let tmp = dst.with_extension("tmp-download");
    let mut reader = resp.into_reader();
    let mut buf = Vec::new();
    reader
        .read_to_end(&mut buf)
        .map_err(|e| format!("read failed ({url}): {e}"))?;
    if buf.is_empty() {
        return Err(format!("downloaded empty file from {url}"));
    }
    std::fs::write(&tmp, &buf).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    if make_exec {
        make_executable(&tmp)?;
    }
    if dst.exists() {
        let _ = std::fs::remove_file(dst);
    }
    std::fs::rename(&tmp, dst).map_err(|e| format!("install {}: {e}", dst.display()))?;
    Ok(())
}

fn update_user_path(dir: &Path, add: bool) -> Result<(), String> {
    let dir_str = dir.to_string_lossy().to_string();
    #[cfg(windows)]
    {
        let escaped = dir_str.replace('\'', "''");
        let script = if add {
            format!(
                "$d = '{escaped}'.TrimEnd('\\'); \
                 $cur = [Environment]::GetEnvironmentVariable('Path', 'User'); if (-not $cur) {{ $cur = '' }}; \
                 $parts = $cur -split ';' | Where-Object {{ $_ -ne '' }}; \
                 if (-not ($parts | Where-Object {{ $_.TrimEnd('\\').Equals($d, [System.StringComparison]::OrdinalIgnoreCase) }})) {{ \
                   $next = if ($cur) {{ \"$cur;$d\" }} else {{ $d }}; \
                   [Environment]::SetEnvironmentVariable('Path', $next, 'User') \
                 }}"
            )
        } else {
            format!(
                "$d = '{escaped}'.TrimEnd('\\'); \
                 $cur = [Environment]::GetEnvironmentVariable('Path', 'User'); if (-not $cur) {{ exit 0 }}; \
                 $keep = @($cur -split ';' | Where-Object {{ $_ -ne '' -and -not $_.TrimEnd('\\').Equals($d, [System.StringComparison]::OrdinalIgnoreCase) }}); \
                 [Environment]::SetEnvironmentVariable('Path', ($keep -join ';'), 'User')"
            )
        };
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let status = cmd.status().map_err(|e| format!("update PATH: {e}"))?;
        if !status.success() {
            return Err("failed to update user PATH".into());
        }
        Ok(())
    }
    #[cfg(unix)]
    {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return Ok(());
        };
        let shell = std::env::var("SHELL").unwrap_or_default();
        let rc = if shell.ends_with("zsh") {
            home.join(".zshrc")
        } else {
            home.join(".bashrc")
        };
        let existing = std::fs::read_to_string(&rc).unwrap_or_default();
        let marker = format!("export PATH=\"{dir_str}:$PATH\"");
        if add {
            if !existing.contains(&dir_str) {
                let mut next = existing;
                if !next.is_empty() && !next.ends_with('\n') {
                    next.push('\n');
                }
                next.push_str(&format!("\n# LLMQuota\n{marker}\n"));
                std::fs::write(&rc, next).map_err(|e| format!("write {}: {e}", rc.display()))?;
            }
        } else if existing.contains(&marker) {
            let mut out = String::new();
            let mut skip_prev_comment = false;
            let lines: Vec<&str> = existing.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                if *line == "# LLMQuota" && lines.get(i + 1) == Some(&marker.as_str()) {
                    skip_prev_comment = true;
                    continue;
                }
                if skip_prev_comment && *line == marker {
                    skip_prev_comment = false;
                    continue;
                }
                if *line == marker {
                    continue;
                }
                out.push_str(line);
                out.push('\n');
            }
            std::fs::write(&rc, out).map_err(|e| format!("write {}: {e}", rc.display()))?;
        }
        Ok(())
    }
}

fn update_shortcuts(dir: &Path, egui: bool, imgui: bool, remove_all: bool) {
    #[cfg(windows)]
    {
        let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) else {
            return;
        };
        let menu = appdata
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("LLMQuota");
        if remove_all {
            let _ = std::fs::remove_dir_all(&menu);
            return;
        }
        let _ = std::fs::create_dir_all(&menu);
        let url_path = menu.join("LLMQuota (Web Dashboard).url");
        let _ = std::fs::write(&url_path, "[InternetShortcut]\r\nURL=http://127.0.0.1:8787\r\n");
        let mk_lnk = |name: &str, target: PathBuf| {
            let lnk = menu.join(format!("{name}.lnk"));
            let lnk_esc = lnk.to_string_lossy().replace('\'', "''");
            let tgt_esc = target.to_string_lossy().replace('\'', "''");
            let dir_esc = dir.to_string_lossy().replace('\'', "''");
            let ps = format!(
                "$ws = New-Object -ComObject WScript.Shell; \
                 $s = $ws.CreateShortcut('{lnk_esc}'); \
                 $s.TargetPath = '{tgt_esc}'; \
                 $s.WorkingDirectory = '{dir_esc}'; \
                 $s.Save()"
            );
            let mut cmd = Command::new("powershell");
            cmd.args(["-NoProfile", "-NonInteractive", "-Command", &ps])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let _ = cmd.status();
        };
        let egui_lnk = menu.join("LLMQuota (Rust UI).lnk");
        if egui && dir.join("llmquota-egui.exe").is_file() {
            mk_lnk("LLMQuota (Rust UI)", dir.join("llmquota-egui.exe"));
        } else {
            let _ = std::fs::remove_file(egui_lnk);
        }
        let imgui_lnk = menu.join("LLMQuota (C++ UI).lnk");
        if imgui && dir.join("llmquota-imgui.exe").is_file() {
            mk_lnk("LLMQuota (C++ UI)", dir.join("llmquota-imgui.exe"));
        } else {
            let _ = std::fs::remove_file(imgui_lnk);
        }
    }
    #[cfg(target_os = "linux")]
    {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return;
        };
        let apps = home.join(".local").join("share").join("applications");
        let _ = std::fs::create_dir_all(&apps);
        let egui_file = apps.join("llmquota-egui.desktop");
        if !remove_all && egui && dir.join("llmquota-egui").is_file() {
            let body = format!(
                "[Desktop Entry]\nType=Application\nName=LLMQuota (Rust UI)\nExec=\"{}\"\nTerminal=false\nCategories=Utility;Development;\n",
                dir.join("llmquota-egui").display()
            );
            let _ = std::fs::write(&egui_file, body);
        } else {
            let _ = std::fs::remove_file(&egui_file);
        }
        let imgui_file = apps.join("llmquota-imgui.desktop");
        if !remove_all && imgui && dir.join("llmquota-imgui").is_file() {
            let body = format!(
                "[Desktop Entry]\nType=Application\nName=LLMQuota (C++ UI)\nExec=\"{}\"\nTerminal=false\nCategories=Utility;Development;\n",
                dir.join("llmquota-imgui").display()
            );
            let _ = std::fs::write(&imgui_file, body);
        } else {
            let _ = std::fs::remove_file(&imgui_file);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = (dir, egui, imgui, remove_all);
    }
}

/// Run a fresh install, upgrade, or modify operation.
pub fn run_install(opts: &Options, mut progress: impl FnMut(f32, &str)) -> Result<Vec<String>, String> {
    let ext = exe_ext();
    let tag = platform_tag();
    let existing = ExistingInstall::detect(&opts.install_dir);

    std::fs::create_dir_all(&opts.install_dir)
        .map_err(|e| format!("cannot create {}: {e}", opts.install_dir.display()))?;

    let daemon_dst = opts.install_dir.join(format!("llmquotad{ext}"));
    if existing.daemon {
        progress(0.05, "Stopping existing LLMQuota daemon...");
        let _ = run_hidden(&daemon_dst, &["--stop"]);
    }

    let mut wanted: Vec<&str> = vec!["llmquotad"];
    if opts.cli {
        wanted.push("llmquota");
    }
    if opts.egui {
        wanted.push("llmquota-egui");
    }
    if opts.imgui {
        wanted.push("llmquota-imgui");
    }

    let mut installed = Vec::new();
    let total = wanted.len() as f32;

    if let Some(src_dir) = &opts.from_dir {
        if !src_dir.join(format!("llmquotad{ext}")).is_file() {
            return Err(format!("llmquotad{ext} not found in {}", src_dir.display()));
        }
        for (i, name) in wanted.iter().enumerate() {
            let fname = format!("{name}{ext}");
            let src = src_dir.join(&fname);
            let dst = opts.install_dir.join(&fname);
            if !src.is_file() {
                if *name == "llmquotad" {
                    return Err(format!("required binary missing: {}", src.display()));
                }
                progress((i as f32 + 1.0) / (total + 1.0), &format!("Skipped {fname} (not in bundle)"));
                continue;
            }
            progress((i as f32 + 0.5) / (total + 1.0), &format!("Installing {fname}..."));
            copy_atomic(&src, &dst)?;
            installed.push(fname);
        }
        for extra in ["README.md", "LICENSE", "LICENSE.md", "LICENSE.txt"] {
            let src = src_dir.join(extra);
            if src.is_file() {
                let _ = std::fs::copy(&src, opts.install_dir.join(extra));
            }
        }
        let skill_src = src_dir.join("skills").join("llmquota").join("SKILL.md");
        if skill_src.is_file() {
            let skill_dst_dir = opts.install_dir.join("skills").join("llmquota");
            let _ = std::fs::create_dir_all(&skill_dst_dir);
            let _ = std::fs::copy(&skill_src, skill_dst_dir.join("SKILL.md"));
        }
    } else {
        progress(0.1, "Checking latest LLMQuota release...");
        let rel_tag = match opts.version.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(v) if v.starts_with('v') => v.to_string(),
            Some(v) => format!("v{v}"),
            None => latest_release_tag()?,
        };
        let base = format!("https://github.com/{REPO}/releases/download/{rel_tag}");
        for (i, name) in wanted.iter().enumerate() {
            let fname = format!("{name}{ext}");
            let asset = format!("{name}-{tag}{ext}");
            let url = format!("{base}/{asset}");
            progress(0.15 + 0.65 * (i as f32 / total), &format!("Downloading {asset}..."));
            let dst = opts.install_dir.join(&fname);
            download_atomic(&url, &dst, true)?;
            installed.push(fname);
        }
        let skill_url = format!("{base}/SKILL.md");
        let skill_dst_dir = opts.install_dir.join("skills").join("llmquota");
        if std::fs::create_dir_all(&skill_dst_dir).is_ok() {
            let _ = download_atomic(&skill_url, &skill_dst_dir.join("SKILL.md"), false);
        }
    }

    // On Modify/Upgrade, remove optional binaries the user unchecked.
    if existing.daemon {
        for (name, keep) in [
            ("llmquota", opts.cli),
            ("llmquota-egui", opts.egui),
            ("llmquota-imgui", opts.imgui),
        ] {
            if !keep {
                let p = opts.install_dir.join(format!("{name}{ext}"));
                if p.is_file() {
                    progress(0.84, &format!("Removing {name}{ext}..."));
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        progress(0.86, "Clearing macOS quarantine flag...");
        let _ = hidden_cmd(Path::new("xattr"))
            .args(["-dr", "com.apple.quarantine"])
            .arg(&opts.install_dir)
            .status();
    }

    if opts.add_path {
        progress(0.89, "Updating user PATH...");
        update_user_path(&opts.install_dir, true)?;
    }

    if opts.shortcuts {
        progress(0.92, "Updating app shortcuts...");
        update_shortcuts(&opts.install_dir, opts.egui, opts.imgui, false);
    }

    if opts.autostart {
        progress(0.95, "Enabling Launch at Login...");
        let _ = run_hidden(&daemon_dst, &["--autostart", "on"]);
    } else if existing.daemon {
        let _ = run_hidden(&daemon_dst, &["--autostart", "off"]);
    }

    if opts.launch {
        progress(0.98, "Starting LLMQuota daemon...");
        let _ = run_hidden(&daemon_dst, &["--launch"]);
    }

    if opts.open_after {
        if opts.egui && opts.install_dir.join(format!("llmquota-egui{ext}")).is_file() {
            let _ = llmquota_platform::spawn_detached(&opts.install_dir.join(format!("llmquota-egui{ext}")), &[]);
        } else if opts.imgui && opts.install_dir.join(format!("llmquota-imgui{ext}")).is_file() {
            let _ = llmquota_platform::spawn_detached(&opts.install_dir.join(format!("llmquota-imgui{ext}")), &[]);
        } else {
            let _ = llmquota_platform::open_url("http://127.0.0.1:8787/");
        }
    }

    progress(1.0, "Done.");
    Ok(installed)
}

/// Remove installed binaries, shortcuts, autostart, and PATH entry.
/// User data is deleted only when `remove_data` is true.
pub fn run_uninstall(
    install_dir: &Path,
    remove_data: bool,
    mut progress: impl FnMut(f32, &str),
) -> Result<(), String> {
    let ext = exe_ext();
    let daemon = install_dir.join(format!("llmquotad{ext}"));
    if daemon.is_file() {
        progress(0.15, "Disabling Launch at Login...");
        let _ = run_hidden(&daemon, &["--autostart", "off"]);
        progress(0.35, "Stopping LLMQuota daemon...");
        let _ = run_hidden(&daemon, &["--stop"]);
    }

    progress(0.55, "Removing installed binaries...");
    for name in ["llmquotad", "llmquota", "llmquota-egui", "llmquota-imgui"] {
        let p = install_dir.join(format!("{name}{ext}"));
        if p.is_file() {
            std::fs::remove_file(&p)
                .map_err(|e| format!("cannot remove {}: {e}", p.display()))?;
        }
    }
    for extra in ["README.md", "LICENSE", "LICENSE.md", "LICENSE.txt"] {
        let _ = std::fs::remove_file(install_dir.join(extra));
    }
    let _ = std::fs::remove_dir_all(install_dir.join("skills"));

    progress(0.75, "Removing shortcuts and PATH entry...");
    update_shortcuts(install_dir, false, false, true);
    let _ = update_user_path(install_dir, false);
    // Remove install_dir only if empty.
    let _ = std::fs::remove_dir(install_dir);

    if remove_data {
        if let Some(data) = llmquota_core::paths::user_data_dir(&llmquota_core::paths::process_var) {
            progress(0.9, &format!("Removing user data ({})...", data.display()));
            if data.is_dir() {
                std::fs::remove_dir_all(&data)
                    .map_err(|e| format!("cannot remove {}: {e}", data.display()))?;
            }
        }
    }

    progress(1.0, "Uninstall complete.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("llmq-setup-{}-{}-{id}", std::process::id(), label));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_mock_bundle(src: &Path) {
        let ext = exe_ext();
        for name in ["llmquotad", "llmquota", "llmquota-egui", "llmquota-imgui"] {
            std::fs::write(src.join(format!("{name}{ext}")), format!("mock-{name}")).unwrap();
        }
        std::fs::write(src.join("README.md"), "readme").unwrap();
        let skill = src.join("skills").join("llmquota");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(skill.join("SKILL.md"), "skill").unwrap();
    }

    fn base_opts(src: &Path, dst: &Path) -> Options {
        Options {
            install_dir: dst.to_path_buf(),
            from_dir: Some(src.to_path_buf()),
            version: None,
            cli: false,
            egui: false,
            imgui: false,
            autostart: false,
            add_path: false,
            shortcuts: false,
            launch: false,
            open_after: false,
        }
    }

    #[test]
    fn offline_install_selections_and_modify_and_uninstall() {
        let root = temp_dir("matrix");
        let (src, dst) = (root.join("src"), root.join("dst"));
        std::fs::create_dir_all(&src).unwrap();
        make_mock_bundle(&src);

        // 1. Web-only
        let web = base_opts(&src, &dst);
        let res = run_install(&web, |_, _| {}).unwrap();
        let ext = exe_ext();
        assert_eq!(res, vec![format!("llmquotad{ext}")]);
        let ex = ExistingInstall::detect(&dst);
        assert!(ex.daemon && !ex.cli && !ex.egui && !ex.imgui);

        // 2. All components
        let all = Options { cli: true, egui: true, imgui: true, ..base_opts(&src, &dst) };
        let res = run_install(&all, |_, _| {}).unwrap();
        assert_eq!(res.len(), 4);
        assert!(dst.join("skills").join("llmquota").join("SKILL.md").is_file());
        let ex = ExistingInstall::detect(&dst);
        assert!(ex.daemon && ex.cli && ex.egui && ex.imgui);

        // 3. Modify: uncheck cli and egui -> both removed
        let mod_opts = Options { cli: false, egui: false, imgui: true, ..base_opts(&src, &dst) };
        run_install(&mod_opts, |_, _| {}).unwrap();
        let ex = ExistingInstall::detect(&dst);
        assert!(ex.daemon && !ex.cli && !ex.egui && ex.imgui);

        // 4. Uninstall without touching external data dir
        let fake_data = root.join("data");
        std::fs::create_dir_all(&fake_data).unwrap();
        std::fs::write(fake_data.join("state.json"), "{}").unwrap();
        run_uninstall(&dst, false, |_, _| {}).unwrap();
        assert!(!ExistingInstall::detect(&dst).daemon);
        assert!(fake_data.join("state.json").is_file());

        let _ = std::fs::remove_dir_all(root);
    }
}
