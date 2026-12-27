//! LAN mode (spec: LAN mode and the security model). Off on every fresh
//! install. When on, the daemon also listens on each LAN address of the
//! machine, the Host allow-list gains those addresses and the machine name,
//! and every non-loopback peer is read-only: `GET` routes and static files
//! only, `/api/session` and all writes answer 403, so the write token never
//! leaves the machine. Turning it off closes those listeners and their open
//! connections at once; loopback keeps serving throughout.
//!
//! `LLMQUOTA_LAN=1` or `0` overrides the saved switch.
//! The switch is kept in `<data>/lan.json` rather than `settings.json`, so the
//! TypeScript server's settings schema (and the parity goldens) never see it.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tokio::sync::watch;

pub struct Lan {
    port: u16,
    file: Option<PathBuf>,
    on: watch::Sender<bool>,
    /// Extra `Host` values (lowercase `name:port`) accepted while LAN is on.
    hosts: RwLock<Vec<String>>,
}

impl Lan {
    /// LAN mode for `port`, restored from `<data>/lan.json`.
    pub fn load(data: &std::path::Path, port: u16) -> Arc<Lan> {
        let file = data.join("lan.json");
        // LLMQUOTA_LAN=1|0 overrides the saved switch (headless installs).
        let on = match std::env::var("LLMQUOTA_LAN").as_deref() {
            Ok("1") => true,
            Ok("0") => false,
            _ => std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).is_some_and(|v| v["enabled"] == true),
        };
        let lan = Arc::new(Lan { port, file: Some(file), on: watch::channel(false).0, hosts: RwLock::new(Vec::new()) });
        if on {
            lan.apply(true);
        }
        lan
    }

    /// LAN mode that is never turned on (the parity server, tests).
    pub fn disabled(port: u16) -> Arc<Lan> {
        Arc::new(Lan { port, file: None, on: watch::channel(false).0, hosts: RwLock::new(Vec::new()) })
    }

    pub fn is_enabled(&self) -> bool {
        *self.on.borrow()
    }

    pub fn subscribe(&self) -> watch::Receiver<bool> {
        self.on.subscribe()
    }

    /// Turn LAN mode on or off and remember the choice.
    pub fn set_enabled(&self, on: bool) -> std::io::Result<()> {
        if let Some(f) = &self.file {
            std::fs::write(f, format!("{{\n  \"enabled\": {on}\n}}\n"))?;
        }
        self.apply(on);
        Ok(())
    }

    fn apply(&self, on: bool) {
        self.refresh_hosts(on);
        self.on.send_replace(on);
    }

    pub(crate) fn refresh_hosts(&self, on: bool) {
        let mut hosts = Vec::new();
        if on {
            let p = self.port;
            for ip in lan_addresses() {
                hosts.push(match ip {
                    IpAddr::V4(v4) => format!("{v4}:{p}"),
                    IpAddr::V6(v6) => format!("[{v6}]:{p}"),
                });
            }
            if let Some(name) = hostname() {
                let name = name.to_lowercase();
                hosts.push(format!("{name}:{p}"));
                if !name.contains('.') {
                    hosts.push(format!("{name}.local:{p}"));
                }
            }
        }
        *self.hosts.write().unwrap() = hosts;
    }

    /// Is `host` (already lowercase) one of the LAN names while LAN is on?
    pub fn allows_host(&self, host: &str) -> bool {
        self.is_enabled() && self.hosts.read().unwrap().iter().any(|h| h == host)
    }

    /// `http://<primary LAN IPv4>:<port>/` while LAN is on.
    pub fn network_url(&self) -> Option<String> {
        if !self.is_enabled() {
            return None;
        }
        let ip = primary_ipv4()?;
        Some(format!("http://{ip}:{}/", self.port))
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

/// The machine's addresses other than loopback and link-local, on interfaces
/// that are up.
pub fn lan_addresses() -> Vec<IpAddr> {
    let mut out: Vec<IpAddr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback() && !i.is_link_local() && i.is_oper_up())
        .map(|i| i.ip())
        .filter(|ip| !ip.is_unspecified() && !ip.is_multicast())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The address a phone on the same network most likely reaches: a private
/// IPv4 first (192.168/16, 10/8, 172.16/12), then any other IPv4.
pub fn primary_ipv4() -> Option<std::net::Ipv4Addr> {
    let v4: Vec<_> = lan_addresses().into_iter().filter_map(|ip| if let IpAddr::V4(v) = ip { Some(v) } else { None }).collect();
    v4.iter().copied().find(|v| v.is_private()).or_else(|| v4.first().copied())
}

pub(crate) fn hostname() -> Option<String> {
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn gethostname(name: *mut u8, len: usize) -> i32;
        }
        let mut buf = [0u8; 256];
        if unsafe { gethostname(buf.as_mut_ptr(), buf.len()) } != 0 {
            return None;
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        let s = String::from_utf8_lossy(&buf[..end]).trim().to_string();
        (!s.is_empty()).then_some(s)
    }
    #[cfg(windows)]
    {
        std::env::var("COMPUTERNAME").ok().filter(|s| !s.is_empty())
    }
}

/// Is this peer the machine itself?
pub fn is_loopback_peer(peer: &SocketAddr) -> bool {
    match peer.ip() {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_lan_allows_no_extra_hosts() {
        let lan = Lan::disabled(8787);
        assert!(!lan.is_enabled());
        assert!(!lan.allows_host("192.168.1.5:8787"));
        assert_eq!(lan.network_url(), None);
    }

    #[test]
    fn switch_persists_and_restores() {
        let dir = std::env::temp_dir().join(format!("llmq-lan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lan = Lan::load(&dir, 8787);
        assert!(!lan.is_enabled(), "off on a fresh install");
        lan.set_enabled(true).unwrap();
        assert!(Lan::load(&dir, 8787).is_enabled());
        for ip in lan_addresses() {
            let host = match ip {
                IpAddr::V4(v) => format!("{v}:8787"),
                IpAddr::V6(v) => format!("[{v}]:8787"),
            };
            assert!(lan.allows_host(&host));
        }
        lan.set_enabled(false).unwrap();
        assert!(!Lan::load(&dir, 8787).is_enabled());
        assert!(lan.hosts.read().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn loopback_peers() {
        assert!(is_loopback_peer(&"127.0.0.1:5".parse().unwrap()));
        assert!(is_loopback_peer(&"[::1]:5".parse().unwrap()));
        assert!(is_loopback_peer(&"[::ffff:127.0.0.1]:5".parse().unwrap()));
        assert!(!is_loopback_peer(&"192.168.1.9:5".parse().unwrap()));
        assert!(!is_loopback_peer(&"[::ffff:192.168.1.9]:5".parse().unwrap()));
    }
}
