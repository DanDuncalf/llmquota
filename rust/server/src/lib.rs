//! llmquota HTTP server: a byte-compatible port of `src/server/index.ts`
//! (Express 4) and its static/SPA serving.

mod api;
pub mod express;
mod routes;
mod statics;
mod refresh;
mod writes;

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
    /// `API_HOST`, `API_PORT`, `LLMQUOTA_ROOT`, `LLMQUOTA_DATA` (M1 layout).
    pub fn from_env() -> Config {
        let root = std::env::var_os("LLMQUOTA_ROOT").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let data = std::env::var_os("LLMQUOTA_DATA").map(PathBuf::from).unwrap_or_else(|| root.join("data"));
        Config {
            host: std::env::var("API_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
            port: std::env::var("API_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8787),
            root,
            data,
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
}

impl App {
    pub fn new(cfg: Config) -> App {
        let p = cfg.port;
        let allowed_hosts = [format!("{}:{p}", cfg.host), format!("127.0.0.1:{p}"), format!("localhost:{p}"), format!("[::1]:{p}")]
            .into_iter()
            .map(|h| h.to_lowercase())
            .collect();
        let token = api::load_or_create_token(&cfg.data);
        let limiter = std::sync::Mutex::new(writes::RateLimiter::new(llmquota_core::clock::now_ms()));
        let env = llmquota_core::env::load(&cfg.root);
        App { cfg, allowed_hosts, token, limiter, env }
    }

    fn dist(&self) -> PathBuf {
        self.cfg.root.join("dist-ui")
    }

    /// The whole Express middleware chain for one request.
    pub async fn handle(&self, method: &str, url: &str, headers: &HeaderMap, body: &[u8]) -> Resp {
        // Node's HTTP parser rejects an HTTP/1.1 request without Host.
        let Some(host) = headers.get("host") else {
            return express::response(400, &[], Bytes::new());
        };
        // hostGuard (src/server/auth.ts)
        let host = host.to_str().unwrap_or("").to_lowercase();
        if host.is_empty() || !self.allowed_hosts.contains(&host) {
            return express::json(headers, 403, r#"{"ok":false,"errors":["forbidden host"]}"#.into());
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
pub async fn serve(cfg: Config) -> std::io::Result<()> {
    let listener = TcpListener::bind((cfg.host.as_str(), cfg.port)).await?;
    serve_on(listener, cfg, std::future::pending()).await
}

/// Serve on a bound listener until `shutdown` resolves; then stop accepting.
pub async fn serve_on(listener: TcpListener, cfg: Config, shutdown: impl std::future::Future<Output = ()>) -> std::io::Result<()> {
    let app = Arc::new(App::new(cfg));
    tokio::pin!(shutdown);
    loop {
        let (stream, _) = tokio::select! {
            r = listener.accept() => r?,
            _ = &mut shutdown => return Ok(()),
        };
        let app = app.clone();
        tokio::spawn(async move {
            let svc = service_fn(move |req: Request<Incoming>| {
                let app = app.clone();
                async move {
                    let (parts, body) = req.into_parts();
                    let body = body.collect().await.map(|b| b.to_bytes()).unwrap_or_default();
                    let url = parts.uri.path_and_query().map(|p| p.as_str()).unwrap_or("/").to_string();
                    let resp = app.handle(parts.method.as_str(), &url, &parts.headers, &body).await;
                    Ok::<_, Infallible>(resp)
                }
            });
            let _ = http1::Builder::new().serve_connection(TokioIo::new(stream), svc).await;
        });
    }
}
