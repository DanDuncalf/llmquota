//! `express.static` (serve-static + send) for `dist-ui/`, and `res.sendFile`
//! for the SPA fallback.

use crate::express::{self, Resp};
use bytes::Bytes;
use hyper::HeaderMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// What `express.static` decided for a GET/HEAD.
pub enum Static {
    Served(Resp),
    /// fallthrough: hand the request to the next handler.
    Next,
}

/// mime 1.x types with send's charset rule (text types and JS get UTF-8).
fn content_type(path: &Path) -> String {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let (mime, charset) = match ext.as_str() {
        "html" | "htm" => ("text/html", true),
        "js" => ("application/javascript", true),
        "css" => ("text/css", true),
        "json" | "map" => ("application/json", true),
        "svg" => ("image/svg+xml", false),
        "png" => ("image/png", false),
        "ico" => ("image/x-icon", false),
        "txt" => ("text/plain", true),
        "woff2" => ("font/woff2", false),
        "woff" => ("application/font-woff", false),
        _ => ("application/octet-stream", false),
    };
    if charset { format!("{mime}; charset=UTF-8") } else { mime.to_string() }
}

/// Decode `%xx`; `None` on bad escapes (send answers 400, which falls through).
fn decode(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// serve-static for `pathname` under `root`. `assets_immutable` mirrors the
/// server's setHeaders hook.
pub fn serve_static(root: &Path, pathname: &str, req: &HeaderMap, head: bool) -> Static {
    let Some(decoded) = decode(pathname) else { return Static::Next };
    // send refuses '..' segments and null bytes (403/400), which fall through.
    if decoded.contains('\0') || decoded.split(['/', '\\']).any(|s| s == "..") {
        return Static::Next;
    }
    let file = root.join(decoded.trim_start_matches('/'));
    let Ok(meta) = std::fs::metadata(&file) else { return Static::Next };
    if meta.is_dir() {
        if pathname.ends_with('/') {
            return Static::Next; // index: false → 404 → fallthrough
        }
        let location = format!("{pathname}/");
        let page = express::html_document("Redirecting", &format!("Redirecting to {location}"));
        let mut headers = express::error_headers();
        headers.retain(|(k, _)| *k != "Content-Type");
        headers.push(("Content-Type", "text/html; charset=UTF-8".into()));
        headers.push(("Location", location));
        return Static::Served(express::response(301, &headers, if head { String::new() } else { page }));
    }
    let in_assets = file.components().any(|c| c.as_os_str() == "assets");
    let cache = if in_assets { "public, max-age=31536000, immutable" } else { "no-cache" };
    Static::Served(send_file(&file, &meta, cache, req, head))
}

/// `res.sendFile(index.html)` for the SPA fallback (send's default cache header).
pub fn send_index(root: &Path, req: &HeaderMap, head: bool) -> Option<Resp> {
    let file: PathBuf = root.join("index.html");
    let meta = std::fs::metadata(&file).ok()?;
    Some(send_file(&file, &meta, "public, max-age=0", req, head))
}

/// The `range-parser` package with `combine: true`, for one size.
/// Ok(None): ignore the header; Ok(Some(r)): one satisfiable range; Err: 416.
fn parse_range(header: &str, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some((unit, spec)) = header.split_once('=') else { return Ok(None) };
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    for part in spec.split(',') {
        let Some((a, b)) = part.trim().split_once('-') else { return Ok(None) };
        let (start, end) = match (a.trim().parse::<u64>().ok(), b.trim().parse::<u64>().ok()) {
            (Some(s), Some(e)) => (s, e.min(size.saturating_sub(1))),
            (Some(s), None) if b.trim().is_empty() => (s, size.saturating_sub(1)),
            (None, Some(n)) if a.trim().is_empty() => (size.saturating_sub(n), size.saturating_sub(1)),
            _ => return Ok(None), // malformed → -2 → ignored
        };
        if start <= end && start < size {
            ranges.push((start, end));
        }
    }
    if ranges.is_empty() {
        return Err(());
    }
    if unit != "bytes" {
        return Ok(None);
    }
    ranges.sort();
    let mut combined: Vec<(u64, u64)> = Vec::new();
    for r in ranges {
        match combined.last_mut() {
            Some(last) if r.0 <= last.1 + 1 => last.1 = last.1.max(r.1),
            _ => combined.push(r),
        }
    }
    Ok(if combined.len() == 1 { Some(combined[0]) } else { None })
}

const RANGE_STACK: &str = "RangeNotSatisfiableError: Range Not Satisfiable\n    at createHttpError (node_modules/send/index.js:983:7)\n    at SendStream.error (node_modules/send/index.js:270:31)\n    at SendStream.send (node_modules/send/index.js:665:19)\n    at onstat (node_modules/send/index.js:724:10)\n    at FSReqCallback.oncomplete (node:fs:197:5)";

fn send_file(file: &Path, meta: &std::fs::Metadata, cache: &str, req: &HeaderMap, head: bool) -> Resp {
    let size = meta.len();
    let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
    let ms = mtime.duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let etag = format!("W/\"{size:x}-{ms:x}\"");
    let last_modified = httpdate::fmt_http_date(UNIX_EPOCH + std::time::Duration::from_secs((ms / 1000) as u64));
    let base = vec![
        ("Accept-Ranges", "bytes".to_string()),
        ("Cache-Control", cache.to_string()),
        ("Last-Modified", last_modified.clone()),
        ("ETag", etag.clone()),
    ];
    if express::is_fresh(req, Some(&etag), Some(&last_modified)) {
        return express::response(304, &base, Bytes::new());
    }
    let data = std::fs::read(file).unwrap_or_default();
    let mut headers = base.clone();
    headers.push(("Content-Type", content_type(file)));
    if let Some(range) = req.get("range").and_then(|v| v.to_str().ok()) {
        match parse_range(range, size) {
            Err(()) => {
                let mut extra = base;
                extra.push(("Content-Range", format!("bytes */{size}")));
                return express::error_page(416, RANGE_STACK, &extra);
            }
            Ok(Some((start, end))) => {
                headers.push(("Content-Range", format!("bytes {start}-{end}/{size}")));
                let body = if head { Vec::new() } else { data[start as usize..=end as usize].to_vec() };
                return express::response(206, &headers, body);
            }
            Ok(None) => {}
        }
    }
    express::response(200, &headers, if head { Vec::new() } else { data })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_follow_range_parser() {
        assert_eq!(parse_range("bytes=0-9", 295), Ok(Some((0, 9))));
        assert_eq!(parse_range("bytes=-5", 295), Ok(Some((290, 294))));
        assert_eq!(parse_range("bytes=100-", 295), Ok(Some((100, 294))));
        assert_eq!(parse_range("bytes=5000-6000", 295), Err(()));
        assert_eq!(parse_range("bytes=0-1,4-5", 295), Ok(None));
        assert_eq!(parse_range("items=0-1", 295), Ok(None));
    }
}
