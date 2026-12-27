//! Provider logos for the compact list: `GET /api/cards/:id/logo` on the
//! loopback API (the daemon fetches the site favicon as PNG and caches it),
//! one background request per card, decoded to RGBA for a texture.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logo {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

enum State {
    Pending,
    Ready(Logo),
    Taken,
    Missing,
}

#[derive(Clone)]
pub struct LogoFetcher {
    base: String,
    /// A remote server's key, sent as `X-LLMQuota-Key`.
    key: Option<String>,
    /// An https:// server's certificate fingerprint.
    fp: Option<String>,
    state: Arc<Mutex<HashMap<String, State>>>,
}

impl LogoFetcher {
    pub fn new(base: String) -> Self {
        Self { base, key: None, fp: None, state: Arc::default() }
    }

    /// Logos from another server (a fresh cache: card ids differ between servers).
    pub fn for_server(base: String, key: Option<String>, fp: Option<String>) -> Self {
        Self { base, key, fp, state: Arc::default() }
    }

    /// The decoded logo, once, the first time it is ready (the caller keeps
    /// the texture). Starts the request on first use. `None` while pending,
    /// after it was taken, or when the card has no logo.
    pub fn take(&self, card_id: &str) -> Option<Logo> {
        let mut map = self.state.lock().unwrap();
        match map.get(card_id) {
            None => {
                map.insert(card_id.to_string(), State::Pending);
                let url = format!("{}/api/cards/{}/logo", self.base, encode_segment(card_id));
                let state = self.state.clone();
                let id = card_id.to_string();
                let key = self.key.clone();
                let fp = self.fp.clone();
                thread::spawn(move || {
                    let logo = fetch(&url, key.as_deref(), fp.as_deref());
                    let next = logo.map_or(State::Missing, State::Ready);
                    state.lock().unwrap().insert(id, next);
                });
                None
            }
            Some(State::Ready(_)) => match map.insert(card_id.to_string(), State::Taken) {
                Some(State::Ready(logo)) => Some(logo),
                _ => None,
            },
            Some(_) => None,
        }
    }
}

fn encode_segment(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn fetch(url: &str, key: Option<&str>, fp: Option<&str>) -> Option<Logo> {
    let agent = crate::client::agent_for(fp, Duration::from_secs(20));
    let mut req = agent.get(url);
    if let Some(k) = key {
        req = req.set(crate::client::KEY_HEADER, k);
    }
    let res = req.call().ok()?;
    use std::io::Read;
    let mut bytes = Vec::new();
    res.into_reader().take(512 * 1024).read_to_end(&mut bytes).ok()?;
    decode_png(&bytes)
}

/// PNG bytes to straight RGBA8.
#[allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]
pub fn decode_png(bytes: &[u8]) -> Option<Logo> {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let px = &buf[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => px.to_vec(),
        png::ColorType::Rgb => px.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => px.chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Grayscale => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None, // EXPAND turns palettes into RGB(A)
    };
    (w > 0 && h > 0 && rgba.len() == w * h * 4).then_some(Logo { width: w, height: h, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_tiny_png() {
        // 1x1 opaque red, written with the png crate itself.
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 1, 1);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&[255, 0, 0]).unwrap();
        }
        assert_eq!(decode_png(&out), Some(Logo { width: 1, height: 1, rgba: vec![255, 0, 0, 255] }));
        assert_eq!(decode_png(b"not a png"), None);
        assert_eq!(encode_segment("a b/c"), "a%20b%2Fc");
    }
}
