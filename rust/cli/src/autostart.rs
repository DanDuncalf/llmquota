//! `llmquota autostart [on|off|status]`: the same Launch at Login entry the
//! tray toggles, pointing at the `llmquotad` next to this executable.

use std::process::ExitCode;

pub fn run(arg: Option<&str>) -> ExitCode {
    use llmquota_platform::autostart;
    match arg.unwrap_or("status") {
        "on" => {
            let Some(exe) = llmquota_platform::sibling_exe("llmquotad") else {
                eprintln!("llmquota: llmquotad is not next to this executable");
                return ExitCode::from(1);
            };
            match autostart::enable(&exe) {
                Ok(()) => {
                    println!("Launch at Login is on: {} --background", exe.display());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("llmquota: cannot turn on Launch at Login: {e}");
                    ExitCode::from(1)
                }
            }
        }
        "off" => match autostart::disable() {
            Ok(()) => {
                println!("Launch at Login is off.");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("llmquota: cannot turn off Launch at Login: {e}");
                ExitCode::from(1)
            }
        },
        "status" => {
            println!("Launch at Login is {}.", if autostart::is_enabled() { "on" } else { "off" });
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("usage: llmquota autostart [on|off|status] (got {other})");
            ExitCode::from(2)
        }
    }
}
