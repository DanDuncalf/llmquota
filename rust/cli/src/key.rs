//! `llmquota key show` and `llmquota key reset read|admin [--yes]`: the
//! remote access keys of the daemon on this machine. Links come from the
//! running daemon (`GET /api/access`), since it knows the LAN addresses.

use llmquota_core::access::{group, Keys, Role};
use std::io::{BufRead, Write};
use std::process::ExitCode;

const ADMIN_WARNING: &str = "Anyone with the admin link can change refresh rates, alert settings, card aliases, card links and which cards show on this server, for every device that uses it. Faster refresh rates make more requests to your providers and can run into their rate limits. Share it only with devices you control.";

struct Local {
    data: std::path::PathBuf,
    port: u16,
}

impl Local {
    fn current() -> Local {
        let layout = llmquota_core::paths::Layout::current();
        let port = llmquota_platform::local_port(&layout.data);
        Local { data: layout.data, port }
    }

    fn env(&self) -> impl Fn(&str) -> Option<String> {
        let file = llmquota_core::paths::Layout::current().env();
        move |k: &str| std::env::var(k).ok().or_else(|| file.get(k).cloned())
    }

    /// One loopback call to the daemon; `None` when it isn't running.
    fn call(&self, method: &str, path: &str, body: Option<&str>) -> Option<(u16, serde_json::Value)> {
        let url = format!("http://127.0.0.1:{}{path}", self.port);
        let token = std::fs::read_to_string(self.data.join("api-token")).unwrap_or_default();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
        rt.block_on(async {
            let client = reqwest::Client::builder().no_proxy().timeout(std::time::Duration::from_secs(5)).build().ok()?;
            let mut req = client.request(method.parse::<reqwest::Method>().ok()?, &url).header("Accept", "application/json");
            if let Some(b) = body {
                req = req.header("Authorization", format!("Bearer {}", token.trim())).header("Content-Type", "application/json").body(b.to_string());
            }
            let resp = req.send().await.ok()?;
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            Some((status, serde_json::from_str(&text).unwrap_or_default()))
        })
    }
}

fn print_links(v: &serde_json::Value, role: &str) {
    for link in v[role]["links"].as_array().into_iter().flatten().filter_map(|l| l.as_str()) {
        println!("  {link}");
    }
}

fn show() -> ExitCode {
    let local = Local::current();
    let keys = match Keys::load_or_create(&local.data, &local.env()) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("llmquota: {e}");
            return ExitCode::from(1);
        }
    };
    let running = local.call("GET", "/api/access", None).filter(|(s, _)| *s == 200).map(|(_, v)| v);
    for (label, role) in [("Read-only key", Role::Read), ("Admin key", Role::Admin)] {
        let k = keys.get(role);
        let made = if k.from_env { "set by the environment".to_string() } else { format!("made {}", k.created_at) };
        println!("{label:<14} {}  ({made})", group(&k.key));
        if let Some(v) = &running {
            print_links(v, role.name());
        }
        println!();
    }
    match &running {
        Some(v) if v["lan"] == false => println!("LAN connections are off, so other devices can't use these links yet."),
        Some(_) => {}
        None => println!("Start llmquotad to list a link for each of this computer's addresses."),
    }
    println!("Admin link: {ADMIN_WARNING}");
    ExitCode::SUCCESS
}

fn reset(args: &[String]) -> ExitCode {
    let Some(role) = args.first().and_then(|r| Role::parse(r)) else {
        eprintln!("usage: llmquota key reset read|admin [--yes]");
        return ExitCode::from(2);
    };
    let other = if role == Role::Read { "admin" } else { "read-only" };
    let this = if role == Role::Read { "read-only" } else { "admin" };
    if !args.iter().any(|a| a == "--yes") {
        print!("Reset the {this} key? Every device using the {this} link will be disconnected until you give it the new one. Devices using the {other} link, and this computer, keep working. This can't be undone. [y/N] ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        let _ = std::io::stdin().lock().read_line(&mut answer);
        if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            println!("Nothing changed.");
            return ExitCode::SUCCESS;
        }
    }
    let local = Local::current();
    let body = format!(r#"{{"key":"{}"}}"#, role.name());
    match local.call("POST", "/api/access/reset", Some(&body)) {
        Some((200, v)) => {
            println!("New {this} key: {}", group(v[role.name()]["key"].as_str().unwrap_or("")));
            print_links(&v, role.name());
            ExitCode::SUCCESS
        }
        Some((_, v)) => {
            eprintln!("llmquota: {}", v["errors"][0].as_str().unwrap_or("the daemon refused the reset"));
            ExitCode::from(1)
        }
        // No daemon: change the file it reads at start.
        None => {
            let reset = Keys::load_or_create(&local.data, &local.env()).map_err(|e| e.to_string()).and_then(|mut k| k.reset(&local.data, role));
            match reset {
                Ok(key) => {
                    println!("New {this} key: {}", group(&key));
                    println!("Start llmquotad to list its links (llmquota key show).");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("llmquota: {e}");
                    ExitCode::from(1)
                }
            }
        }
    }
}

pub fn run(args: &[String]) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("show") | None => show(),
        Some("reset") => reset(&args[1..]),
        _ => {
            eprintln!("usage: llmquota key show | llmquota key reset read|admin [--yes]");
            ExitCode::from(2)
        }
    }
}

/// `llmquota tls on|off [--yes]`: HTTPS for other devices. This machine stays
/// on plain HTTP; the keys don't change, the links do.
pub fn tls(args: &[String]) -> ExitCode {
    let on = match args.first().map(String::as_str) {
        Some("on") => true,
        Some("off") => false,
        _ => {
            eprintln!("usage: llmquota tls on|off [--yes]");
            return ExitCode::from(2);
        }
    };
    if !args.iter().any(|a| a == "--yes") {
        let scheme = if on { "https://" } else { "http://" };
        print!("Turn HTTPS {}? Every other device will need the new links, which start with {scheme}. The keys don't change. [y/N] ", if on { "on" } else { "off" });
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        let _ = std::io::stdin().lock().read_line(&mut answer);
        if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            println!("Nothing changed.");
            return ExitCode::SUCCESS;
        }
    }
    let local = Local::current();
    match local.call("PUT", "/api/access", Some(&format!(r#"{{"tls":{on}}}"#))) {
        Some((200, v)) => {
            println!("HTTPS is {}. New links:", if on { "on" } else { "off" });
            print_links(&v, "read");
            print_links(&v, "admin");
            ExitCode::SUCCESS
        }
        Some((_, v)) => {
            eprintln!("llmquota: {}", v["errors"][0].as_str().unwrap_or("the daemon refused the change"));
            ExitCode::from(1)
        }
        // No daemon: save the switch it reads at start.
        None => match std::fs::write(local.data.join("tls.json"), format!("{{\n  \"enabled\": {on}\n}}\n")) {
            Ok(()) => {
                println!("HTTPS will be {} when llmquotad starts (llmquota key show then lists the links).", if on { "on" } else { "off" });
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("llmquota: cannot save the HTTPS switch: {e}");
                ExitCode::from(1)
            }
        },
    }
}
