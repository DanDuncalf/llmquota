//! TLS for a link with `fp`: the client accepts exactly the certificate whose
//! SHA-256 (in base32) is the link's fingerprint, and nothing else. No
//! certificate authority is involved, so a self-signed certificate works and
//! a different one, even a publicly trusted one, is refused.

use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};

#[allow(deprecated)]
fn provider() -> rustls::crypto::CryptoProvider {
    // ring, as the rest of the workspace uses; see server/src/tls.rs.
    rustls::crypto::ring::default_provider()
}

#[derive(Debug)]
pub struct Pinned {
    fp: String,
    algs: rustls::crypto::WebPkiSupportedAlgorithms,
}

impl Pinned {
    pub fn new(fp: &str) -> Pinned {
        Pinned { fp: fp.to_ascii_uppercase(), algs: provider().signature_verification_algorithms }
    }
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(&self, end_entity: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        if crate::access::fingerprint(end_entity) == self.fp {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("the server's certificate doesn't match its link".into()))
        }
    }

    fn verify_tls12_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.algs)
    }

    fn verify_tls13_signature(&self, m: &[u8], c: &CertificateDer<'_>, d: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

/// A client config that trusts only the certificate with fingerprint `fp`.
pub fn client_config(fp: &str) -> Arc<rustls::ClientConfig> {
    let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(provider()))
        .with_safe_default_protocol_versions()
        .expect("ring supports the default TLS versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned::new(fp)))
        .with_no_client_auth();
    Arc::new(cfg)
}
