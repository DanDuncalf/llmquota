//! Remote access keys (design: "llmquota remote access keys and multiple
//! servers"). Two 128-bit keys, read-only and admin, kept in
//! `<data>/access-key.json` and written as 26 characters of Crockford base32.
//! Loopback never needs one; every other peer sends one in `X-LLMQuota-Key`.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use subtle::ConstantTimeEq;

const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Characters in a key: 128 bits in 26 base32 digits (130 bits; the top two are 0).
pub const KEY_LEN: usize = 26;

/// Crockford base32 of `bytes`, big-endian, left-padded with zero bits to a
/// whole number of digits.
pub fn b32_encode(bytes: &[u8]) -> String {
    let bits = bytes.len() * 8;
    let digits = bits.div_ceil(5);
    let pad = digits * 5 - bits;
    let bit = |i: usize| -> u8 {
        // i counts from the first (padding) bit.
        if i < pad {
            return 0;
        }
        let j = i - pad;
        (bytes[j / 8] >> (7 - j % 8)) & 1
    };
    (0..digits)
        .map(|d| {
            let v = (0..5).fold(0u8, |acc, k| (acc << 1) | bit(d * 5 + k));
            CROCKFORD[v as usize] as char
        })
        .collect()
}

/// One base32 digit, read the forgiving Crockford way: any case, O as 0, I and L as 1.
fn digit(c: char) -> Option<u8> {
    let c = match c.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        c => c,
    };
    CROCKFORD.iter().position(|&b| b as char == c).map(|p| p as u8)
}

/// The digits of a pasted key with spaces and hyphens dropped.
pub fn key_chars(s: &str) -> Vec<char> {
    s.chars().filter(|c| !c.is_whitespace() && *c != '-').collect()
}

/// Decode a key as a person might type it. `None` unless it is exactly 128 bits.
pub fn decode(s: &str) -> Option<[u8; 16]> {
    let chars = key_chars(s);
    if chars.len() != KEY_LEN {
        return None;
    }
    let mut n: u128 = 0;
    for (i, c) in chars.iter().enumerate() {
        let v = digit(*c)?;
        if i == 0 && v > 7 {
            return None; // would need more than 128 bits
        }
        n = (n << 5) | v as u128;
    }
    Some(n.to_be_bytes())
}

/// The canonical form of a pasted key (upper case, no hyphens), if valid.
pub fn normalize(s: &str) -> Option<String> {
    decode(s).map(|b| b32_encode(&b))
}

/// A new key from the OS random source.
pub fn generate() -> String {
    let b: [u8; 16] = crate::encoding::random_bytes(16).try_into().expect("16 bytes");
    b32_encode(&b)
}

/// `3QZ7-K9M2-D4X8-V1R6-T0N5-B2C7-HF`, for reading aloud.
pub fn group(key: &str) -> String {
    key.chars().collect::<Vec<_>>().chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

/// SHA-256 of a certificate (DER), as the `fp` in an https link.
pub fn fingerprint(der: &[u8]) -> String {
    b32_encode(&Sha256::digest(der))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Read,
    Admin,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Read => "read",
            Role::Admin => "admin",
        }
    }

    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "read" => Some(Role::Read),
            "admin" => Some(Role::Admin),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub key: String,
    pub created_at: String,
    /// Set by `LLMQUOTA_ACCESS_KEY` / `LLMQUOTA_ADMIN_KEY`: not saved, not resettable.
    pub from_env: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Keys {
    pub read: Key,
    pub admin: Key,
}

pub const READ_ENV: &str = "LLMQUOTA_ACCESS_KEY";
pub const ADMIN_ENV: &str = "LLMQUOTA_ADMIN_KEY";

pub fn file(data: &Path) -> PathBuf {
    data.join("access-key.json")
}

fn now() -> String {
    jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn new_key() -> Key {
    Key { key: generate(), created_at: now(), from_env: false }
}

fn parse_file(v: &Value, field: &str) -> Option<Key> {
    let k = &v[field];
    Some(Key { key: normalize(k["key"].as_str()?)?, created_at: k["created_at"].as_str().unwrap_or("").to_string(), from_env: false })
}

impl Keys {
    /// Read `<data>/access-key.json`, making both keys the first time. A file
    /// that can't be read as keys is moved to `access-key.json.bad` and
    /// replaced. The environment overrides each key; an override that isn't
    /// a valid key is an error, so a typo never runs with a key nobody knows.
    pub fn load_or_create(data: &Path, env: &dyn Fn(&str) -> Option<String>) -> std::io::Result<Keys> {
        let path = file(data);
        let saved = match std::fs::read(&path) {
            Ok(bytes) => {
                let parsed = serde_json::from_slice::<Value>(&bytes).ok().and_then(|v| Some((parse_file(&v, "read_key")?, parse_file(&v, "admin_key")?)));
                if parsed.is_none() {
                    let bad = data.join("access-key.json.bad");
                    eprintln!("[access] {} is not a valid key file: moved to {} and made new keys", path.display(), bad.display());
                    std::fs::rename(&path, &bad)?;
                }
                parsed
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let mut keys = match saved {
            Some((read, admin)) => Keys { read, admin },
            None => {
                let keys = Keys { read: new_key(), admin: new_key() };
                keys.save(data)?;
                keys
            }
        };
        for (var, slot) in [(READ_ENV, &mut keys.read), (ADMIN_ENV, &mut keys.admin)] {
            if let Some(raw) = env(var).filter(|v| !v.trim().is_empty()) {
                let key = normalize(&raw).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("{var} is not a 26-character key")))?;
                *slot = Key { key, created_at: String::new(), from_env: true };
            }
        }
        Ok(keys)
    }

    /// Write the file atomically, readable by this user only. Keys from the
    /// environment are not written; the file keeps what it had.
    pub fn save(&self, data: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(data)?;
        let path = file(data);
        let old = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let field = |k: &Key, name: &str| -> Value {
            match (&old, k.from_env) {
                (Some(o), true) => o[name].clone(),
                _ => json!({ "key": k.key, "created_at": k.created_at }),
            }
        };
        let v = json!({ "version": 1, "read_key": field(&self.read, "read_key"), "admin_key": field(&self.admin, "admin_key") });
        let tmp = data.join("access-key.json.tmp");
        std::fs::write(&tmp, format!("{}\n", serde_json::to_string_pretty(&v).unwrap_or_default()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp, &path)
    }

    pub fn get(&self, role: Role) -> &Key {
        match role {
            Role::Read => &self.read,
            Role::Admin => &self.admin,
        }
    }

    /// Which key `presented` is, if any. Both keys are compared every time,
    /// by SHA-256 in constant time, so timing shows neither a match nor which.
    pub fn role_of(&self, presented: &str) -> Option<Role> {
        let Some(norm) = normalize(presented) else {
            return None;
        };
        let p = Sha256::digest(norm.as_bytes());
        let read: bool = p.ct_eq(&Sha256::digest(self.read.key.as_bytes())).into();
        let admin: bool = p.ct_eq(&Sha256::digest(self.admin.key.as_bytes())).into();
        match (read, admin) {
            (_, true) => Some(Role::Admin),
            (true, _) => Some(Role::Read),
            _ => None,
        }
    }

    /// Replace one key and save. Refused for a key set by the environment.
    pub fn reset(&mut self, data: &Path, role: Role) -> Result<String, String> {
        let var = if role == Role::Read { READ_ENV } else { ADMIN_ENV };
        if self.get(role).from_env {
            return Err(format!("the {} key is set by {var}; change it there", role.name()));
        }
        let fresh = new_key();
        let key = fresh.key.clone();
        match role {
            Role::Read => self.read = fresh,
            Role::Admin => self.admin = fresh,
        }
        self.save(data).map_err(|e| format!("cannot write {}: {e}", file(data).display()))?;
        Ok(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("llmq-access-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn keys_are_26_crockford_chars_of_128_bits() {
        for _ in 0..200 {
            let k = generate();
            assert_eq!(k.len(), KEY_LEN);
            assert!(k.bytes().all(|b| CROCKFORD.contains(&b)), "{k}");
            assert!(k.as_bytes()[0] <= b'7', "first digit holds 3 bits at most: {k}");
            assert_eq!(normalize(&k).as_deref(), Some(k.as_str()));
        }
        assert_eq!(b32_encode(&[0u8; 16]), "0".repeat(26));
        assert_eq!(b32_encode(&[0xff; 16]), format!("7{}", "Z".repeat(25)));
    }

    #[test]
    fn pasted_keys_are_forgiven() {
        let k = "3QZ7K9M2D4X8V1R6T0N5B2C7HF";
        assert_eq!(normalize("3qz7-k9m2-d4x8-v1r6-t0n5-b2c7-hf").as_deref(), Some(k));
        assert_eq!(normalize(" 3QZ7 K9M2 D4X8 V1R6 T0N5 B2C7 HF ").as_deref(), Some(k));
        assert_eq!(normalize("3QZ7K9M2D4X8VIR6TON5B2C7HF").as_deref(), Some(k), "I->1, O->0");
        assert_eq!(normalize("3QZ7K9M2D4X8VLR6T0N5B2C7HF").as_deref(), Some(k), "L->1");
        assert_eq!(normalize("3QZ7K9M2D4X8V1R6T0N5B2C7H"), None, "short");
        assert_eq!(normalize("8QZ7K9M2D4X8V1R6T0N5B2C7HF"), None, "over 128 bits");
        assert_eq!(normalize("3QZ7K9M2D4X8V1R6T0N5B2C7HU"), None, "U is not a digit");
        assert_eq!(group(k), "3QZ7-K9M2-D4X8-V1R6-T0N5-B2C7-HF");
    }

    #[test]
    fn file_is_made_once_and_roles_match() {
        let d = tmp("file");
        let none = |_: &str| None;
        let a = Keys::load_or_create(&d, &none).unwrap();
        assert_ne!(a.read.key, a.admin.key);
        let b = Keys::load_or_create(&d, &none).unwrap();
        assert_eq!(a, b, "same keys on the next start");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(file(&d)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(a.role_of(&a.read.key), Some(Role::Read));
        assert_eq!(a.role_of(&group(&a.admin.key).to_lowercase()), Some(Role::Admin));
        assert_eq!(a.role_of(&generate()), None);
        assert_eq!(a.role_of(""), None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn reset_changes_one_key_and_env_overrides() {
        let d = tmp("reset");
        let none = |_: &str| None;
        let mut k = Keys::load_or_create(&d, &none).unwrap();
        let (old_read, old_admin) = (k.read.key.clone(), k.admin.key.clone());
        let new = k.reset(&d, Role::Read).unwrap();
        assert_ne!(new, old_read);
        assert_eq!(k.admin.key, old_admin);
        assert_eq!(k.role_of(&old_read), None);
        assert_eq!(Keys::load_or_create(&d, &none).unwrap().read.key, new);

        let env_key = "1MVA4E0WQ8RJ2KX6CS9TYH3PDG";
        let env = |v: &str| (v == ADMIN_ENV).then(|| env_key.to_lowercase());
        let mut e = Keys::load_or_create(&d, &env).unwrap();
        assert_eq!(e.admin.key, env_key);
        assert!(e.reset(&d, Role::Admin).is_err());
        e.reset(&d, Role::Read).unwrap();
        let saved = Keys::load_or_create(&d, &none).unwrap();
        assert_eq!(saved.admin.key, old_admin, "the env key is never written to the file");
        assert!(Keys::load_or_create(&d, &|v: &str| (v == READ_ENV).then(|| "nope".into())).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn corrupt_file_is_kept_aside() {
        let d = tmp("bad");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(file(&d), "{not json").unwrap();
        let k = Keys::load_or_create(&d, &|_: &str| None).unwrap();
        assert_eq!(k.read.key.len(), KEY_LEN);
        assert_eq!(std::fs::read_to_string(d.join("access-key.json.bad")).unwrap(), "{not json");
        let _ = std::fs::remove_dir_all(d);
    }
}
