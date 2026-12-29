//! llmquota HTTP server: a byte-compatible port of `src/server/index.ts`
//! (Express 4) and its static/SPA serving.

mod access;
mod api;
pub mod express;
pub mod lan;
mod routes;
mod statics;
mod refresh;
mod writes;
mod logo;
pub mod tls;
pub mod port;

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

/// The response header with the server's version (`0.14.3`).
pub const VERSION_HEADER: &str = "x-llmquota-version";

pub struct App {
    pub cfg: Config,
    allowed_hosts: Vec<String>,
    token: String,
    limiter: writes::Limiter,
    /// Process environment with `.env` underneath, read once at start (src/env.ts).
    env: std::collections::HashMap<String, String>,
    lan: Arc<lan::Lan>,
    tls: Arc<tls::Tls>,
    access: access::Access,
    port: Arc<port::PortState>,
}

impl App {
    pub fn new(cfg: Config) -> App {
        let lan = lan::Lan::disabled(cfg.port);
        App::with_lan(cfg, lan)
    }

    pub fn with_lan(cfg: Config, lan: Arc<lan::Lan>) -> App {
        App::with_remote(cfg, lan, tls::Tls::disabled())
    }

    pub fn with_remote(cfg: Config, lan: Arc<lan::Lan>, tls: Arc<tls::Tls>) -> App {
        let p = cfg.port;
        let allowed_hosts = [format!("{}:{p}", cfg.host), format!("127.0.0.1:{p}"), format!("localhost:{p}"), format!("[::1]:{p}")]
            .into_iter()
            .map(|h| h.to_lowercase())
            .collect();
        let token = api::load_or_create_token(&cfg.data);
        let limiter = std::sync::Mutex::new(writes::RateLimiter::new(llmquota_core::clock::now_ms()));
        let env = llmquota_core::env::load(&cfg.root);
        let access = access::Access::load(&cfg.data);
        let port = port::PortState::fixed(cfg.port);
        App { cfg, allowed_hosts, token, limiter, env, lan, tls, access, port }
    }

    /// The port state the daemon worked out (wanted, rolled, confirmed).
    pub fn with_port(mut self, port: Arc<port::PortState>) -> App {
        self.port = port;
        self
    }

    fn dist(&self) -> PathBuf {
        self.cfg.root.join("dist-ui")
    }

    /// The whole Express middleware chain for one request. `local` is true
    /// when the peer is this machine (a loopback address with no proxy header).
    pub async fn handle(&self, local: bool, method: &str, url: &str, headers: &HeaderMap, body: &[u8]) -> Resp {
        let who = if local { access::Who::Local } else { access::Who::Remote(std::net::IpAddr::from([0, 0, 0, 0])) };
        self.handle_from(who, method, url, headers, body).await
    }

    /// Every response says which llmquotad sent it, so a client can warn
    /// when its own version differs.
    pub async fn handle_from(&self, who: access::Who, method: &str, url: &str, headers: &HeaderMap, body: &[u8]) -> Resp {
        let mut resp = self.handle_inner(who, method, url, headers, body).await;
        resp.headers_mut().insert(VERSION_HEADER, hyper::header::HeaderValue::from_static(llmquota_core::text::APP_VERSION));
        resp
    }

    async fn handle_inner(&self, who: access::Who, method: &str, url: &str, headers: &HeaderMap, body: &[u8]) -> Resp {
        // Node's HTTP parser rejects an HTTP/1.1 request without Host.
        let Some(host) = headers.get("host") else {
            return express::response(400, &[], Bytes::new());
        };
        let path = url.split('?').next().unwrap_or("");
        let mut remote = None;
        match who {
            access::Who::Local => {
                // hostGuard (src/server/auth.ts)
                let host = host.to_str().unwrap_or("").to_lowercase();
                if host.is_empty() || !(self.allowed_hosts.contains(&host) || self.lan.allows_host(&host)) {
                    return express::json(headers, 403, r#"{"ok":false,"errors":["forbidden host"]}"#.into());
                }
            }
            access::Who::Remote(ip) => {
                // Every listener follows the LAN switch, a non-loopback API_HOST too.
                if !self.lan.is_enabled() {
                    return access::lan_off(headers);
                }
                if access::is_api(path) {
                    // A valid key is the credential, so the Host allow-list
                    // (against DNS rebinding of a keyless page) is not needed.
                    let role = match self.remote_role(ip, headers) {
                        Ok(r) => r,
                        Err(resp) => return resp,
                    };
                    let found = routes::find(method, path);
                    let card_exists = || found.as_ref().and_then(|(_, p)| p.first()).is_some_and(|id| self.registry().find(&routes::decode_param(id)).is_some());
                    let session = matches!(routes::find("GET", path), Some((routes::Route::Session, _)));
                    let route = if session { Some(routes::Route::Session) } else { found.as_ref().map(|(r, _)| *r) };
                    if let Some(denied) = self.remote_route_check(role, route, method, headers, card_exists) {
                        return denied;
                    }
                    remote = Some(role);
                } else if !matches!(method, "GET" | "HEAD" | "OPTIONS") {
                    return access::read_only(headers);
                }
                // The static page holds no data: no key and no Host check, so
                // a link with any hostname can load it and read its key.
            }
        }
        // express.json() runs for every request before routing.
        let body = match self.parse_body(headers, body) {
            Ok(v) => v,
            Err(page) => return page,
        };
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
            if let Some(resp) = self.api(route, &params, url, headers, &body, remote).await {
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
    async fn api(&self, route: routes::Route, params: &[String], url: &str, headers: &HeaderMap, body: &serde_json::Value, remote: Option<llmquota_core::access::Role>) -> Option<Resp> {
        use routes::Route;
        // A remote admin was checked in handle_from; locally, the write token.
        if remote.is_none()
            && matches!(
                route,
                Route::SettingsPut
                    | Route::CardPut
                    | Route::CardDelete
                    | Route::CardRefresh
                    | Route::CardsSelect
                    | Route::AccessPut
                    | Route::AccessReset
            )
        {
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
            Route::AccessGet => self.access_get(headers, remote, api::query_values(url, "claim").iter().any(|v| v == "1")),
            Route::AccessPut => self.access_put(headers, body),
            Route::AccessReset => self.access_reset(headers, body),
            Route::Discover => self.discover_get(headers),
            Route::CardsSelect => self.cards_select(headers, body),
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
    serve_with(listener, cfg, lan, tls::Tls::disabled(), shutdown).await
}

/// As `serve_with_lan`, with optional HTTPS for remote peers.
pub async fn serve_with(listener: TcpListener, cfg: Config, lan: Arc<lan::Lan>, tls: Arc<tls::Tls>, shutdown: impl std::future::Future<Output = ()>) -> std::io::Result<()> {
    let port = port::PortState::fixed(cfg.port);
    serve_with_port(listener, cfg, lan, tls, port, shutdown).await
}

/// As `serve_with`, with the port the daemon worked out, so the port dialog
/// can see a rolled port and ask for a restart on another one.
pub async fn serve_with_port(listener: TcpListener, cfg: Config, lan: Arc<lan::Lan>, tls: Arc<tls::Tls>, port: Arc<port::PortState>, shutdown: impl std::future::Future<Output = ()>) -> std::io::Result<()> {
    let app = Arc::new(App::with_remote(cfg, lan.clone(), tls).with_port(port));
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
    let loopback = lan::is_loopback_peer(&peer);
    // With HTTPS on, the first byte tells a TLS handshake (0x16) from plain
    // HTTP, so one port serves both: plain only to this machine.
    if let Some(acceptor) = app.tls.acceptor() {
        let mut first = [0u8; 1];
        match stream.peek(&mut first).await {
            Ok(1) if first[0] == 0x16 => {
                if let Ok(Ok(tls)) = tokio::time::timeout(std::time::Duration::from_secs(10), acceptor.accept(stream)).await {
                    serve_io(app, TokioIo::new(tls), peer, loopback, lan_on).await;
                }
                return;
            }
            Ok(1) if !loopback => {
                let svc = service_fn(|req: Request<Incoming>| async move { Ok::<_, Infallible>(access::tls_required(req.headers())) });
                let _ = http1::Builder::new().keep_alive(false).serve_connection(TokioIo::new(stream), svc).await;
                return;
            }
            Ok(1) => {}
            _ => return,
        }
    }
    serve_io(app, TokioIo::new(stream), peer, loopback, lan_on).await;
}

async fn serve_io<I>(app: Arc<App>, io: TokioIo<I>, peer: std::net::SocketAddr, loopback: bool, lan_on: Option<tokio::sync::watch::Receiver<bool>>)
where
    I: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let svc = service_fn(move |req: Request<Incoming>| {
        let app = app.clone();
        async move {
            let (parts, body) = req.into_parts();
            let body = body.collect().await.map(|b| b.to_bytes()).unwrap_or_default();
            let url = parts.uri.path_and_query().map(|p| p.as_str()).unwrap_or("/").to_string();
            let who = access::who(loopback, peer.ip(), &parts.headers);
            let resp = app.handle_from(who, parts.method.as_str(), &url, &parts.headers, &body).await;
            Ok::<_, Infallible>(resp)
        }
    });
    let conn = http1::Builder::new().serve_connection(io, svc);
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
    use access::Who;
    use llmquota_core::access::Role;

    fn root() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// An app whose LAN switch is on, in a fresh data folder.
    fn lan_app(name: &str) -> (App, Arc<lan::Lan>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("llmq-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let lan = lan::Lan::load(&dir, 8787);
        lan.set_enabled(true).unwrap();
        let app = App::with_remote(Config { host: "127.0.0.1".into(), port: 8787, root: root(), data: dir.clone() }, lan.clone(), tls::Tls::load(&dir));
        (app, lan, dir)
    }

    fn remote() -> Who {
        Who::Remote("192.168.1.9".parse().unwrap())
    }

    fn headers(host: &str, token: Option<&str>, key: Option<&str>) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("host", host.parse().unwrap());
        h.insert("content-type", "application/json".parse().unwrap());
        h.insert("content-length", "1".parse().unwrap()); // so express.json() reads the body
        if let Some(t) = token {
            h.insert("authorization", format!("Bearer {t}").parse().unwrap());
        }
        if let Some(k) = key {
            h.insert(access::KEY_HEADER, k.parse().unwrap());
        }
        h
    }

    async fn body(resp: Resp) -> (u16, String, String) {
        let status = resp.status().as_u16();
        let hdrs = format!("{:?}", resp.headers());
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (status, hdrs, String::from_utf8_lossy(&bytes).into_owned())
    }

    fn keys(app: &App) -> (String, String) {
        let k = app.access.keys.read().unwrap();
        (k.read.key.clone(), k.admin.key.clone())
    }

    /// No remote request, with any key, returns the write token or a key it
    /// was not given; without a key every API route is 401; the read-only
    /// key never writes; nobody remote reaches the session or key routes.
    #[tokio::test]
    async fn remote_peers_never_get_the_token_or_other_keys() {
        let (app, _lan, dir) = lan_app("remote-matrix");
        let token = app.token.clone();
        let (read, admin) = keys(&app);
        let paths = ["/api/session", "/api/session?x=1", "/api/quota-state", "/api/settings", "/api/summary", "/api/health", "/api/cards", "/api/cards/claude-5h", "/api/cards/claude-5h/refresh", "/api/access", "/api/access/reset", "/", "/index.html", "/cards", "/API/SESSION", "/api/session/", "//api/session"];
        for method in ["GET", "HEAD", "OPTIONS", "PUT", "POST", "DELETE", "PATCH"] {
            for path in paths {
                for key in [None, Some(read.as_str()), Some(admin.as_str())] {
                    for auth in [None, Some(token.as_str())] {
                        let h = headers("evil.example:8787", auth, key);
                        let (status, hdrs, text) = body(app.handle_from(remote(), method, path, &h, b"{}").await).await;
                        let seen = format!("{hdrs}{text}");
                        assert!(!seen.contains(&token), "{method} {path} leaked the token");
                        if key != Some(admin.as_str()) {
                            assert!(!seen.contains(&admin), "{method} {path} leaked the admin key");
                        }
                        if key != Some(read.as_str()) {
                            assert!(!seen.contains(&read), "{method} {path} leaked the read key");
                        }
                        let api = access::is_api(path);
                        let write = !matches!(method, "GET" | "HEAD" | "OPTIONS");
                        if api && key.is_none() {
                            assert!(status == 401 || status == 429, "{method} {path} without a key: {status}");
                        } else if write && key != Some(admin.as_str()) {
                            assert_eq!(status, 403, "{method} {path} must not write");
                        }
                        if method != "OPTIONS" && (matches!(routes::find("GET", path), Some((routes::Route::Session, _))) || path.starts_with("/api/access/")) {
                            assert!(status >= 400, "{method} {path} answered {status}");
                        }
                    }
                }
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn lan_switch_static_page_and_host_rules() {
        let (app, lan, dir) = lan_app("remote-lan");
        let (read, _) = keys(&app);
        let page = headers("office.tailnet.ts.net:8787", None, None);
        assert_eq!(body(app.handle_from(remote(), "GET", "/", &page, b"").await).await.0, 200, "the page loads from any hostname with no key");
        let (status, hdrs, text) = body(app.handle_from(remote(), "GET", "/api/health", &page, b"").await).await;
        assert_eq!(status, 401);
        assert!(text.contains(r#""error":"key_required""#) && text.contains(r#""server":"llmquota""#), "{text}");
        assert!(hdrs.to_lowercase().contains("www-authenticate"));
        let keyed = headers("office.tailnet.ts.net:8787", None, Some(&access_group(&read)));
        assert_eq!(body(app.handle_from(remote(), "GET", "/api/health", &keyed, b"").await).await.0, 200, "a valid key passes any Host");
        let wrong = headers("office.tailnet.ts.net:8787", None, Some(&llmquota_core::access::generate()));
        assert!(body(app.handle_from(remote(), "GET", "/api/health", &wrong, b"").await).await.2.contains("key_invalid"));
        lan.set_enabled(false).unwrap();
        let (status, _, text) = body(app.handle_from(remote(), "GET", "/api/health", &keyed, b"").await).await;
        assert_eq!((status, text.contains("lan_off")), (403, true), "LAN off refuses every remote peer, keyed or not");
        assert_eq!(body(app.handle_from(remote(), "GET", "/", &page, b"").await).await.0, 403);
        // This machine keeps today's Host guard.
        let local_ip = headers("192.168.1.5:8787", None, None);
        assert_eq!(body(app.handle_from(Who::Local, "GET", "/api/health", &local_ip, b"").await).await.0, 403, "forbidden host");
        assert_eq!(body(app.handle_from(Who::Local, "GET", "/api/health", &headers("127.0.0.1:8787", None, None), b"").await).await.0, 200);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn access_group(k: &str) -> String {
        llmquota_core::access::group(k).to_lowercase()
    }

    #[tokio::test]
    async fn admin_writes_and_owner_only_steps() {
        let (app, _lan, dir) = lan_app("remote-admin");
        let (read, admin) = keys(&app);
        let h = |key: &str| headers("192.168.1.5:8787", None, Some(key));
        let put = br#"{"alerts":{"used_pct_threshold":90}}"#;
        assert_eq!(body(app.handle_from(remote(), "PUT", "/api/settings", &h(&read), put).await).await.2.contains("read_only"), true);
        assert_eq!(body(app.handle_from(remote(), "PUT", "/api/settings", &h(&admin), put).await).await.0, 200, "admin changes settings with no write token");
        let mut cross = h(&admin);
        cross.insert("origin", "http://evil.example".parse().unwrap());
        assert_eq!(body(app.handle_from(remote(), "PUT", "/api/settings", &cross, put).await).await.0, 403);
        let mut same = h(&admin);
        same.insert("origin", "http://192.168.1.5:8787".parse().unwrap());
        assert_eq!(body(app.handle_from(remote(), "PUT", "/api/settings", &same, put).await).await.0, 200);
        // Existing card: reaches the handler (400 for a bad spec); new card and delete stay local.
        assert_eq!(body(app.handle_from(remote(), "PUT", "/api/cards/anthropic", &h(&admin), b"{}").await).await.0, 400);
        assert!(body(app.handle_from(remote(), "PUT", "/api/cards/brand-new", &h(&admin), b"{}").await).await.2.contains("owner_only"));
        assert!(body(app.handle_from(remote(), "DELETE", "/api/cards/anthropic", &h(&admin), b"").await).await.2.contains("owner_only"));
        for (m, p) in [("GET", "/api/session"), ("PUT", "/api/access"), ("POST", "/api/access/reset"), ("GET", "/api/discover"), ("POST", "/api/cards/select")] {
            assert!(body(app.handle_from(remote(), m, p, &h(&admin), br#"{"key":"read"}"#).await).await.2.contains("owner_only"), "{m} {p}");
            assert!(body(app.handle_from(remote(), m, p, &h(&read), br#"{"key":"read"}"#).await).await.2.contains("owner_only"), "{m} {p} (read)");
        }
        let (_, _, text) = body(app.handle_from(remote(), "GET", "/api/access", &h(&admin), b"").await).await;
        assert_eq!(text, r#"{"ok":true,"local":false,"role":"admin"}"#);
        assert!(app.remote_role("10.0.0.1".parse().unwrap(), &h(&read)).ok() == Some(Role::Read));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn port_dialog_confirms_or_asks_for_a_restart() {
        let (app, _lan, dir) = lan_app("port-dialog");
        let rolled = port::PortState::new(8787, 8788, false);
        let mut cfg = app.cfg.clone();
        cfg.port = 8788;
        let app = App::with_remote(cfg, lan::Lan::disabled(8788), tls::Tls::disabled()).with_port(rolled.clone());
        let token = app.token.clone();
        let local = |t: Option<&str>| headers("127.0.0.1:8788", t, None);
        let (plain, keyed) = (local(None), local(Some(&token)));
        let get = |url: &'static str| app.handle_from(Who::Local, "GET", url, &plain, b"");
        let v: serde_json::Value = serde_json::from_str(&body(get("/api/access?claim=1").await).await.2).unwrap();
        assert_eq!((v["port_wanted"].as_u64(), v["port_confirmed"].as_bool(), v["port_prompt"].as_bool()), (Some(8787), Some(false), Some(true)));
        let v: serde_json::Value = serde_json::from_str(&body(get("/api/access?claim=1").await).await.2).unwrap();
        assert_eq!(v["port_prompt"], false, "only the first asker shows the dialog");
        let put = |b: &'static [u8]| app.handle_from(Who::Local, "PUT", "/api/access", &keyed, b);
        assert_eq!(body(put(br#"{"port":"8790"}"#).await).await.0, 400);
        let (status, _, text) = body(put(br#"{"port":8788}"#).await).await;
        assert_eq!(status, 200, "{text}");
        assert!(!text.contains("restarting") && rolled.confirmed());
        assert_eq!(llmquota_core::port::load(&dir), Some(llmquota_core::port::Saved { port: 8788, wanted: 8787, confirmed: true }));
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let (status, _, text) = body(app.handle_from(Who::Local, "PUT", "/api/access", &local(Some(&token)), format!(r#"{{"port":{free}}}"#).as_bytes()).await).await;
        assert_eq!(status, 200, "{text}");
        assert!(text.contains(&format!(r#""restarting":{free}"#)));
        assert_eq!(rolled.restart_requested(), Some(free));
        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let busy = held.local_addr().unwrap().port();
        assert_eq!(body(app.handle_from(Who::Local, "PUT", "/api/access", &local(Some(&token)), format!(r#"{{"port":{busy}}}"#).as_bytes()).await).await.0, 409);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn local_reset_and_lan_switch() {
        let (app, lan, dir) = lan_app("remote-reset");
        let token = app.token.clone();
        let (read, admin) = keys(&app);
        let local = |t: Option<&str>| headers("127.0.0.1:8787", t, None);
        let (status, _, text) = body(app.handle_from(Who::Local, "GET", "/api/access", &local(None), b"").await).await;
        assert_eq!(status, 200);
        assert!(text.contains(&read) && text.contains(&admin) && text.contains(r#""local":true"#), "{text}");
        assert_eq!(body(app.handle_from(Who::Local, "POST", "/api/access/reset", &local(None), br#"{"key":"read"}"#).await).await.0, 401, "needs the write token");
        let (status, _, text) = body(app.handle_from(Who::Local, "POST", "/api/access/reset", &local(Some(&token)), br#"{"key":"read"}"#).await).await;
        assert_eq!(status, 200, "{text}");
        let (new_read, same_admin) = keys(&app);
        assert_ne!(new_read, read);
        assert_eq!(same_admin, admin);
        let h = |k: &str| headers("192.168.1.5:8787", None, Some(k));
        assert_eq!(body(app.handle_from(remote(), "GET", "/api/health", &h(&read), b"").await).await.0, 401, "the old key stops at once");
        assert_eq!(body(app.handle_from(remote(), "GET", "/api/health", &h(&new_read), b"").await).await.0, 200);
        let (status, _, _) = body(app.handle_from(Who::Local, "PUT", "/api/access", &local(Some(&token)), br#"{"lan":false}"#).await).await;
        assert_eq!(status, 200);
        assert!(!lan.is_enabled());
        assert_eq!(body(app.handle_from(Who::Local, "PUT", "/api/access", &local(Some(&token)), br#"{"tls":"on"}"#).await).await.0, 400);
        assert_eq!(body(app.handle_from(Who::Local, "PUT", "/api/access", &local(Some(&token)), br#"{"port":1}"#).await).await.0, 400);
        // HTTPS on: the links switch to https:// with the certificate's fingerprint; the keys stay.
        let (status, _, text) = body(app.handle_from(Who::Local, "PUT", "/api/access", &local(Some(&token)), br#"{"tls":true}"#).await).await;
        assert_eq!(status, 200, "{text}");
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["tls"], true);
        let fp = v["fp"].as_str().unwrap().to_string();
        assert_eq!(keys(&app).0, new_read);
        for l in v["read"]["links"].as_array().unwrap() {
            let l = llmquota_core::link::Link::parse(l.as_str().unwrap()).unwrap();
            assert!(l.https);
            assert_eq!(l.fp.as_deref(), Some(fp.as_str()));
        }
        let (_, _, text) = body(app.handle_from(Who::Local, "PUT", "/api/access", &local(Some(&token)), br#"{"tls":false}"#).await).await;
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["tls"], false);
        assert!(v["fp"].is_null());
        let _ = std::fs::remove_dir_all(dir);
    }

    async fn https_get(addr: std::net::SocketAddr, fp: &str, path: &str, key: &str) -> std::io::Result<String> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let cfg = llmquota_core::pin::client_config(fp);
        let tcp = tokio::net::TcpStream::connect(addr).await?;
        let name = rustls::pki_types::ServerName::IpAddress(addr.ip().into());
        let mut tls = tokio_rustls::TlsConnector::from(cfg).connect(name, tcp).await?;
        tls.write_all(format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\n{}: {key}\r\nConnection: close\r\n\r\n", access::KEY_HEADER).as_bytes()).await?;
        let mut out = String::new();
        tls.read_to_string(&mut out).await.ok();
        Ok(out)
    }

    async fn plain_get(addr: std::net::SocketAddr, path: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
        tcp.write_all(format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
        let mut out = String::new();
        tcp.read_to_string(&mut out).await.ok();
        out
    }

    #[tokio::test]
    async fn https_round_trip_pinning_and_tls_required() {
        let dir = std::env::temp_dir().join(format!("llmq-https-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let tls = tls::Tls::enabled_in(&dir).unwrap();
        let fp = tls.fingerprint().unwrap();
        let read = access::Access::load(&dir).keys.read().unwrap().read.key.clone();
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let lan = lan::Lan::disabled(addr.port());
        let cfg = Config { host: "127.0.0.1".into(), port: addr.port(), root: root(), data: dir.clone() };
        let server = tokio::spawn(serve_with(listener, cfg, lan, tls.clone(), std::future::pending()));
        // This machine keeps plain HTTP.
        assert!(plain_get(addr, "/api/health").await.starts_with("HTTP/1.1 200"));
        // A TLS handshake gets HTTPS, here too.
        let out = https_get(addr, &fp, "/api/health", &read).await.unwrap();
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        // A different certificate is refused by a pinning client.
        assert!(https_get(addr, &"A".repeat(llmquota_core::link::FP_LEN), "/api/health", &read).await.is_err());
        server.abort();

        // Another device asking in plain HTTP gets a clear refusal. That needs
        // a non-loopback address on this machine, which a CI runner may lack.
        if let Some(ip) = lan::lan_addresses().into_iter().find(|ip| ip.is_ipv4()) {
            let listener = TcpListener::bind((ip, 0)).await.unwrap();
            let addr = listener.local_addr().unwrap();
            let lan = lan::Lan::load(&dir, addr.port());
            lan.set_enabled(true).unwrap();
            let cfg = Config { host: ip.to_string(), port: addr.port(), root: root(), data: dir.clone() };
            let server = tokio::spawn(serve_with(listener, cfg, lan, tls.clone(), std::future::pending()));
            let out = plain_get(addr, "/api/health").await;
            assert!(out.starts_with("HTTP/1.1 400") && out.contains("tls_required"), "{out}");
            let out = https_get(addr, &fp, "/api/health", &read).await.unwrap();
            assert!(out.starts_with("HTTP/1.1 200"), "{out}");
            server.abort();
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn limiter_lets_a_valid_key_through() {
        let (app, _lan, dir) = lan_app("remote-limit");
        let (read, _) = keys(&app);
        let bad = headers("192.168.1.5:8787", None, Some("0000000000000000000000000Z"));
        let mut last = 0;
        for _ in 0..11 {
            last = body(app.handle_from(remote(), "GET", "/api/health", &bad, b"").await).await.0;
        }
        assert_eq!(last, 429);
        let good = headers("192.168.1.5:8787", None, Some(&read));
        assert_eq!(body(app.handle_from(remote(), "GET", "/api/health", &good, b"").await).await.0, 200);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn discover_and_cards_select_endpoints() {
        let (app, _lan, dir) = lan_app("discover-select");
        let token = app.token.clone();
        let plain = headers("127.0.0.1:8787", None, None);
        let authed = headers("127.0.0.1:8787", Some(&token), None);

        // Local GET /api/discover works.
        let (status, _, text) = body(app.handle_from(Who::Local, "GET", "/api/discover", &plain, b"").await).await;
        assert_eq!(status, 200, "{text}");
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["ok"], true);
        assert!(v["detected"].is_array());
        assert!(v["needs_onboarding"].is_boolean());

        // POST /api/cards/select requires the write token locally.
        let (status, _, _) = body(app.handle_from(Who::Local, "POST", "/api/cards/select", &plain, br#"{"dismiss_only":true}"#).await).await;
        assert_eq!(status, 401);

        // Validation error when shown is missing or not an array of strings.
        let (status, _, _) = body(app.handle_from(Who::Local, "POST", "/api/cards/select", &authed, br#"{"shown":"openai"}"#).await).await;
        assert_eq!(status, 400);

        // Applying a selection writes canonical overrides and sets onboarding-done.
        let (status, _, text) = body(app.handle_from(Who::Local, "POST", "/api/cards/select", &authed, br#"{"shown":["openai","deepseek"]}"#).await).await;
        assert_eq!(status, 200, "{text}");
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["ok"], true);
        assert!(dir.join("onboarding-done").exists());
        let reg = app.registry();
        assert!(reg.find("openai").unwrap().shown);
        assert!(reg.find("deepseek").unwrap().shown);
        assert!(!reg.find("anthropic").unwrap().shown);

        // Subsequent discover sees needs_onboarding == false.
        let (_, _, text) = body(app.handle_from(Who::Local, "GET", "/api/discover", &plain, b"").await).await;
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["needs_onboarding"], false);

        // dismiss_only succeeds and keeps onboarding-done.
        let (status, _, text) = body(app.handle_from(Who::Local, "POST", "/api/cards/select", &authed, br#"{"dismiss_only":true}"#).await).await;
        assert_eq!(status, 200, "{text}");

        let _ = std::fs::remove_dir_all(dir);
    }

    /// Provider secrets never leave: a sentinel in the environment shows up
    /// in no answer, local or remote.
    #[tokio::test]
    async fn no_provider_secret_in_any_answer() {
        const SENTINEL: &str = "sk-sentinel-4f1d2e9a7c";
        std::env::set_var("OPENAI_API_KEY", SENTINEL);
        std::env::set_var("ANTHROPIC_API_KEY", SENTINEL);
        let (app, _lan, dir) = lan_app("remote-secret");
        let (_, admin) = keys(&app);
        for path in ["/api/session", "/api/quota-state", "/api/quota-state?format=text", "/api/settings", "/api/summary", "/api/health", "/api/cards", "/api/discover", "/api/access", "/"] {
            for (who, h) in [(Who::Local, headers("127.0.0.1:8787", None, None)), (remote(), headers("192.168.1.5:8787", None, Some(&admin)))] {
                let (_, hdrs, text) = body(app.handle_from(who, "GET", path, &h, b"").await).await;
                assert!(!hdrs.contains(SENTINEL) && !text.contains(SENTINEL), "{path} leaked a provider key");
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn proxied_loopback_needs_a_key() {
        let mut h = headers("127.0.0.1:8787", None, None);
        h.insert("via", "1.1 nginx".parse().unwrap());
        assert!(matches!(access::who(true, "127.0.0.1".parse().unwrap(), &h), Who::Remote(_)));
    }
}
