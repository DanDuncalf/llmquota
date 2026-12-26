//! Express 4 response conventions: `res.json`/`res.send` with a weak ETag and
//! 304 revalidation, and finalhandler's HTML error pages.

use bytes::Bytes;
use http_body_util::Full;
use hyper::header::{HeaderName, HeaderValue};
use hyper::{HeaderMap, Response, StatusCode};
use sha1::{Digest, Sha1};

pub type Resp = Response<Full<Bytes>>;

/// Port of the `etag` package for string bodies (`res.send` uses it weak).
pub fn weak_etag(body: &[u8]) -> String {
    if body.is_empty() {
        return "W/\"0-2jmj7l5rSw0yVb/vlWAYkK/YBwk\"".to_string();
    }
    let digest = Sha1::digest(body);
    format!("W/\"{:x}-{}\"", body.len(), &base64(&digest)[..27])
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for k in 0..4 {
            out.push(if k <= chunk.len() { T[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

pub fn response(status: u16, headers: &[(&str, String)], body: impl Into<Bytes>) -> Resp {
    let mut r = Response::new(Full::new(body.into()));
    *r.status_mut() = StatusCode::from_u16(status).unwrap();
    for (k, v) in headers {
        r.headers_mut().append(
            HeaderName::from_bytes(k.as_bytes()).unwrap(),
            HeaderValue::from_str(v).unwrap(),
        );
    }
    r
}

/// The `fresh` package: does the request's validator match this response?
pub fn is_fresh(req: &HeaderMap, etag: Option<&str>, last_modified: Option<&str>) -> bool {
    let get = |n: &str| req.get(n).and_then(|v| v.to_str().ok());
    let inm = get("if-none-match");
    let ims = get("if-modified-since");
    if inm.is_none() && ims.is_none() {
        return false;
    }
    if get("cache-control").is_some_and(|cc| cc.contains("no-cache")) {
        return false;
    }
    if let Some(inm) = inm.filter(|v| *v != "*") {
        let Some(etag) = etag else { return false };
        let strip = |s: &str| s.trim().trim_start_matches("W/").to_string();
        if !inm.split(',').any(|t| strip(t) == strip(etag)) {
            return false;
        }
    }
    if let Some(ims) = ims {
        let (Some(lm), Ok(ims)) = (last_modified, httpdate::parse_http_date(ims)) else { return false };
        match httpdate::parse_http_date(lm) {
            Ok(lm) if lm <= ims => {}
            _ => return false,
        }
    }
    true
}

/// `res.send(body)` with Express's ETag and freshness check. `content_type`
/// is the full header value.
pub fn send(req: &HeaderMap, status: u16, content_type: &str, body: Vec<u8>) -> Resp {
    let etag = weak_etag(&body);
    let fresh = (200..300).contains(&status) || status == 304;
    if fresh && is_fresh(req, Some(&etag), None) {
        return response(304, &[("ETag", etag)], Bytes::new());
    }
    response(status, &[("Content-Type", content_type.to_string()), ("ETag", etag)], body)
}

pub fn json(req: &HeaderMap, status: u16, body: String) -> Resp {
    send(req, status, "application/json; charset=utf-8", body.into_bytes())
}

/// The `escape-html` package.
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// finalhandler's `createHtmlDocument`: escape, newlines → `<br>`, double
/// spaces → ` &nbsp;`.
pub fn html_document(title: &str, message: &str) -> String {
    let body = escape_html(message).replace('\n', "<br>").replace("  ", " &nbsp;");
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>{title}</title>\n</head>\n<body>\n<pre>{body}</pre>\n</body>\n</html>\n"
    )
}

pub fn error_headers() -> Vec<(&'static str, String)> {
    vec![
        ("Content-Security-Policy", "default-src 'none'".to_string()),
        ("X-Content-Type-Options", "nosniff".to_string()),
        ("Content-Type", "text/html; charset=utf-8".to_string()),
    ]
}

/// finalhandler's 404 for an unmatched request: `Cannot <METHOD> <url>`.
pub fn not_found(method: &str, original_url: &str) -> Resp {
    let page = html_document("Error", &format!("Cannot {method} {original_url}"));
    response(404, &error_headers(), page)
}

/// finalhandler's page for an error object. Outside production it shows the
/// error's stack (`name: message` plus frames); in production only the status
/// message.
pub fn error_page(status: u16, stack: &str, extra: &[(&str, String)]) -> Resp {
    let production = std::env::var("NODE_ENV").is_ok_and(|v| v == "production");
    let text = if production {
        StatusCode::from_u16(status).unwrap().canonical_reason().unwrap_or("").to_string()
    } else {
        stack.to_string()
    };
    let mut headers: Vec<(&str, String)> = extra.to_vec();
    headers.extend(error_headers());
    response(status, &headers, html_document("Error", &text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etag_matches_express() {
        assert_eq!(weak_etag(br#"{"ok":true}"#), "W/\"b-Ai2R8hgEarLmHKwesT1qcY913ys\"");
    }

    #[test]
    fn html_document_matches_finalhandler() {
        let page = html_document("Error", "a <b>\n  c");
        assert!(page.contains("<pre>a &lt;b&gt;<br> &nbsp;c</pre>"), "{page}");
    }
}
