//! Optional HTTPS for remote access (off by default). When it is on, every
//! listener looks at the first byte of each connection: a TLS handshake gets
//! HTTPS with a self-signed certificate, plain HTTP is served only to loopback
//! peers, and anyone else gets `400 tls_required`. Links then start with
//! `https://` and carry the certificate's SHA-256 (`fp`), which the desktop
//! clients pin, so no certificate authority is involved.
//!
//! The certificate (ECDSA P-256) is made once in `<data>/tls/` and kept until
//! that folder is deleted. The switch is kept in `<data>/tls.json`, beside
//! `lan.json`; `LLMQUOTA_TLS=1` or `0` overrides it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio_rustls::TlsAcceptor;

pub const ENV: &str = "LLMQUOTA_TLS";

struct Cert {
    acceptor: TlsAcceptor,
    fp: String,
}

pub struct Tls {
    data: Option<PathBuf>,
    on: std::sync::atomic::AtomicBool,
    cert: RwLock<Option<Cert>>,
}

impl Tls {
    /// The switch for this data folder, with the certificate loaded (or made)
    /// when it is on.
    pub fn load(data: &Path) -> Arc<Tls> {
        let on = match std::env::var(ENV).as_deref() {
            Ok("1") => true,
            Ok("0") => false,
            _ => saved(data),
        };
        let tls = Arc::new(Tls { data: Some(data.to_path_buf()), on: false.into(), cert: RwLock::new(None) });
        if on {
            if let Err(e) = tls.apply(true) {
                eprintln!("[server] HTTPS stays off: {e}");
            }
        }
        tls
    }

    /// HTTPS that is never turned on (the parity server, tests).
    pub fn disabled() -> Arc<Tls> {
        Arc::new(Tls { data: None, on: false.into(), cert: RwLock::new(None) })
    }

    /// For tests: on, with a certificate in `dir`.
    pub fn enabled_in(dir: &Path) -> std::io::Result<Arc<Tls>> {
        let tls = Arc::new(Tls { data: Some(dir.to_path_buf()), on: false.into(), cert: RwLock::new(None) });
        tls.apply(true)?;
        Ok(tls)
    }

    pub fn is_enabled(&self) -> bool {
        self.on.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The certificate's fingerprint while HTTPS is on.
    pub fn fingerprint(&self) -> Option<String> {
        if !self.is_enabled() {
            return None;
        }
        self.cert.read().unwrap().as_ref().map(|c| c.fp.clone())
    }

    pub(crate) fn acceptor(&self) -> Option<TlsAcceptor> {
        if !self.is_enabled() {
            return None;
        }
        self.cert.read().unwrap().as_ref().map(|c| c.acceptor.clone())
    }

    /// Turn HTTPS on or off and remember the choice. Turning it on makes the
    /// certificate the first time.
    pub fn set_enabled(&self, on: bool) -> std::io::Result<()> {
        self.apply(on)?;
        if let Some(d) = &self.data {
            std::fs::write(d.join("tls.json"), format!("{{\n  \"enabled\": {on}\n}}\n"))?;
        }
        Ok(())
    }

    fn apply(&self, on: bool) -> std::io::Result<()> {
        if on {
            let mut cert = self.cert.write().unwrap();
            if cert.is_none() {
                let dir = self.data.as_ref().map(|d| d.join("tls")).ok_or_else(|| std::io::Error::other("no data folder"))?;
                *cert = Some(load_or_make(&dir)?);
            }
        }
        self.on.store(on, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

/// The saved switch in `<data>/tls.json`.
pub fn saved(data: &Path) -> bool {
    std::fs::read(data.join("tls.json")).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).is_some_and(|v| v["enabled"] == true)
}

/// Save the switch without a running daemon (`llmquota tls on|off`); the
/// daemon makes the certificate when it starts.
pub fn save_switch(data: &Path, on: bool) -> std::io::Result<()> {
    std::fs::write(data.join("tls.json"), format!("{{\n  \"enabled\": {on}\n}}\n"))
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    #[cfg(not(unix))]
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// The names a browser would check: this machine's name and its addresses.
fn names() -> Vec<String> {
    let mut v = vec!["localhost".to_string(), "127.0.0.1".to_string()];
    if let Some(h) = crate::lan::hostname() {
        let h = h.to_lowercase();
        if !h.contains('.') {
            v.push(format!("{h}.local"));
        }
        v.push(h);
    }
    v.extend(crate::lan::lan_addresses().iter().map(|ip| ip.to_string()));
    v.dedup();
    v
}

fn load_or_make(dir: &Path) -> std::io::Result<Cert> {
    let (cert_path, key_path) = (dir.join("cert.der"), dir.join("key.der"));
    let (cert, key) = match (std::fs::read(&cert_path), std::fs::read(&key_path)) {
        (Ok(c), Ok(k)) if !c.is_empty() && !k.is_empty() => (c, k),
        _ => {
            std::fs::create_dir_all(dir)?;
            let made = rcgen::generate_simple_self_signed(names()).map_err(|e| std::io::Error::other(format!("cannot make a certificate: {e}")))?;
            let (c, k) = (made.cert.der().to_vec(), made.key_pair.serialize_der());
            write_private(&key_path, &k)?;
            write_private(&cert_path, &c)?;
            (c, k)
        }
    };
    let fp = llmquota_core::access::fingerprint(&cert);
    // ring, as reqwest already uses here: aws-lc-rs would add a C toolchain
    // step to every build for post-quantum key exchange a LAN doesn't need.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(std::io::Error::other)?
        .with_no_client_auth()
        .with_single_cert(vec![CertificateDer::from(cert)], PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)))
        .map_err(|e| std::io::Error::other(format!("the certificate in {} is unusable ({e}): delete that folder to make a new one", dir.display())))?;
    let mut config = config;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Cert { acceptor: TlsAcceptor::from(Arc::new(config)), fp })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn certificate_is_made_once_and_kept() {
        let dir = std::env::temp_dir().join(format!("lq-tls-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = Tls::load(&dir);
        assert!(!a.is_enabled());
        assert_eq!(a.fingerprint(), None);
        a.set_enabled(true).unwrap();
        let fp = a.fingerprint().unwrap();
        assert_eq!(fp.len(), llmquota_core::link::FP_LEN);
        assert!(saved(&dir));
        // A restart keeps the certificate, so links stay valid.
        let b = Tls::load(&dir);
        assert_eq!(b.fingerprint().as_deref(), Some(fp.as_str()));
        b.set_enabled(false).unwrap();
        assert_eq!(b.fingerprint(), None);
        assert!(!saved(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
