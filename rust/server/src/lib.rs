//! llmquota HTTP server: a byte-compatible port of `src/server/index.ts`
//! (Express 4) and its static/SPA serving.

mod api;
pub mod express;
pub mod lan;
mod routes;
mod statics;
mod refresh;
mod writes;
mod logo;

use bytes::Bytes;
use express::Resp;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{HeaderMap, Request};
use hyper_util::rt::TokioIo;
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;

#[derive(Clone, Debug)]
pub struct Config {
    pub host: String,
    pub port: u16,
    /// Holds `dist-ui/` and `config/cards/` (the repo layout).
    pub root: PathBuf,
    /// The runtime data directory (`state.json`, `api-token`, ...).
    pub data: PathBuf,
}

impl Config {
    /// `API_HOST` and `API_PORT`, with root and data from `core::paths`
    /// (`LLMQUOTA_ROOT` and `LLMQUOTA_DATA` first, as the parity suite sets).
    pub fn from_env() -> Config {
        let layout = llmquota_core::paths::Layout::current();
        Config {
            host: std::env::var("API_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
            port: std::env::var("API_PORT").ok().and_then(|p| p.trim().parse().ok()).unwrap_or(8787),
            root: layout.root,
            data: layout.data,
        }
    }
}

pub struct App {
    pub cfg: Config,
    allowed_hosts: Vec<String>,
    token: String,
    limiter: writes::Limiter,
    /// Process environment with `.env` underneath, read once at start (src/env.ts).
    env: std::collections::HashMap<String, String>,
    lan: Arc<lan::Lan>,
}

impl App {
    pub fn new(cfg: Config) -> App {
        let lan = lan::Lan::disabled(cfg.port);
        App::with_lan(cfg, lan)
    }

    pub fn with_lan(cfg: Config, lan: Arc<lan::Lan>) -> App {
        let p = cfg.port;
        let allowed_hosts = [format!("{}:{p}", cfg.host), format!("127.0.0.1:{p}"), format!("localhost:{p}"), format!("[::1]:{p}")]
            .into_iter()
            .map(|h| h.to_lowercase())
            .collect();
        let token = api::load_or_create_token(&cfg.data);
        let limiter = std::sync::Mutex::new(writes::RateLimiter::new(llmquota_core::clock::now_ms()));
        let env = llmquota_core::env::load(&cfg.root);
        App { cfg, allowed_hosts, token, limiter, env, lan }
    }

    fn dist(&self) -> PathBuf {
        self.cfg.root.join("dist-ui")
    }

    /// The whole Express middleware chain for one request. `local` is true
    /// when the peer is this machine (a loopback address).
    pub async fn handle(&self, local: bool, method: &str, url: &str, headers: &HeaderMap, body: &[u8]) -> Resp {
        // Node's HTTP parser rejects an HTTP/1.1 request without Host.
        let Some(host) = headers.get("host") else {
            return express::response(400, &[], Bytes::new());
        };
        // hostGuard (src/server/auth.ts)
        let host = host.to_str().unwrap_or("").to_lowercase();
        if host.is_empty() || !(self.allowed_hosts.contains(&host) || self.lan.allows_host(&host)) {
            return express::json(headers, 403, r#"{"ok":false,"errors":["forbidden host"]}"#.into());
        }
        // LAN peers are read-only for good: no write token, no writes.
        if !local {
            let path = url.split('?').next().unwrap_or("");
            let read = matches!(method, "GET" | "HEAD" | "OPTIONS");
            // Ask the router, so /API/SESSION and /api/session/ (Express
            // matches both) are refused too.
            let session = ["GET", method].iter().any(|m| matches!(routes::find(m, path), Some((routes::Route::Session, _))));
            if !read || session {
                return express::json(headers, 403, r#"{"ok":false,"errors":["LAN access is read-only: change settings on the machine that runs llmquota"]}"#.into());
            }
        }
        // express.json() runs for every request before routing.
        let body = match self.parse_body(headers, body) {
            Ok(v) => v,
            Err(page) => return page,
        };
        let path = url.split('?').next().unwrap_or("");
        let head = method == "HEAD";

        if method == "OPTIONS" {
            let allow = routes::allowed_methods(path);
            if !allow.is_empty() {
                let allow = allow.join(",");
                let mut resp = express::send(headers, 200, "text/html; charset=utf-8", allow.clone().into_bytes());
                resp.headers_mut().insert("allow", allow.parse().unwrap());
                return resp;
            }
        }
        if let Some((route, params)) = routes::find(method, path) {
            if let Some(resp) = self.api(route, &params, url, headers, &body).await {
                return strip_body(resp, head);
            }
        }
        if method == "GET" || head {
            if let statics::Static::Served(resp) = statics::serve_static(&self.dist(), path, headers, head) {
                return resp;
            }
            // SPA fallback: /^(?!\/api(?:\/|$)).*/
            let api = path == "/api" || path.starts_with("/api/");
            if !api {
                if let Some(resp) = statics::send_index(&self.dist(), headers, head) {
                    return resp;
                }
            }
        }
        express::not_found(method, url)
    }

    /// API route handlers. `None` means not implemented yet (falls through).
    async fn api(&self, route: routes::Route, params: &[String], url: &str, headers: &HeaderMap, body: &serde_json::Value) -> Option<Resp> {
        use routes::Route;
        if matches!(route, Route::SettingsPut | Route::CardPut | Route::CardDelete | Route::CardRefresh) {
            if let Some(denied) = self.write_guards(headers) {
                return Some(denied);
            }
        }
        let id = params.first().map(|p| routes::decode_param(p)).unwrap_or_default();
        Some(match route {
            Route::SettingsPut => self.settings_put(headers, body),
            Route::CardPut => self.card_put(headers, &id, body),
            Route::CardDelete => self.card_delete(headers, &id),
            Route::CardRefresh => self.card_refresh(headers, &id).await,
            Route::CardLogo => self.card_logo(headers, &id).await,
            Route::Session => self.session(headers),
            Route::Health => self.health(headers),
            Route::Cards => self.cards(headers),
            Route::SettingsGet => self.settings_get(headers),
            Route::QuotaState => return self.quota_state(url, headers),
            Route::Summary => self.summary(url, headers),
        })
    }
}

/// `wantsText` (src/server/text-render.ts).
pub(crate) fn wants_text(url: &str, h: &HeaderMap) -> bool {
    let fmt = api::query_values(url, "format").join(",").to_lowercase();
    if fmt == "text" || fmt == "txt" || fmt == "plain" {
        return true;
    }
    if fmt == "json" {
        return false;
    }
    let accept = h.get("accept").and_then(|v| v.to_str().ok()).unwrap_or("");
    accept.contains("text/plain") && !accept.contains("application/json")
}

fn strip_body(resp: Resp, head: bool) -> Resp {
    if !head {
        return resp;
    }
    let (parts, _) = resp.into_parts();
    Resp::from_parts(parts, Full::new(Bytes::new()))
}

/// Bind and serve until the process ends.
/// LAN mode follows `<data>/lan.json` and `LLMQUOTA_LAN`, as in the daemon.
pub async fn serve(cfg: Config) -> std::io::Result<()> {
    let listener = TcpListener::bind((cfg.host.as_str(), cfg.port)).await?;
    let lan = lan::Lan::load(&cfg.data, cfg.port);
    serve_with_lan(listener, cfg, lan, std::future::pending()).await
}

/// Serve on a bound listener until `shutdown` resolves; then stop accepting.
pub async fn serve_on(listener: TcpListener, cfg: Config, shutdown: impl std::future::Future<Output = ()>) -> std::io::Result<()> {
    let lan = lan::Lan::disabled(cfg.port);
    serve_with_lan(listener, cfg, lan, shutdown).await
}

/// As `serve_on`, plus the LAN listeners while `lan` is on.
pub async fn serve_with_lan(listener: TcpListener, cfg: Config, lan: Arc<lan::Lan>, shutdown: impl std::future::Future<Output = ()>) -> std::io::Result<()> {
    let app = Arc::new(App::with_lan(cfg, lan.clone()));
    let lan_task = tokio::spawn(lan_listeners(app.clone(), lan));
    tokio::pin!(shutdown);
    let res = loop {
        let (stream, peer) = tokio::select! {
            r = listener.accept() => match r {
                Ok(v) => v,
                Err(e) => break Err(e),
            },
            _ = &mut shutdown => break Ok(()),
        };
        tokio::spawn(serve_connection(app.clone(), stream, peer, None));
    };
    lan_task.abort();
    res
}

/// One HTTP/1.1 connection. A LAN connection also ends when LAN is turned off.
async fn serve_connection(app: Arc<App>, stream: tokio::net::TcpStream, peer: std::net::SocketAddr, lan_on: Option<tokio::sync::watch::Receiver<bool>>) {
    let local = lan::is_loopback_peer(&peer);
    let svc = service_fn(move |req: Request<Incoming>| {
        let app = app.clone();
        async move {
            let (parts, body) = req.into_parts();
            let body = body.collect().await.map(|b| b.to_bytes()).unwrap_or_default();
            let url = parts.uri.path_and_query().map(|p| p.as_str()).unwrap_or("/").to_string();
            let resp = app.handle(local, parts.method.as_str(), &url, &parts.headers, &body).await;
            Ok::<_, Infallible>(resp)
        }
    });
    let conn = http1::Builder::new().serve_connection(TokioIo::new(stream), svc);
    match lan_on {
        None => {
            let _ = conn.await;
        }
        Some(mut on) => {
            tokio::select! {
                _ = conn => {}
                _ = on.wait_for(|v| !*v) => {}
            }
        }
    }
}

/// Keep one listener per LAN address while LAN is on (rescanned every 30 s,
/// so a new Wi-Fi address is picked up); close them all when it goes off.
async fn lan_listeners(app: Arc<App>, lan: Arc<lan::Lan>) {
    use std::collections::HashMap;
    let mut on = lan.subscribe();
    let mut bound: HashMap<std::net::IpAddr, tokio::task::JoinHandle<()>> = HashMap::new();
    loop {
        let enabled = *on.borrow_and_update();
        if enabled {
            lan.refresh_hosts(true);
            let want = lan::lan_addresses();
            bound.retain(|ip, task| {
                let keep = want.contains(ip) && !task.is_finished();
                if !keep {
                    task.abort();
                }
                keep
            });
            for ip in want {
                if bound.contains_key(&ip) {
                    continue;
                }
                match TcpListener::bind((ip, lan.port())).await {
                    Ok(l) => {
                        println!("[server] LAN: listening on {}", std::net::SocketAddr::new(ip, lan.port()));
                        let (app, on) = (app.clone(), lan.subscribe());
                        bound.insert(ip, tokio::spawn(async move {
                            while let Ok((stream, peer)) = l.accept().await {
                                tokio::spawn(serve_connection(app.clone(), stream, peer, Some(on.clone())));
                            }
                        }));
                    }
                    Err(e) => eprintln!("[server] LAN: cannot listen on {ip}:{}: {e}", lan.port()),
                }
            }
        } else if !bound.is_empty() {
            for (_, task) in bound.drain() {
                task.abort();
            }
            println!("[server] LAN: off, network listeners closed");
        }
        tokio::select! {
            r = on.changed() => if r.is_err() { break },
            _ = tokio::time::sleep(std::time::Duration::from_secs(30)), if enabled => {}
        }
    }
    for (_, task) in bound.drain() {
        task.abort();
    }
}

#[cfg(test)]
mod lan_tests {
    use super::*;

    fn app(dir: &std::path::Path) -> App {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        std::fs::create_dir_all(dir).unwrap();
        App::new(Config { host: "127.0.0.1".into(), port: 8787, root, data: dir.to_path_buf() })
    }

    fn headers(token: Option<&str>) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("host", "127.0.0.1:8787".parse().unwrap());
        h.insert("content-type", "application/json".parse().unwrap());
        if let Some(t) = token {
            h.insert("authorization", format!("Bearer {t}").parse().unwrap());
        }
        h
    }

    async fn body(resp: Resp) -> (u16, String, String) {
        let status = resp.status().as_u16();
        let hdrs = format!("{:?}", resp.headers());
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (status, hdrs, String::from_utf8_lossy(&bytes).into_owned())
    }

    /// No request a non-loopback peer can make returns the write token, and
    /// every write is refused before the token check, even with the token.
    #[tokio::test]
    async fn lan_peers_never_get_the_token_or_write() {
        let dir = std::env::temp_dir().join(format!("llmq-lan-app-{}", std::process::id()));
        let app = app(&dir);
        let token = app.token.clone();
        let paths = ["/api/session", "/api/session?x=1", "/api/quota-state", "/api/settings", "/api/summary", "/api/health", "/api/cards", "/api/cards/claude-5h", "/api/cards/claude-5h/refresh", "/", "/index.html", "/cards", "/API/SESSION", "/api/session/", "//api/session"];
        for method in ["GET", "HEAD", "OPTIONS", "PUT", "POST", "DELETE", "PATCH"] {
            for path in paths {
                for auth in [None, Some(token.as_str())] {
                    let (status, hdrs, text) = body(app.handle(false, method, path, &headers(auth), b"{}").await).await;
                    assert!(!text.contains(&token) && !hdrs.contains(&token), "{method} {path} leaked the token");
                    if !matches!(method, "GET" | "HEAD" | "OPTIONS") {
                        assert_eq!(status, 403, "{method} {path} from LAN must be 403");
                    }
                }
            }
        }
        let (status, _, _) = body(app.handle(false, "GET", "/api/session", &headers(None), b"").await).await;
        assert_eq!(status, 403);
        // The same machine still gets it.
        let (status, _, text) = body(app.handle(true, "GET", "/api/session", &headers(None), b"").await).await;
        assert_eq!(status, 200);
        assert!(text.contains(&token));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn lan_peers_read_and_lan_hosts_pass_only_while_on() {
        let dir = std::env::temp_dir().join(format!("llmq-lan-host-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let lan = lan::Lan::load(&dir, 8787);
        let app = App::with_lan(Config { host: "127.0.0.1".into(), port: 8787, root, data: dir.clone() }, lan.clone());
        let Some(ip) = lan::primary_ipv4() else { return };
        let mut h = HeaderMap::new();
        h.insert("host", format!("{ip}:8787").parse().unwrap());
        assert_eq!(body(app.handle(false, "GET", "/api/health", &h, b"").await).await.0, 403, "LAN host refused while off");
        lan.set_enabled(true).unwrap();
        assert_eq!(body(app.handle(false, "GET", "/api/health", &h, b"").await).await.0, 200);
        assert_eq!(lan.network_url(), Some(format!("http://{ip}:8787/")));
        lan.set_enabled(false).unwrap();
        assert_eq!(body(app.handle(false, "GET", "/api/health", &h, b"").await).await.0, 403);
        let _ = std::fs::remove_dir_all(dir);
    }
}
