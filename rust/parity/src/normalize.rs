//! The declared normalizations (and nothing else): the sandbox root path, the
//! app version in `v<version>` labels, and
//! the path prefix of Node stack frames on Express's malformed-JSON page.

use sha1::{Digest, Sha1};
use std::sync::OnceLock;

/// The app version (`package.json`), shown as `v<version>` in text reports.
/// Every push bumps it, so goldens hold `v<VERSION>` instead.
pub static VERSION: OnceLock<String> = OnceLock::new();

/// Read `package.json` `version` once for `text`.
pub fn init_version(repo: &std::path::Path) {
    let v = std::fs::read_to_string(repo.join("package.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|j| j["version"].as_str().map(str::to_string));
    if let Some(v) = v {
        let _ = VERSION.set(v);
    }
}

/// Replace every spelling of the sandbox root (raw, canonical, and their
/// JSON-escaped forms for Windows backslashes) with `<ROOT>`, then mask stack
/// frame prefixes up to `node_modules`.
pub fn text(s: &str, roots: &[String]) -> String {
    let mut out = match VERSION.get() {
        Some(v) => s.replace(&format!("v{v}"), "v<VERSION>").replace(&format!("llmquota/{v}"), "llmquota/<VERSION>"),
        None => s.to_string(),
    };
    let mut spellings: Vec<String> = Vec::new();
    for r in roots {
        spellings.push(r.clone());
        spellings.push(r.replace('\\', "\\\\"));
        spellings.push(r.replace('\\', "/"));
    }
    // Longest first, so a canonical path that extends a raw one wins.
    spellings.sort_by_key(|s| std::cmp::Reverse(s.len()));
    spellings.dedup();
    for sp in spellings.iter().filter(|s| !s.is_empty()) {
        out = out.replace(sp.as_str(), "<ROOT>");
    }
    mask_node_modules(&slash_after_root(&out))
}

/// Windows paths after `<ROOT>` (raw or JSON-escaped backslashes) use `/`,
/// so goldens recorded on Linux hold on every OS.
fn slash_after_root(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("<ROOT>") {
        out.push_str(&rest[..i + 6]);
        rest = &rest[i + 6..];
        let end = rest.find(|c: char| c == '"' || c == ' ' || c == ')' || c == '\n' || c == ',').unwrap_or(rest.len());
        let (path, tail) = rest.split_at(end);
        out.push_str(&path.replace("\\\\", "/").replace('\\', "/"));
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// `at fn (/abs/path/node_modules/x.js:1:2)` → `at fn (<NM>/x.js:1:2)`. The
/// prefix runs back from `node_modules` to the nearest `(`, space or `;`.
fn mask_node_modules(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("node_modules") {
        let before = &rest[..i];
        let cut = before.rfind(['(', ' ', ';']).map(|j| j + 1).unwrap_or(0);
        out.push_str(&before[..cut]);
        out.push_str("<NM>");
        rest = &rest[i + "node_modules".len()..];
    }
    out.push_str(rest);
    out.replace("<NM>\\", "<NM>/")
}

/// Express 4's weak ETag for `res.send`/`res.json` bodies (the `etag` package):
/// `W/"<length hex>-<first 27 chars of base64 sha1>"`.
pub fn express_etag(body: &[u8]) -> String {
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
            if k <= chunk.len() {
                out.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_spellings_become_placeholder() {
        let roots = vec!["/tmp/sb-1".to_string(), "C:\\Temp\\sb-1".to_string()];
        assert_eq!(text("/tmp/sb-1/data/cards", &roots), "<ROOT>/data/cards");
        assert_eq!(text(r#"{"p":"C:\\Temp\\sb-1\\data\\cards"}"#, &roots), r#"{"p":"<ROOT>/data/cards"}"#);
    }

    #[test]
    fn stack_frames_are_masked() {
        let html = "SyntaxError: x<br> &nbsp; &nbsp;at parse (/home/u/repo/node_modules/body-parser/lib/types/json.js:92:19)<br> &nbsp; &nbsp;at /home/u/repo/node_modules/raw-body/index.js:1:2";
        assert_eq!(
            text(html, &[]),
            "SyntaxError: x<br> &nbsp; &nbsp;at parse (<NM>/body-parser/lib/types/json.js:92:19)<br> &nbsp; &nbsp;at <NM>/raw-body/index.js:1:2"
        );
    }

    #[test]
    fn etag_matches_express() {
        // From `require('etag')('{"ok":true}', {weak:true})` in Node.
        assert_eq!(express_etag(br#"{"ok":true}"#), "W/\"b-Ai2R8hgEarLmHKwesT1qcY913ys\"");
    }
}
