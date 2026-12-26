//! How `llmquota stop` asks the daemon to quit cleanly: SIGTERM to the pid in
//! the lock file on macOS and Linux, a named event on Windows (a forced kill
//! would count as a failure and the logon task would restart it).

use std::path::Path;

/// Event name for one data folder, so a portable copy is stopped on its own.
#[cfg_attr(not(windows), allow(dead_code))]
fn event_name(data: &Path) -> String {
    let key = data.to_string_lossy().to_lowercase();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    format!("Local\\llmquotad-stop-{h:016x}")
}

/// Call `on_stop` (once, from a background thread) when `signal` is sent for
/// this data folder. No-op off Windows, where SIGTERM does this job.
pub fn listen(data: &Path, on_stop: impl FnOnce() + Send + 'static) {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
        let name = HSTRING::from(event_name(data));
        let Ok(ev) = (unsafe { CreateEventW(None, true, false, &name) }) else { return };
        let ev = ev.0 as usize;
        std::thread::spawn(move || {
            let h = windows::Win32::Foundation::HANDLE(ev as *mut core::ffi::c_void);
            if unsafe { WaitForSingleObject(h, INFINITE) }.0 == 0 {
                on_stop();
            }
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (data, on_stop);
    }
}

/// Windows: set the daemon's stop event. Returns false when no daemon listens.
#[cfg(windows)]
pub fn signal(data: &Path) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
    let name = HSTRING::from(event_name(data));
    let Ok(h) = (unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &name) }) else { return false };
    let ok = unsafe { SetEvent(h) }.is_ok();
    let _ = unsafe { CloseHandle(h) };
    ok
}

#[cfg(test)]
mod tests {
    #[test]
    fn event_name_ignores_case_and_differs_by_folder() {
        use std::path::Path;
        assert_eq!(super::event_name(Path::new("C:\\Users\\A\\Data")), super::event_name(Path::new("c:\\users\\a\\data")));
        assert_ne!(super::event_name(Path::new("C:\\a")), super::event_name(Path::new("C:\\b")));
        assert!(super::event_name(Path::new("x")).starts_with("Local\\llmquotad-stop-"));
    }
}
