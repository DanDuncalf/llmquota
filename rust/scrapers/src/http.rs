//! HTTP that behaves like Node's global `fetch` as the TS scrapers use it.
//!
//! - Same default request headers as Node 22's fetch, so upstreams see the
//!   same client; caller headers replace defaults case-insensitively.
//! - Same error text: `HTTP <status> from <url>` (the URL as the caller wrote
//!   it), `fetch failed` for network errors, `This operation was aborted`
//!   for timeouts.
//! - HTTPS_PROXY / HTTP_PROXY / NO_PROXY from the Ctx environment are honored
//!   (spec decision; Node ignores them).
//! - With the `parity` feature, PARITY_UPSTREAM rewrites the wire URL to the
//!   replay server, exactly as rust/parity/seams/fetch-replay.mjs does.

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::{redirect, Client, Method, Url};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

const NODE_DEFAULTS: &[(&str, &str)] = &[
    ("accept", "*/*"),
    ("accept-language", "*"),
    ("sec-fetch-mode", "cors"),
    ("user-agent", "node"),
    ("accept-encoding", "gzip, deflate"),
];

#[derive(Clone, Debug, Default)]
pub enum Body {
    #[default]
    None,
    /// A string body: Node adds `content-type: text/plain;charset=UTF-8`
    /// unless the caller set one.
    Text(String),
    /// URLSearchParams: `application/x-www-form-urlencoded;charset=UTF-8`.
    Form(String),
}

#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Body,
    /// `redirect: 'follow'` (Node default) vs `'manual'`.
    pub follow: bool,
    pub timeout_ms: u64,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Request {
        Request { method: "GET".into(), url: url.into(), headers: vec![], body: Body::None, follow: true, timeout_ms: 15_000 }
    }
    pub fn post(url: impl Into<String>, body: Body) -> Request {
        Request { method: "POST".into(), body, ..Request::get(url) }
    }
    pub fn header(mut self, k: &str, v: impl Into<String>) -> Request {
        self.headers.push((k.to_string(), v.into()));
        self
    }
    pub fn manual(mut self) -> Request {
        self.follow = false;
        self
    }
}

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub headers: HeaderMap,
    pub text: String,
}

impl Response {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
    pub fn header(&self, k: &str) -> Option<&str> {
        self.headers.get(k).and_then(|v| v.to_str().ok())
    }
}

/// Every failure a scraper can see. `status` is set for HttpError.
#[derive(Clone, Debug, Default)]
pub struct Error {
    pub message: String,
    pub status: Option<u16>,
    pub url: String,
    pub body: String,
    pub retry_after: Option<i64>,
    /// `err instanceof HttpError` (status set by a non-2xx fetch).
    pub http: bool,
    /// A provider's "login can no longer be refreshed" error (ClaudeAuthError).
    pub auth: bool,
}

impl Error {
    pub fn msg(m: impl Into<String>) -> Error {
        Error { message: m.into(), ..Default::default() }
    }
    pub fn http(status: u16, url: &str, body: &str, retry_after: Option<i64>) -> Error {
        Error {
            message: format!("HTTP {status} from {url}"),
            status: Some(status),
            url: url.to_string(),
            body: js_slice(body, 400),
            retry_after,
            http: true,
            auth: false,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<String> for Error {
    fn from(s: String) -> Error {
        Error::msg(s)
    }
}
impl From<&str> for Error {
    fn from(s: &str) -> Error {
        Error::msg(s)
    }
}

/// `text.slice(0, n)` counts UTF-16 units; close enough on char boundaries.
fn js_slice(s: &str, n: usize) -> String {
    let mut units = 0;
    let mut end = 0;
    for (i, c) in s.char_indices() {
        units += c.len_utf16();
        if units > n {
            break;
        }
        end = i + c.len_utf8();
    }
    s[..end].to_string()
}

pub struct Http {
    follow: Client,
    manual: Client,
    upstream: Option<String>,
    retries: u32,
    timeout_ms: u64,
}

impl Http {
    pub fn new(env: &HashMap<String, String>) -> Http {
        let build = |policy: redirect::Policy| {
            let mut b = Client::builder().redirect(policy).no_proxy();
            for p in proxies(env) {
                b = b.proxy(p);
            }
            b.build().expect("http client")
        };
        let get = |k: &str| env.get(k).map(String::as_str);
        Http {
            follow: build(redirect::Policy::limited(20)),
            manual: build(redirect::Policy::none()),
            upstream: if cfg!(feature = "parity") { get("PARITY_UPSTREAM").filter(|v| !v.is_empty()).map(str::to_string) } else { None },
            // Math.max(1, Number(SCRAPE_HTTP_RETRIES ?? 3))
            retries: get("SCRAPE_HTTP_RETRIES").and_then(|v| v.trim().parse::<f64>().ok()).map(|n| n.max(1.0) as u32).unwrap_or(3),
            timeout_ms: get("SCRAPE_HTTP_TIMEOUT_MS").and_then(|v| v.trim().parse::<f64>().ok()).map(|n| n as u64).unwrap_or(15_000),
        }
    }

    /// Default per-request timeout (HTTP_TIMEOUT_MS).
    pub fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    fn wire_url(&self, url: &Url) -> String {
        match &self.upstream {
            Some(up) => {
                let host = match url.port() {
                    Some(p) => format!("{}:{p}", url.host_str().unwrap_or("")),
                    None => url.host_str().unwrap_or("").to_string(),
                };
                let q = url.query().map(|q| format!("?{q}")).unwrap_or_default();
                format!("{up}/{}/{host}{}{q}", url.scheme(), url.path())
            }
            None => url.to_string(),
        }
    }

    /// One `fetch` + `res.text()`. Never retries.
    pub async fn fetch(&self, req: &Request) -> Result<Response, Error> {
        let parsed = Url::parse(&req.url).map_err(|_| Error::msg(format!("Failed to parse URL from {}", req.url)))?;
        let wire = self.wire_url(&parsed);
        let method = Method::from_bytes(req.method.as_bytes()).unwrap_or(Method::GET);
        let client = if req.follow { &self.follow } else { &self.manual };
        let mut headers = HeaderMap::new();
        for (k, v) in NODE_DEFAULTS {
            headers.insert(*k, HeaderValue::from_static(v));
        }
        let (body, ctype) = match &req.body {
            Body::None => (None, None),
            Body::Text(s) => (Some(s.clone()), Some("text/plain;charset=UTF-8")),
            Body::Form(s) => (Some(s.clone()), Some("application/x-www-form-urlencoded;charset=UTF-8")),
        };
        if let Some(ct) = ctype {
            headers.insert("content-type", HeaderValue::from_static(ct));
        }
        for (k, v) in &req.headers {
            let (Ok(name), Ok(val)) = (HeaderName::from_bytes(k.to_ascii_lowercase().as_bytes()), HeaderValue::from_str(v)) else {
                return Err(Error::msg(format!("Headers.append: \"{v}\" is an invalid header value.")));
            };
            headers.insert(name, val);
        }
        let mut rb = client.request(method, &wire).headers(headers).timeout(Duration::from_millis(req.timeout_ms));
        if let Some(b) = body {
            rb = rb.body(b);
        }
        let res = rb.send().await.map_err(net_error)?;
        let status = res.status().as_u16();
        let headers = res.headers().clone();
        let bytes = res.bytes().await.map_err(net_error)?;
        Ok(Response { status, headers, text: String::from_utf8_lossy(&bytes).into_owned() })
    }

    /// `httpJson`: retries 5xx and network errors (400 ms x attempt), throws
    /// HttpError on other non-2xx, parses JSON (empty body = `{}`).
    pub async fn json(&self, req: Request) -> Result<Value, Error> {
        let mut last = Error::msg("undefined");
        for attempt in 1..=self.retries {
            let r = async {
                let res = self.fetch(&req).await?;
                if !res.ok() {
                    return Err(Error::http(res.status, &req.url, &res.text, None));
                }
                parse_body(&res.text)
            }
            .await;
            match r {
                Ok(v) => return Ok(v),
                Err(e) => {
                    let fatal = e.http && e.status.is_some_and(|s| s < 500);
                    last = e;
                    if fatal {
                        return Err(last);
                    }
                    if attempt < self.retries {
                        tokio::time::sleep(Duration::from_millis(400 * attempt as u64)).await;
                    }
                }
            }
        }
        Err(last)
    }

    /// `httpJsonMeta`: one attempt, manual redirects unless the caller asked
    /// otherwise, Retry-After parsed, and JSON errors never echo the body.
    pub async fn json_meta(&self, mut req: Request, now_ms: i64) -> Result<(Value, Response), Error> {
        if req.follow {
            req.follow = false;
        }
        self.json_meta_as_is(req, now_ms).await
    }

    /// `httpJsonMeta` with the caller's explicit redirect choice.
    pub async fn json_meta_as_is(&self, req: Request, now_ms: i64) -> Result<(Value, Response), Error> {
        let res = self.fetch(&req).await?;
        if !res.ok() {
            return Err(Error::http(res.status, &req.url, &res.text, parse_retry_after(res.header("retry-after"), now_ms)));
        }
        let data = if res.text.is_empty() {
            Value::Object(Default::default())
        } else {
            llmquota_core::jsparse::parse(&res.text).map_err(|_| {
                let u = Url::parse(&req.url).ok();
                let origin = u.as_ref().map(|u| u.origin().ascii_serialization()).unwrap_or_default();
                let path = u.as_ref().map(|u| u.path().to_string()).unwrap_or_default();
                Error::msg(format!("invalid JSON response from {origin}{path} (HTTP {})", res.status))
            })?
        };
        Ok((data, res))
    }
}

/// `text ? JSON.parse(text) : {}` with V8's error message.
pub fn parse_body(text: &str) -> Result<Value, Error> {
    if text.is_empty() {
        return Ok(Value::Object(Default::default()));
    }
    llmquota_core::jsparse::parse(text).map_err(Error::msg)
}

fn net_error(e: reqwest::Error) -> Error {
    if e.is_timeout() {
        Error::msg("This operation was aborted")
    } else {
        Error::msg("fetch failed")
    }
}

/// `parseRetryAfter`: integer seconds or an HTTP date.
pub fn parse_retry_after(raw: Option<&str>, now_ms: i64) -> Option<i64> {
    let t = raw?.trim();
    if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) {
        return t.parse().ok();
    }
    let at = jiff::fmt::rfc2822::parse(t).ok().map(|z| z.timestamp().as_millisecond())?;
    Some(((at - now_ms) as f64 / 1000.0).ceil().max(0.0) as i64)
}

/// `NO_PROXY` plus loopback: llama.cpp and the local Ollama daemon must
/// never be sent to a proxy (spec: proxy use is for provider calls only).
fn no_proxy_list(user: Option<&str>) -> String {
    let mut list = String::from("localhost,127.0.0.1,::1");
    if let Some(u) = user.map(str::trim).filter(|u| !u.is_empty()) {
        list.push(',');
        list.push_str(u);
    }
    list
}

fn proxies(env: &HashMap<String, String>) -> Vec<reqwest::Proxy> {
    let get = |a: &str, b: &str| env.get(a).or_else(|| env.get(b)).filter(|v| !v.is_empty()).cloned();
    let no = reqwest::NoProxy::from_string(&no_proxy_list(get("NO_PROXY", "no_proxy").as_deref()));
    let mut out = Vec::new();
    let mut add = |p: Result<reqwest::Proxy, reqwest::Error>| {
        if let Ok(p) = p {
            out.push(p.no_proxy(no.clone()));
        }
    };
    if let Some(v) = get("HTTPS_PROXY", "https_proxy") {
        add(reqwest::Proxy::https(v));
    }
    if let Some(v) = get("HTTP_PROXY", "http_proxy") {
        add(reqwest::Proxy::http(v));
    }
    if let Some(v) = get("ALL_PROXY", "all_proxy") {
        add(reqwest::Proxy::all(v));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_after_forms() {
        assert_eq!(parse_retry_after(Some(" 30 "), 0), Some(30));
        assert_eq!(parse_retry_after(None, 0), None);
        assert_eq!(parse_retry_after(Some("Thu, 01 Jan 1970 00:01:00 GMT"), 0), Some(60));
        assert_eq!(parse_retry_after(Some("soon"), 0), None);
    }

    #[test]
    fn slice_counts_utf16() {
        assert_eq!(js_slice("abc", 2), "ab");
        assert_eq!(js_slice("😀x", 2), "😀");
        assert_eq!(js_slice("😀x", 1), "");
    }
}

#[cfg(test)]
mod proxy_tests {
    #[test]
    fn loopback_never_goes_through_a_proxy() {
        assert_eq!(super::no_proxy_list(None), "localhost,127.0.0.1,::1");
        assert_eq!(super::no_proxy_list(Some(" corp.example ")), "localhost,127.0.0.1,::1,corp.example");
    }
}
