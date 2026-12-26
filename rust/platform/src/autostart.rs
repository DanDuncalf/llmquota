//! Launch at Login: the "LLM Quota Dashboard" logon task on Windows, the
//! `com.llmquota.daemon` LaunchAgent on macOS, and an XDG autostart entry on
//! Linux. `is_enabled` reads the OS entry itself, so the tray's check mark
//! always matches what the OS will do.

use std::path::Path;

/// Windows task name; today's TS install uses the same, so it is updated in place.
pub const TASK_NAME: &str = "LLM Quota Dashboard";
/// macOS LaunchAgent label.
pub const AGENT_LABEL: &str = "com.llmquota.daemon";

pub fn is_enabled() -> bool {
    imp::is_enabled()
}

/// Start `exe --background` at login (and, on macOS, now).
pub fn enable(exe: &Path) -> Result<(), String> {
    imp::enable(exe)
}

pub fn disable() -> Result<(), String> {
    imp::disable()
}

/// Start the daemon through the OS entry, so its restart policy applies.
/// Returns false when no entry is installed.
pub fn start_now() -> bool {
    imp::start_now()
}

#[cfg(any(target_os = "macos", test))]
fn plist(exe: &Path) -> String {
    fn esc(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    }
    let exe = esc(&exe.to_string_lossy());
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{AGENT_LABEL}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{exe}</string>
		<string>--background</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>KeepAlive</key>
	<dict>
		<key>SuccessfulExit</key>
		<false/>
	</dict>
	<key>LimitLoadToSessionType</key>
	<string>Aqua</string>
	<key>ProcessType</key>
	<string>Interactive</string>
	<key>EnvironmentVariables</key>
	<dict>
		<key>PATH</key>
		<string>/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin</string>
	</dict>
</dict>
</plist>
"#
    )
}

#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn desktop_entry(exe: &Path) -> String {
    let exe = exe.to_string_lossy();
    let quoted = if exe.contains([' ', '"', '\\']) { format!("\"{}\"", exe.replace('\\', "\\\\").replace('"', "\\\"")) } else { exe.into_owned() };
    format!(
        "[Desktop Entry]\nType=Application\nName=LLM Quota Dashboard\nComment=LLM quota daemon and tray\nExec={quoted} --background\nTerminal=false\nX-GNOME-Autostart-enabled=true\nX-GNOME-Autostart-Delay=30\n"
    )
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::path::{Path, PathBuf};

    fn entry() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("autostart").join("llmquota.desktop"))
    }

    pub fn is_enabled() -> bool {
        entry().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|t| !t.lines().any(|l| l.trim() == "Hidden=true"))
    }

    pub fn enable(exe: &Path) -> Result<(), String> {
        let p = entry().ok_or("no HOME")?;
        std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&p, super::desktop_entry(exe)).map_err(|e| e.to_string())
    }

    pub fn disable() -> Result<(), String> {
        match entry().map(std::fs::remove_file) {
            Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    pub fn start_now() -> bool {
        false
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::AGENT_LABEL;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    fn plist_path() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/LaunchAgents").join(format!("{AGENT_LABEL}.plist")))
    }

    fn domain() -> String {
        unsafe extern "C" {
            fn getuid() -> u32;
        }
        format!("gui/{}", unsafe { getuid() })
    }

    pub fn is_enabled() -> bool {
        plist_path().is_some_and(|p| p.is_file())
    }

    pub fn enable(exe: &Path) -> Result<(), String> {
        let p = plist_path().ok_or("no HOME")?;
        std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        let _ = Command::new("launchctl").args(["bootout", &format!("{}/{AGENT_LABEL}", domain())]).output();
        std::fs::write(&p, super::plist(exe)).map_err(|e| e.to_string())?;
        // Loading starts it (RunAtLoad); a running copy holds the lock, so the
        // new one exits 0 and launchd leaves it stopped until next login.
        let out = Command::new("launchctl").args(["bootstrap", &domain(), &p.to_string_lossy()]).output().map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    pub fn disable() -> Result<(), String> {
        // bootout also stops a launchd-started copy; that is Quit for it.
        let _ = Command::new("launchctl").args(["bootout", &format!("{}/{AGENT_LABEL}", domain())]).output();
        match plist_path().map(std::fs::remove_file) {
            Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    pub fn start_now() -> bool {
        is_enabled() && Command::new("launchctl").args(["kickstart", &format!("{}/{AGENT_LABEL}", domain())]).status().is_ok_and(|s| s.success())
    }
}

#[cfg(windows)]
mod imp {
    use super::TASK_NAME;
    use std::path::Path;
    use windows::core::{Interface, BSTR};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::System::TaskScheduler::*;
    use windows::Win32::Foundation::{VARIANT_FALSE, VARIANT_TRUE};
    use windows::Win32::System::Variant::VARIANT;

    fn root() -> windows::core::Result<ITaskFolder> {
        unsafe {
            // S_FALSE (already initialized) and RPC_E_CHANGED_MODE are fine here.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let svc: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            svc.Connect(&VARIANT::default(), &VARIANT::default(), &VARIANT::default(), &VARIANT::default())?;
            svc.GetFolder(&BSTR::from("\\"))
        }
    }

    fn task() -> Option<IRegisteredTask> {
        unsafe { root().ok()?.GetTask(&BSTR::from(TASK_NAME)).ok() }
    }

    pub fn is_enabled() -> bool {
        task().is_some_and(|t| unsafe { t.Enabled() }.is_ok_and(|e| e.as_bool()))
    }

    fn user() -> String {
        match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
            (Ok(d), Ok(u)) => format!("{d}\\{u}"),
            (_, Ok(u)) => u,
            _ => String::new(),
        }
    }

    fn register(exe: &Path) -> windows::core::Result<()> {
        unsafe {
            let folder = root()?;
            let svc: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            svc.Connect(&VARIANT::default(), &VARIANT::default(), &VARIANT::default(), &VARIANT::default())?;
            let def = svc.NewTask(0)?;
            def.RegistrationInfo()?.SetDescription(&BSTR::from("LLM Quota Dashboard: quota daemon, tray and dashboard on :8787"))?;
            let user_name = user();
            let user = BSTR::from(user_name.as_str());
            let p = def.Principal()?;
            p.SetUserId(&user)?;
            p.SetLogonType(TASK_LOGON_INTERACTIVE_TOKEN)?;
            p.SetRunLevel(TASK_RUNLEVEL_LUA)?;
            let s = def.Settings()?;
            s.SetDisallowStartIfOnBatteries(VARIANT_FALSE)?;
            s.SetStopIfGoingOnBatteries(VARIANT_FALSE)?;
            s.SetStartWhenAvailable(VARIANT_TRUE)?;
            s.SetMultipleInstances(TASK_INSTANCES_IGNORE_NEW)?;
            s.SetExecutionTimeLimit(&BSTR::from("PT0S"))?;
            s.SetRestartCount(3)?;
            s.SetRestartInterval(&BSTR::from("PT1M"))?;
            let trig: ILogonTrigger = def.Triggers()?.Create(TASK_TRIGGER_LOGON)?.cast()?;
            trig.SetUserId(&user)?;
            trig.SetDelay(&BSTR::from("PT30S"))?;
            let act: IExecAction = def.Actions()?.Create(TASK_ACTION_EXEC)?.cast()?;
            act.SetPath(&BSTR::from(exe.to_string_lossy().as_ref()))?;
            act.SetArguments(&BSTR::from("--background"))?;
            if let Some(dir) = exe.parent() {
                act.SetWorkingDirectory(&BSTR::from(dir.to_string_lossy().as_ref()))?;
            }
            folder.RegisterTaskDefinition(
                &BSTR::from(TASK_NAME),
                &def,
                TASK_CREATE_OR_UPDATE.0,
                &VARIANT::from(user_name.as_str()),
                &VARIANT::default(),
                TASK_LOGON_INTERACTIVE_TOKEN,
                &VARIANT::default(),
            )?;
            Ok(())
        }
    }

    pub fn enable(exe: &Path) -> Result<(), String> {
        register(exe).map_err(|e| e.message().to_string())
    }

    pub fn disable() -> Result<(), String> {
        let Ok(folder) = root() else { return Ok(()) };
        match unsafe { folder.DeleteTask(&BSTR::from(TASK_NAME), 0) } {
            Ok(()) => Ok(()),
            // 0x80070002: the task is not there.
            Err(e) if e.code().0 as u32 == 0x8007_0002 => Ok(()),
            Err(e) => Err(e.message().to_string()),
        }
    }

    pub fn start_now() -> bool {
        task().is_some_and(|t| unsafe { t.Run(&VARIANT::default()) }.is_ok())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn plist_runs_background_and_keeps_alive_on_crash() {
        let p = super::plist(Path::new("/Apps/LLM Quota/llmquotad"));
        assert!(p.contains("<string>/Apps/LLM Quota/llmquotad</string>\n\t\t<string>--background</string>"));
        assert!(p.contains("<key>SuccessfulExit</key>\n\t\t<false/>"));
        assert!(p.contains("/opt/homebrew/bin"));
    }

    #[test]
    fn desktop_entry_quotes_paths_with_spaces() {
        assert!(super::desktop_entry(Path::new("/opt/llmquota/llmquotad")).contains("Exec=/opt/llmquota/llmquotad --background\n"));
        assert!(super::desktop_entry(Path::new("/home/a b/llmquotad")).contains("Exec=\"/home/a b/llmquotad\" --background\n"));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn xdg_entry_round_trip() {
        let dir = std::env::temp_dir().join(format!("llmq-autostart-{}", std::process::id()));
        // SAFETY: this test is the only one touching XDG_CONFIG_HOME.
        unsafe { std::env::set_var("XDG_CONFIG_HOME", &dir) };
        assert!(!super::is_enabled());
        super::enable(Path::new("/opt/llmquotad")).unwrap();
        assert!(super::is_enabled());
        super::disable().unwrap();
        assert!(!super::is_enabled());
        super::disable().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
