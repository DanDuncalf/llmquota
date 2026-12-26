//! Start a server under test on a sandbox and wait until it answers.

use crate::http::{self, Request};
use crate::sandbox::{Sandbox, PARITY_NOW_MS};
use std::io;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub enum Target {
    /// The TypeScript oracle, run from a sandbox copy of `repo`.
    Ts { repo: PathBuf },
    /// A Rust server binary (from M1 on). It gets the same env plus
    /// `LLMQUOTA_DATA` and `LLMQUOTA_ROOT`.
    Rust { bin: PathBuf },
}

impl Target {
    pub fn parse(s: &str, repo: &std::path::Path) -> Result<Target, String> {
        match s.split_once(':') {
            None if s == "ts" => Ok(Target::Ts { repo: repo.to_path_buf() }),
            Some(("rust", bin)) => {
                let bin = PathBuf::from(bin).canonicalize().map_err(|e| format!("{bin}: {e}"))?;
                Ok(Target::Rust { bin })
            }
            _ => Err(format!("unknown target {s:?} (use ts or rust:<path>)")),
        }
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
        let mut cmd = match target {
            Target::Ts { repo } => {
                let seam = repo.join("rust/parity/seams/fake-clock.mjs");
                let path = seam.to_string_lossy().replace('\\', "/");
                let seam_url = if path.starts_with('/') { format!("file://{path}") } else { format!("file:///{path}") };
                let mut c = Command::new("node");
                c.args(["--import", &seam_url, "--import", "tsx", "src/server/index.ts"]);
                c
            }
            Target::Rust { bin } => {
                let mut c = Command::new(bin);
                c.arg("--server-only");
                c
            }
        };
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
            .env("PARITY_CLOCK_FILE", &clock_file);
        if let Target::Rust { .. } = target {
            cmd.env("LLMQUOTA_DATA", sb.data()).env("LLMQUOTA_ROOT", sb.root());
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
    }

    #[test]
    #[ignore = "needs Node and npm ci; run with --ignored"]
    fn ts_server_boots_in_sandbox() {
        let repo = repo();
        let sb = Sandbox::new(&repo, &repo.join("rust/parity/fixtures/empty")).unwrap();
        let srv = Running::start(&Target::Ts { repo: repo.clone() }, &sb, &[]).unwrap();
        let r = http::send(
            srv.port(),
            &Request {
                method: "GET".into(),
                path: "/api/health".into(),
                headers: vec![("Host".into(), format!("127.0.0.1:{}", srv.port()))],
                body: vec![],
            },
        )
        .unwrap();
        assert_eq!(r.status, 200);
        let body = String::from_utf8(r.body).unwrap();
        assert!(body.contains("\"state_present\":false"), "{body}");
    }
}
