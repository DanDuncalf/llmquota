//! Connection links: one fully qualified URL that carries a server's address
//! and a key, `http://192.168.0.99:8787/#key=<26 chars>[&fp=<52 chars>][&name=Office]`.
//! The key sits after `#`, which browsers never send. `rust/vectors/links.json`
//! is the shared table the C++ parser is tested against too.

use crate::access;
use std::net::{Ipv4Addr, Ipv6Addr};

pub const DEFAULT_PORT: u16 = 8787;
/// Characters in `fp`: SHA-256 in base32.
pub const FP_LEN: usize = 52;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub https: bool,
    /// As written in a URL: an IPv6 address keeps its brackets.
    pub host: String,
    pub port: u16,
    /// Canonical key (upper case, no hyphens).
    pub key: String,
    pub fp: Option<String>,
    pub name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkError {
    NoScheme,
    NotALink,
    NoKey,
    ShortKey,
    BadKey,
    NoFingerprint,
}

impl LinkError {
    pub fn code(self) -> &'static str {
        match self {
            LinkError::NoScheme => "no_scheme",
            LinkError::NotALink => "not_a_link",
            LinkError::NoKey => "no_key",
            LinkError::ShortKey => "short_key",
            LinkError::BadKey => "bad_key",
            LinkError::NoFingerprint => "no_fingerprint",
        }
    }

    /// What the Add server dialog says.
    pub fn message(self) -> &'static str {
        match self {
            LinkError::NoScheme => "Paste the whole link, starting with http:// or https://",
            LinkError::NotALink => "That isn't an llmquota link",
            LinkError::NoKey => "The key is missing",
            LinkError::ShortKey => "The key looks cut off (needs 26 characters)",
            LinkError::BadKey => "The key has characters a key can't have",
            LinkError::NoFingerprint => "This https link is missing its certificate fingerprint",
        }
    }
}

fn valid_hostname(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && h.split('.').all(|l| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                i += 1;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn pct_encode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// Split `host[:port]` into the host as written and the port.
fn authority(a: &str) -> Option<(String, u16)> {
    let (host, port) = if let Some(rest) = a.strip_prefix('[') {
        let close = rest.find(']')?;
        let inner = &rest[..close];
        inner.parse::<Ipv6Addr>().ok()?; // no zone ids
        (format!("[{}]", inner.to_ascii_lowercase()), &rest[close + 1..])
    } else {
        let (h, p) = match a.rfind(':') {
            Some(i) => (&a[..i], &a[i..]),
            None => (a, ""),
        };
        let h = h.to_ascii_lowercase();
        if h.parse::<Ipv4Addr>().is_err() && (!valid_hostname(&h) || h.bytes().all(|b| b.is_ascii_digit() || b == b'.')) {
            return None;
        }
        (h, p)
    };
    let port = match port {
        "" => DEFAULT_PORT,
        p => {
            let digits = p.strip_prefix(':')?;
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            match digits.parse::<u16>() {
                Ok(n) if n > 0 => n,
                _ => return None,
            }
        }
    };
    Some((host, port))
}

impl Link {
    pub fn parse(raw: &str) -> Result<Link, LinkError> {
        let s = raw.trim().trim_matches(|c| c == '"' || c == '\'' || c == '<' || c == '>').trim();
        let lower = s.to_ascii_lowercase();
        let (https, rest) = if lower.starts_with("https://") {
            (true, &s[8..])
        } else if lower.starts_with("http://") {
            (false, &s[7..])
        } else if s.contains("://") {
            return Err(LinkError::NotALink);
        } else {
            return Err(LinkError::NoScheme);
        };
        let (before, frag) = match rest.split_once('#') {
            Some((b, f)) => (b, Some(f)),
            None => (rest, None),
        };
        let (auth, path) = match before.find('/') {
            Some(i) => (&before[..i], &before[i..]),
            None => (before, ""),
        };
        if auth.contains('@') || before.contains('?') || !(path.is_empty() || path == "/") {
            return Err(LinkError::NotALink);
        }
        let (host, port) = authority(auth).ok_or(LinkError::NotALink)?;
        let (mut key, mut fp, mut name) = (None, None, None);
        for pair in frag.unwrap_or("").split('&').filter(|p| !p.is_empty()) {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            match k {
                "key" => key = Some(pct_decode(v)),
                "fp" => fp = Some(v.to_ascii_uppercase()),
                "name" => name = Some(pct_decode(v)).filter(|n| !n.trim().is_empty()),
                _ => {} // later fields: older clients ignore them
            }
        }
        let key = key.filter(|k| !k.trim().is_empty()).ok_or(LinkError::NoKey)?;
        let chars = access::key_chars(&key);
        if chars.len() < access::KEY_LEN {
            return Err(LinkError::ShortKey);
        }
        let key = access::normalize(&key).ok_or(LinkError::BadKey)?;
        let fp = match fp {
            Some(f) if f.len() == FP_LEN && f.bytes().all(|b| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(&b)) => Some(f),
            Some(_) => return Err(LinkError::NotALink),
            None => None,
        };
        if https && fp.is_none() {
            return Err(LinkError::NoFingerprint);
        }
        Ok(Link { https, host, port, key, fp: if https { fp } else { None }, name })
    }

    /// `http://host:port`, without a trailing slash.
    pub fn base_url(&self) -> String {
        format!("{}://{}:{}", if self.https { "https" } else { "http" }, self.host, self.port)
    }

    /// The link as generated: always fully qualified, port always written.
    pub fn format(&self) -> String {
        let mut s = format!("{}/#key={}", self.base_url(), self.key);
        if let (true, Some(fp)) = (self.https, &self.fp) {
            s.push_str(&format!("&fp={fp}"));
        }
        if let Some(n) = &self.name {
            s.push_str(&format!("&name={}", pct_encode(n)));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// The shared table, also run by the C++ client's tests.
    #[test]
    fn shared_vectors() {
        let v: Value = serde_json::from_str(include_str!("../../vectors/links.json")).unwrap();
        let cases = v["cases"].as_array().unwrap();
        assert!(cases.len() >= 20);
        for c in cases {
            let input = c["link"].as_str().unwrap();
            match Link::parse(input) {
                Ok(l) => {
                    let ok = &c["ok"];
                    assert!(ok.is_object(), "{input}: parsed, expected {}", c["error"]);
                    assert_eq!(l.https, ok["https"].as_bool().unwrap(), "{input}");
                    assert_eq!(l.host, ok["host"].as_str().unwrap(), "{input}");
                    assert_eq!(l.port as u64, ok["port"].as_u64().unwrap(), "{input}");
                    assert_eq!(l.key, ok["key"].as_str().unwrap(), "{input}");
                    assert_eq!(l.fp.as_deref(), ok["fp"].as_str(), "{input}");
                    assert_eq!(l.name.as_deref(), ok["name"].as_str(), "{input}");
                    if let Some(f) = ok["format"].as_str() {
                        assert_eq!(l.format(), f, "{input}");
                    }
                    assert_eq!(Link::parse(&l.format()).unwrap(), l, "format round-trips: {input}");
                }
                Err(e) => assert_eq!(Some(e.code()), c["error"].as_str(), "{input}"),
            }
        }
    }
}
