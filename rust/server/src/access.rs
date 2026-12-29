//! Remote access (design: "llmquota remote access keys and multiple
//! servers"). Loopback with no proxy header is local and needs nothing.
//! Every other peer is refused while LAN is off; with LAN on it gets the
//! static page with no key, and every `/api` route only with a valid
//! `X-LLMQuota-Key`: the read-only key reads, the admin key also writes
//! settings and existing cards. Neither reaches the write token, the keys or
//! the LAN switch.

use crate::express::{self, Resp};
use crate::routes::{self, Route};
use crate::App;
use hyper::HeaderMap;
use llmquota_core::access::{Keys, Role};
use llmquota_core::{json, link};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, RwLock};

pub const KEY_HEADER: &str = "x-llmquota-key";

/// Who is asking, decided from the socket, never from headers alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Who {
    Local,
    Remote(IpAddr),
}

/// A loopback peer that came through a proxy is remote: a local reverse
/// proxy must not hand strangers local trust.
pub fn who(loopback: bool, peer: IpAddr, h: &HeaderMap) -> Who {
    let proxied = ["forwarded", "x-forwarded-for", "via"].iter().any(|k| h.contains_key(*k));
    if loopback && !proxied {
        Who::Local
    } else {
        Who::Remote(peer)
    }
}

/// Is this path an API route (or meant as one)? Express matches routes
/// case-insensitively, so `/API/SESSION` counts.
pub fn is_api(path: &str) -> bool {
    let p = path.trim_start_matches('/').to_ascii_lowercase();
    p == "api" || p.starts_with("api/") || ["GET", "PUT", "POST", "DELETE"].iter().any(|m| routes::find(m, path).is_some())
}

const FAILS_PER_MINUTE: u32 = 10;
const FIRST_BACKOFF_S: i64 = 60;
const MAX_BACKOFF_S: i64 = 900;

#[derive(Default)]
struct Fails {
    window_ms: i64,
    count: u32,
    backoff_s: i64,
    until_ms: i64,
}

/// Failed keys per remote IP: 10 a minute, then 429 with a backoff that
/// doubles from 1 to 15 minutes. A valid key never comes here.
#[derive(Default)]
pub struct Limiter {
    by_ip: HashMap<IpAddr, Fails>,
}

impl Limiter {
    /// Count one failure; `Err(retry_after_s)` while blocked.
    pub fn fail(&mut self, ip: IpAddr, now: i64) -> Result<bool, i64> {
        if self.by_ip.len() > 4096 {
            self.by_ip.retain(|_, f| now - f.window_ms.max(f.until_ms) < 3_600_000);
        }
        let f = self.by_ip.entry(ip).or_default();
        if now < f.until_ms {
            return Err((f.until_ms - now + 999) / 1000);
        }
        if now - f.window_ms > 60_000 {
            f.window_ms = now;
            f.count = 0;
        }
        f.count += 1;
        if f.count > FAILS_PER_MINUTE {
            f.backoff_s = if f.backoff_s == 0 { FIRST_BACKOFF_S } else { (f.backoff_s * 2).min(MAX_BACKOFF_S) };
            f.until_ms = now + f.backoff_s * 1000;
            f.count = 0;
            return Err(f.backoff_s);
        }
        Ok(f.count == 1)
    }
}

pub struct Access {
    pub keys: RwLock<Keys>,
    pub limiter: Mutex<Limiter>,
}

impl Access {
    /// The daemon checks the environment first and exits on a bad key; here
    /// an unusable setup falls back to keys nobody knows, so remote access
    /// fails closed.
    pub fn load(data: &std::path::Path) -> Access {
        let keys = Keys::load_or_create(data, &|k| std::env::var(k).ok()).unwrap_or_else(|e| {
            eprintln!("[access] {e}: remote access is closed until it is fixed");
            let k = || llmquota_core::access::Key { key: llmquota_core::access::generate(), created_at: String::new(), from_env: true };
            Keys { read: k(), admin: k() }
        });
        Access { keys: RwLock::new(keys), limiter: Mutex::new(Limiter::default()) }
    }
}

fn err(h: &HeaderMap, status: u16, code: &str, message: &str) -> Resp {
    let body = json::stringify(&json!({ "ok": false, "error": code, "errors": [message], "server": "llmquota", "api": 1 }));
    let mut resp = express::json(h, status, body);
    if status == 401 {
        resp.headers_mut().insert("www-authenticate", "LLMQuota-Key".parse().unwrap());
    }
    resp
}

pub fn lan_off(h: &HeaderMap) -> Resp {
    err(h, 403, "lan_off", "LAN connections are off on this llmquota server")
}

pub fn tls_required(h: &HeaderMap) -> Resp {
    err(h, 400, "tls_required", "This llmquota server uses HTTPS: open its https:// link.")
}

pub fn read_only(h: &HeaderMap) -> Resp {
    err(h, 403, "read_only", "This link can only read. Use the server's admin link to change settings.")
}

pub fn owner_only(h: &HeaderMap) -> Resp {
    err(h, 403, "owner_only", "Change this on the machine that runs llmquota.")
}

/// The machine's addresses for links, the most likely one first.
fn addresses(port: u16) -> Vec<String> {
    let primary = crate::lan::primary_ipv4();
    let mut ips = crate::lan::lan_addresses();
    ips.sort_by_key(|ip| Some(*ip) != primary.map(IpAddr::V4));
    ips.into_iter()
        .map(|ip| match ip {
            IpAddr::V4(v) => format!("{v}:{port}"),
            IpAddr::V6(v) => format!("[{v}]:{port}"),
        })
        .collect()
}

impl App {
    /// The key check for a remote `/api` request: the role, or the 401/429 answer.
    pub(crate) fn remote_role(&self, ip: IpAddr, h: &HeaderMap) -> Result<Role, Resp> {
        let presented = h.get(KEY_HEADER).and_then(|v| v.to_str().ok()).unwrap_or("").trim();
        if let Some(role) = self.access.keys.read().unwrap().role_of(presented) {
            return Ok(role);
        }
        match self.access.limiter.lock().unwrap().fail(ip, llmquota_core::clock::now_ms()) {
            Err(retry) => {
                let mut resp = err(h, 429, "too_many_attempts", "Too many wrong keys from this computer. Try again later.");
                resp.headers_mut().insert("retry-after", retry.to_string().parse().unwrap());
                Err(resp)
            }
            Ok(first) => {
                if first {
                    eprintln!("[server] remote: rejected key from {ip}");
                }
                Err(if presented.is_empty() {
                    err(h, 401, "key_required", "This llmquota server needs a key. Paste its link.")
                } else {
                    err(h, 401, "key_invalid", "This llmquota server rejected the key. It may have been reset: paste its new link.")
                })
            }
        }
    }

    /// What a role may do on a route, before the handler runs. Admin writes
    /// skip the write token (the key is the credential) but must come from
    /// no Origin or the server's own page.
    pub(crate) fn remote_route_check(&self, role: Role, route: Option<Route>, method: &str, h: &HeaderMap, card_exists: impl Fn() -> bool) -> Option<Resp> {
        let read = matches!(method, "GET" | "HEAD" | "OPTIONS");
        match route {
            Some(Route::Session)
            | Some(Route::AccessPut)
            | Some(Route::AccessReset)
            | Some(Route::Discover)
            | Some(Route::CardsSelect) => return Some(owner_only(h)),
            _ if read => return None,
            _ if role == Role::Read => return Some(read_only(h)),
            Some(Route::SettingsPut) | Some(Route::CardRefresh) => {}
            Some(Route::CardPut) if card_exists() => {}
            Some(Route::CardPut) | Some(Route::CardDelete) => return Some(owner_only(h)),
            _ => return None, // unknown write: falls through to 404
        }
        let host = h.get("host").and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
        let same_origin = |o: &str| {
            let o = o.to_ascii_lowercase();
            o == format!("http://{host}") || o == format!("https://{host}")
        };
        match h.get("origin").and_then(|v| v.to_str().ok()) {
            Some(o) if !same_origin(o) => Some(express::json(h, 403, r#"{"ok":false,"errors":["cross-origin writes are not allowed"]}"#.into())),
            _ => None,
        }
    }

    fn links(&self, key: &str) -> Vec<String> {
        let name = crate::lan::hostname();
        // With HTTPS on, the links carry the certificate's fingerprint.
        let (scheme, fp) = match self.tls.fingerprint() {
            Some(fp) => ("https", format!("&fp={fp}")),
            None => ("http", String::new()),
        };
        addresses(self.cfg.port)
            .into_iter()
            .filter_map(|a| link::Link::parse(&format!("{scheme}://{a}/#key={key}{fp}")).ok())
            .map(|mut l| {
                l.name = name.clone();
                l.format()
            })
            .collect()
    }

    /// `GET /api/access`: everything to share remote access, for this machine
    /// only; a remote peer learns just its own role.
    pub(crate) fn access_get(&self, h: &HeaderMap, remote: Option<Role>, claim: bool) -> Resp {
        if let Some(role) = remote {
            return express::json(h, 200, json::stringify(&json!({ "ok": true, "local": false, "role": role.name() })));
        }
        express::json(h, 200, json::stringify(&self.access_value(claim)))
    }

    /// The local view of `GET /api/access`. When the daemon rolled off the
    /// port it wanted, `port_wanted` and `port_confirmed` say so, and with
    /// `?claim=1` the first asker gets `port_prompt: true` and shows the dialog.
    fn access_value(&self, claim: bool) -> Value {
        let keys = self.access.keys.read().unwrap().clone();
        let one = |k: &llmquota_core::access::Key| json!({ "key": k.key, "created_at": k.created_at, "env": k.from_env, "links": self.links(&k.key) });
        let v = json!({
            "ok": true,
            "local": true,
            "lan": self.lan.is_enabled(),
            "tls": self.tls.is_enabled(),
            "fp": self.tls.fingerprint(),
            "port": self.cfg.port,
            "addresses": addresses(self.cfg.port),
            "read": one(&keys.read),
            "admin": one(&keys.admin),
        });
        let mut v = v;
        if self.port.rolled() {
            v["port_wanted"] = json!(self.port.wanted);
            v["port_confirmed"] = json!(self.port.confirmed());
            if claim {
                v["port_prompt"] = json!(self.port.claim());
            }
        }
        v
    }

    /// `PUT /api/access` `{ "lan": bool, "tls": bool, "port": n }` (local,
    /// behind the write guards). `port` keeps the port the server serves on
    /// (the port dialog's OK) or saves another one and restarts on it.
    pub(crate) fn access_put(&self, h: &HeaderMap, body: &Value) -> Resp {
        let Some(obj) = body.as_object() else {
            return express::json(h, 400, r#"{"ok":false,"errors":["body must be an object"]}"#.into());
        };
        if obj.iter().any(|(k, v)| !(matches!(k.as_str(), "lan" | "tls") && v.is_boolean() || k == "port")) {
            return express::json(h, 400, r#"{"ok":false,"errors":["only \"lan\" and \"tls\": true or false, and \"port\" can be set"]}"#.into());
        }
        let mut restarting = None;
        if let Some(p) = obj.get("port") {
            let Some(n) = p.as_i64().and_then(llmquota_core::port::valid_choice) else {
                return express::json(h, 400, r#"{"ok":false,"errors":["port must be a whole number from 1024 to 65535"]}"#.into());
            };
            match self.choose_port(n) {
                Ok(r) => restarting = r,
                Err(e) => return express::json(h, 409, json::stringify(&json!({ "ok": false, "errors": [e] }))),
            }
        }
        if let Some(on) = obj.get("tls").and_then(Value::as_bool) {
            if let Err(e) = self.tls.set_enabled(on) {
                return express::json(h, 500, json::stringify(&json!({ "ok": false, "errors": [format!("cannot turn HTTPS {}: {e}", if on { "on" } else { "off" })] })));
            }
            println!("[server] remote: HTTPS {}", if on { "on" } else { "off" });
        }
        if let Some(on) = obj.get("lan").and_then(Value::as_bool) {
            if let Err(e) = self.lan.set_enabled(on) {
                return express::json(h, 500, json::stringify(&json!({ "ok": false, "errors": [format!("cannot save the LAN switch: {e}")] })));
            }
        }
        let mut v = self.access_value(false);
        if let Some(n) = restarting {
            v["restarting"] = json!(n);
        }
        express::json(h, 200, json::stringify(&v))
    }

    /// Keep the port served now, or save another free one and ask the daemon
    /// to restart on it. Returns the new port when a restart is on its way.
    fn choose_port(&self, n: u16) -> Result<Option<u16>, String> {
        use llmquota_core::port::{self, Saved};
        let data = &self.cfg.data;
        let wanted = self.port.wanted;
        if n == self.cfg.port {
            if self.port.rolled() {
                port::save(data, &Saved { port: n, wanted, confirmed: true }).map_err(|e| format!("cannot save the port: {e}"))?;
            }
            self.port.confirm();
            return Ok(None);
        }
        if std::net::TcpListener::bind((self.cfg.host.as_str(), n)).is_err() {
            return Err(format!("port {n} is in use by another program"));
        }
        if n == wanted {
            port::clear(data);
        } else {
            port::save(data, &Saved { port: n, wanted, confirmed: true }).map_err(|e| format!("cannot save the port: {e}"))?;
        }
        println!("[server] port: restarting on {n}");
        self.port.confirm();
        self.port.request_restart(n);
        Ok(Some(n))
    }

    /// `POST /api/access/reset` `{ "key": "read" | "admin" }` (local, behind
    /// the write guards). Every request is checked, so the old key stops at once.
    pub(crate) fn access_reset(&self, h: &HeaderMap, body: &Value) -> Resp {
        let Some(role) = body["key"].as_str().and_then(Role::parse) else {
            return express::json(h, 400, r#"{"ok":false,"errors":["key must be \"read\" or \"admin\""]}"#.into());
        };
        let reset = self.access.keys.write().unwrap().reset(&self.cfg.data, role);
        match reset {
            Ok(_) => {
                println!("[server] remote: the {} key was reset", role.name());
                self.access_get(h, None, false)
            }
            Err(e) => express::json(h, 409, json::stringify(&json!({ "ok": false, "errors": [e] }))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_blocks_after_ten_and_backs_off() {
        let ip: IpAddr = "192.168.1.9".parse().unwrap();
        let mut l = Limiter::default();
        assert_eq!(l.fail(ip, 0), Ok(true));
        for _ in 1..10 {
            assert!(l.fail(ip, 1000).is_ok());
        }
        assert_eq!(l.fail(ip, 2000), Err(60));
        assert_eq!(l.fail(ip, 32_000), Err(30), "still blocked");
        let other: IpAddr = "192.168.1.10".parse().unwrap();
        assert!(l.fail(other, 32_000).is_ok(), "per address");
        for _ in 0..10 {
            assert!(l.fail(ip, 63_000).is_ok());
        }
        assert_eq!(l.fail(ip, 63_000), Err(120), "backoff doubles");
    }

    #[test]
    fn proxied_loopback_is_remote() {
        let lo: IpAddr = "127.0.0.1".parse().unwrap();
        let mut h = HeaderMap::new();
        assert_eq!(who(true, lo, &h), Who::Local);
        h.insert("x-forwarded-for", "203.0.113.5".parse().unwrap());
        assert_eq!(who(true, lo, &h), Who::Remote(lo));
        assert!(is_api("/API/SESSION") && is_api("//api/session") && is_api("/api") && !is_api("/cards") && !is_api("/apiary"));
    }
}
