//! Start a server under test on a sandbox and wait until it answers.

use crate::http::{self, Request};
use crate::sandbox::{Sandbox, PARITY_NOW_MS};
use std::io;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// The binary under test (`llmquotad` for the server, `llmquota` for the
/// scraper and agent checks). It runs with `LLMQUOTA_DATA` and `LLMQUOTA_ROOT`
/// pointing into the sandbox.
#[derive(Clone, Debug)]
pub struct Target {
    pub bin: PathBuf,
}

impl Target {
    /// `rust:<path>` (the older spelling) or a plain path.
    pub fn parse(s: &str) -> Result<Target, String> {
        let bin = s.strip_prefix("rust:").unwrap_or(s);
        let bin = PathBuf::from(bin).canonicalize().map_err(|e| format!("{bin}: {e} (build it first, see README.md)"))?;
        Ok(Target { bin })
    }
}

pub struct Running {
    child: Child,
    port: u16,
    clock_file: PathBuf,
}

fn free_port() -> io::Result<u16> {
    Ok(TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

impl Running {
    /// `env` is the scenario's extra environment (TZ, NODE_ENV, ...). The child
    /// starts from an empty environment so nothing from the developer's shell
    /// (provider keys, QUOTA_ENV_FILE, CARD_DIRS) leaks into a recording.
    pub fn start(target: &Target, sb: &Sandbox, env: &[(String, String)]) -> io::Result<Running> {
        let port = free_port()?;
        let clock_file = sb.root().join("clock");
        std::fs::write(&clock_file, PARITY_NOW_MS.to_string())?;
        let mut cmd = Command::new(&target.bin);
        cmd.arg("--server-only");
        cmd.current_dir(sb.root()).env_clear();
        for key in ["PATH", "SystemRoot", "SYSTEMROOT", "TEMP", "TMP", "TMPDIR", "LLMQUOTA_LAN"] {
            if let Ok(v) = std::env::var(key) {
                cmd.env(key, v);
            }
        }
        cmd.env("HOME", sb.home())
            .env("USERPROFILE", sb.home())
            .env("LANG", "en_US.UTF-8")
            .env("TZ", "UTC")
            .env("API_PORT", port.to_string())
            .env("PARITY_CLOCK_FILE", &clock_file)
            .env("LLMQUOTA_DATA", sb.data())
            .env("LLMQUOTA_ROOT", sb.root());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let quiet = std::env::var_os("PARITY_VERBOSE").is_none();
        if quiet {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }
        let child = cmd.spawn()?;
        let mut running = Running { child, port, clock_file };
        running.wait_healthy()?;
        Ok(running)
    }

    fn wait_healthy(&mut self) -> io::Result<()> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let probe = Request {
            method: "GET".into(),
            path: "/api/health".into(),
            headers: vec![("Host".into(), format!("127.0.0.1:{}", self.port))],
            body: vec![],
        };
        while Instant::now() < deadline {
            if let Some(status) = self.child.try_wait()? {
                return Err(io::Error::other(format!("server exited early: {status}")));
            }
            // Any HTTP answer means the server is up; health itself is under test.
            if http::send(self.port, &probe).is_ok() {
                return Ok(());
            }
            sleep(Duration::from_millis(100));
        }
        Err(io::Error::other("server did not become healthy within 20 s"))
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn set_clock(&self, ms: i64) -> io::Result<()> {
        std::fs::write(&self.clock_file, ms.to_string())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
