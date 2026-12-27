//! `GET /api/cards/:id/logo`: the card's site logo as a small PNG, for the
//! native clients (no TLS stack, no ICO decoder). Fetched from Google's
//! favicon service for the card's `website` (else `url`) host and cached in
//! memory: a day when found, ten minutes when not. Mirrors src/server/index.ts.

use crate::{express, App};
use express::Resp;
use hyper::HeaderMap;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(24 * 60 * 60);
const MISS_TTL: Duration = Duration::from_secs(10 * 60);
const MAX_BYTES: usize = 256 * 1024;

fn cache() -> &'static Mutex<HashMap<String, (Instant, Option<Vec<u8>>)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, Option<Vec<u8>>)>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// `new URL(target).host`: the authority after the scheme, before any path.
pub(crate) fn host_of(target: &str) -> Option<String> {
    let rest = target.split_once("://")?.1;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let auth = &rest[..end];
    let host = auth.rsplit_once('@').map_or(auth, |(_, h)| h).to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

fn encode_component(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

async fn fetch(host: &str) -> Option<Vec<u8>> {
    if let Some((at, png)) = cache().lock().unwrap().get(host) {
        if at.elapsed() < if png.is_some() { TTL } else { MISS_TTL } {
            return png.clone();
        }
    }
    let url = format!("https://www.google.com/s2/favicons?sz=64&domain={}", encode_component(host));
    let png = async {
        let client = reqwest::Client::builder().timeout(Duration::from_secs(10)).build().ok()?;
        let res = client.get(url).send().await.ok()?;
        let png_type = res
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|t| t.starts_with("image/png"));
        if !res.status().is_success() || !png_type {
            return None;
        }
        let body = res.bytes().await.ok()?;
        (!body.is_empty() && body.len() <= MAX_BYTES).then(|| body.to_vec())
    }
    .await;
    cache().lock().unwrap().insert(host.to_string(), (Instant::now(), png.clone()));
    png
}

impl App {
    pub(crate) async fn card_logo(&self, h: &HeaderMap, id: &str) -> Resp {
        let reg = self.registry();
        let host = reg.find(id).and_then(|card| {
            let v = &card.value;
            v["website"].as_str().or_else(|| v["url"].as_str()).and_then(host_of)
        });
        let png = match host {
            Some(host) => fetch(&host).await,
            None => None,
        };
        match png {
            Some(png) => {
                let mut r = express::send(h, 200, "image/png", png);
                r.headers_mut().insert("cache-control", "max-age=86400".parse().unwrap());
                r
            }
            None => express::json(h, 404, r#"{"ok":false,"errors":["no logo for this card"]}"#.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_of_matches_url_host() {
        assert_eq!(host_of("https://www.anthropic.com/claude").as_deref(), Some("www.anthropic.com"));
        assert_eq!(host_of("https://Example.com:8443?x").as_deref(), Some("example.com:8443"));
        assert_eq!(host_of("not a url"), None);
        assert_eq!(encode_component("a.b:1"), "a.b%3A1");
    }
}
