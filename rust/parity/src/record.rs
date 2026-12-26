//! Run scenarios against a server and turn responses into golden records.

use crate::corpus::{Scenario, Step};
use crate::http::{self, Request, Response};
use crate::normalize;
use crate::sandbox::{Sandbox, PARITY_NOW_MS};
use crate::server::{Running, Target};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

/// Headers compared besides status and Content-Type.
const WHITELIST: &[&str] = &[
    "Accept-Ranges",
    "Allow",
    "Cache-Control",
    "Content-Range",
    "Content-Security-Policy",
    "ETag",
    "Last-Modified",
    "Location",
    "Retry-After",
    "X-Content-Type-Options",
];

/// Bodies up to this size are stored inline in the record.
const INLINE_MAX: usize = 2048;

/// A record plus the full body text, kept out of the record for blob storage.
pub struct Recorded {
    pub value: Value,
    pub blob: Option<(String, String)>,
}

fn sha256_hex(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn fill_port(req: &Request, port: u16) -> Request {
    let p = port.to_string();
    Request {
        headers: req.headers.iter().map(|(k, v)| (k.clone(), v.replace("{port}", &p))).collect(),
        ..req.clone()
    }
}

fn request_value(req: &Request) -> Value {
    let headers: Map<String, Value> = req.headers.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect();
    let body = if req.body.len() > INLINE_MAX {
        Value::String(format!("<{} bytes, sha256 {}>", req.body.len(), sha256_hex(&req.body)))
    } else {
        Value::String(String::from_utf8_lossy(&req.body).into_owned())
    };
    json!({ "method": req.method, "path": req.path, "headers": headers, "body": body })
}

fn file_change(bytes: Option<&Vec<u8>>, roots: &[String]) -> Value {
    match bytes {
        None => Value::Null,
        Some(b) => match std::str::from_utf8(b) {
            Ok(s) if s.len() <= 64 * 1024 => Value::String(normalize::text(s, roots)),
            _ => json!({ "sha256": sha256_hex(b), "len": b.len() }),
        },
    }
}

/// `shown` is the request as written in the corpus (with `{port}`), so the
/// record does not change with the port.
/// `etag_body` is the body the ETag was computed over: the response's own,
/// or for HEAD and 304 replies the body of the matching GET.
fn response_record(id: &str, shown: &Request, resp: &Response, etag_body: &[u8], roots: &[String]) -> Recorded {
    let req = shown;
    let mut headers = Map::new();
    for name in WHITELIST {
        if let Some(v) = resp.header(name) {
            // A JSON body that embeds the sandbox path gets a different ETag on
            // every run; record the formula instead when it holds.
            let v = if name.eq_ignore_ascii_case("etag") && v == normalize::express_etag(etag_body) {
                "<express-etag-of-body>".to_string()
            } else {
                normalize::text(v, roots)
            };
            headers.insert(name.to_string(), Value::String(v));
        }
    }
    let is_static = !req.path.starts_with("/api");
    let mut blob = None;
    let body = match std::str::from_utf8(&resp.body) {
        Ok(s) if s.len() <= INLINE_MAX => json!({ "text": normalize::text(s, roots) }),
        Ok(s) if !(is_static && s.len() > 4096) && s.len() <= 256 * 1024 => {
            let text = normalize::text(s, roots);
            let sha = sha256_hex(text.as_bytes());
            let v = json!({ "blob": sha, "len": text.len() });
            blob = Some((sha, text));
            v
        }
        _ => json!({ "sha256": sha256_hex(&resp.body), "len": resp.body.len() }),
    };
    Recorded {
        value: json!({
            "id": id,
            "request": request_value(req),
            "status": resp.status,
            "content_type": resp.header("content-type"),
            "headers": headers,
            "body": body,
        }),
        blob,
    }
}

fn mutating(req: &Request) -> bool {
    !matches!(req.method.as_str(), "GET" | "HEAD" | "OPTIONS")
}

fn data_changes(before: &BTreeMap<String, Vec<u8>>, after: &BTreeMap<String, Vec<u8>>, roots: &[String]) -> Value {
    let mut out = Map::new();
    for key in before.keys().chain(after.keys()) {
        let (b, a) = (before.get(key), after.get(key));
        if b != a && !out.contains_key(key) {
            out.insert(key.clone(), json!({ "before": file_change(b, roots), "after": file_change(a, roots) }));
        }
    }
    Value::Object(out)
}

pub fn run(target: &Target, repo: &Path, sc: &Scenario, tz: &str) -> io::Result<Vec<Recorded>> {
    let sb = Sandbox::new(repo, &repo.join("rust/parity/fixtures").join(&sc.fixture))?;
    let mut env = vec![("TZ".to_string(), tz.to_string())];
    env.extend(sc.env.iter().cloned());
    let srv = Running::start(target, &sb, &env)?;
    let mut roots = vec![sb.root().to_string_lossy().into_owned()];
    if let Ok(c) = sb.root().canonicalize() {
        roots.push(c.to_string_lossy().into_owned());
    }
    let mut now = PARITY_NOW_MS;
    let mut out = Vec::new();
    for step in &sc.steps {
        let (id, raw, revalidate) = match step {
            Step::Advance(ms) => {
                now += ms;
                srv.set_clock(now)?;
                continue;
            }
            Step::Send { id, req } => (id, req, false),
            Step::Revalidate { id, req } => (id, req, true),
        };
        if sc.fresh_each {
            sb.restore_data()?;
        }
        let req = fill_port(raw, srv.port());
        let before = if mutating(&req) { Some(sb.snapshot_data()?) } else { None };
        let resp = http::send(srv.port(), &req)?;
        let etag_body = if req.method == "HEAD" {
            http::send(srv.port(), &Request { method: "GET".into(), ..req.clone() })?.body
        } else {
            resp.body.clone()
        };
        let mut rec = response_record(id, raw, &resp, &etag_body, &roots);
        if let Some(before) = before {
            rec.value["data_changes"] = data_changes(&before, &sb.snapshot_data()?, &roots);
        }
        out.push(rec);
        if revalidate {
            if let Some(etag) = resp.header("etag") {
                let mut again = req.clone();
                again.headers.push(("If-None-Match".into(), etag.to_string()));
                let resp2 = http::send(srv.port(), &again)?;
                let mut shown = raw.clone();
                shown.headers.push(("If-None-Match".into(), "<ETag of the first reply>".into()));
                out.push(response_record(&format!("{id} (If-None-Match)"), &shown, &resp2, &resp.body, &roots));
            }
        }
    }
    Ok(out)
}
