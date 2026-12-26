//! Upstream replay server: answers outbound scraper requests from a cassette
//! and logs every request (spec, parity layer 5).

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

/// Headers whose values are masked to their length in the log.
const SECRET_HEADERS: &[&str] = &["authorization", "cookie", "x-api-key", "api-key", "x-goog-api-key"];
/// Headers worth comparing (others vary with the HTTP client).
const LOGGED_HEADERS: &[&str] = &["accept", "authorization", "content-type", "cookie", "user-agent", "x-api-key", "api-key", "origin", "referer"];

pub struct Replay {
    pub port: u16,
    log: Arc<Mutex<Vec<Value>>>,
}

#[derive(Default)]
struct Cassette {
    /// (METHOD, url) → responses, served in order then the last repeats.
    entries: HashMap<(String, String), Vec<Value>>,
    served: HashMap<(String, String), usize>,
}

impl Cassette {
    fn load(v: &Value) -> Cassette {
        let mut c = Cassette::default();
        for e in v.as_array().into_iter().flatten() {
            let key = (e["method"].as_str().unwrap_or("GET").to_uppercase(), e["url"].as_str().unwrap_or("").to_string());
            c.entries.entry(key).or_default().push(e.clone());
        }
        c
    }

    fn answer(&mut self, method: &str, url: &str) -> Option<Value> {
        let key = (method.to_string(), url.to_string());
        let list = self.entries.get(&key)?;
        let n = self.served.entry(key).or_insert(0);
        let e = list[(*n).min(list.len() - 1)].clone();
        *n += 1;
        Some(e)
    }
}

fn masked(name: &str, value: &str) -> String {
    if SECRET_HEADERS.contains(&name) { format!("<{} chars>", value.len()) } else { value.to_string() }
}

/// `/<scheme>/<host><path>` → `<scheme>://<host><path>`.
pub fn original_url(path: &str) -> String {
    let rest = path.trim_start_matches('/');
    match rest.split_once('/') {
        Some((scheme, tail)) => {
            let (host, p) = tail.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((tail, "/".into()));
            format!("{scheme}://{host}{p}")
        }
        None => path.to_string(),
    }
}

impl Replay {
    pub fn start(cassette: &Value) -> std::io::Result<Replay> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let log = Arc::new(Mutex::new(Vec::new()));
        let cassette = Arc::new(Mutex::new(Cassette::load(cassette)));
        let (log2, cas2) = (log.clone(), cassette.clone());
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (log, cas) = (log2.clone(), cas2.clone());
                thread::spawn(move || {
                    let _ = serve(stream, &log, &cas);
                });
            }
        });
        Ok(Replay { port, log })
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// The request log, sorted so parallel scrapers compare stably.
    pub fn sorted_log(&self) -> Vec<Value> {
        let mut v = self.log.lock().unwrap().clone();
        v.sort_by_key(|e| crate_json(e));
        v
    }
}

fn crate_json(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

fn serve(stream: TcpStream, log: &Mutex<Vec<Value>>, cas: &Mutex<Cassette>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let mut parts = line.split_whitespace();
        let (method, path) = (parts.next().unwrap_or("").to_string(), parts.next().unwrap_or("/").to_string());
        let mut headers: Vec<(String, String)> = Vec::new();
        loop {
            let mut h = String::new();
            reader.read_line(&mut h)?;
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                headers.push((k.trim().to_lowercase(), v.trim().to_string()));
            }
        }
        let get = |n: &str| headers.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());
        let mut body = Vec::new();
        if let Some(len) = get("content-length").and_then(|v| v.parse::<usize>().ok()) {
            body.resize(len, 0);
            reader.read_exact(&mut body)?;
        } else if get("transfer-encoding").is_some_and(|v| v.contains("chunked")) {
            loop {
                let mut size = String::new();
                reader.read_line(&mut size)?;
                let n = usize::from_str_radix(size.trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0);
                let mut chunk = vec![0; n + 2];
                reader.read_exact(&mut chunk)?;
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..n]);
            }
        }
        let url = original_url(&path);
        let mut logged = serde_json::Map::new();
        for (k, v) in &headers {
            if LOGGED_HEADERS.contains(&k.as_str()) {
                logged.insert(k.clone(), json!(masked(k, v)));
            }
        }
        log.lock().unwrap().push(json!({
            "method": method,
            "url": url,
            "headers": logged,
            "body": String::from_utf8_lossy(&body),
        }));
        let answer = cas.lock().unwrap().answer(&method, &url);
        let mut out = stream.try_clone()?;
        match answer {
            Some(e) if e["drop"] == json!(true) => return Ok(()), // connection dropped
            Some(e) => {
                let status = e["status"].as_u64().unwrap_or(200);
                let body = match &e["body"] {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                let mut head = format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\n", body.len());
                for (k, v) in e["headers"].as_object().into_iter().flatten() {
                    head.push_str(&format!("{k}: {}\r\n", v.as_str().unwrap_or("")));
                }
                head.push_str("\r\n");
                out.write_all(head.as_bytes())?;
                out.write_all(body.as_bytes())?;
            }
            None => {
                let body = format!("parity: no cassette for {method} {url}");
                out.write_all(format!("HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes())?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_url_roundtrip() {
        assert_eq!(original_url("/https/api.example.com/v1/x?y=1"), "https://api.example.com/v1/x?y=1");
        assert_eq!(original_url("/http/127.0.0.1:8080/metrics"), "http://127.0.0.1:8080/metrics");
        assert_eq!(original_url("/https/host.example"), "https://host.example/");
    }

    #[test]
    fn cassette_serves_in_order_then_repeats() {
        let mut c = Cassette::load(&json!([
            {"method": "GET", "url": "https://a/x", "status": 500},
            {"method": "GET", "url": "https://a/x", "status": 200}
        ]));
        let s = |c: &mut Cassette| c.answer("GET", "https://a/x").unwrap()["status"].as_u64().unwrap();
        assert_eq!((s(&mut c), s(&mut c), s(&mut c)), (500, 200, 200));
        assert!(c.answer("GET", "https://b/").is_none());
    }
}
