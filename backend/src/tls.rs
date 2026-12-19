//! Certificates, fingerprints and TLS configurations.
//!
//! LocalSend identifies a device in HTTPS mode by the SHA-256 hash of the DER
//! encoded certificate, rendered as uppercase hexadecimal. Each destination
//! therefore owns its own self-signed certificate.

use anyhow::{Context, Result};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, DistinguishedName, SignatureScheme};
use sha2::{Digest, Sha256};
use std::sync::Arc;

pub struct Identity {
    pub cert_pem: String,
    pub key_pem: String,
    pub fingerprint: String,
}

pub fn provider() -> Arc<CryptoProvider> {
    Arc::new({
        #[allow(deprecated)]
        rustls::crypto::ring::default_provider()
    })
}

/// Generate a new self-signed certificate (ECDSA P-256).
pub fn generate_identity(common_name: &str) -> Result<Identity> {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
    let mut params = rcgen::CertificateParams::new(Vec::<String>::new())?;
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, common_name);
    params.not_before = rcgen::date_time_ymd(1975, 1, 1);
    params.not_after = rcgen::date_time_ymd(4096, 1, 1);
    let cert = params.self_signed(&key)?;
    Ok(Identity {
        fingerprint: fingerprint_der(cert.der()),
        cert_pem: cert.pem(),
        key_pem: key.serialize_pem(),
    })
}

pub fn fingerprint_der(der: &[u8]) -> String {
    hex::encode_upper(Sha256::digest(der))
}

pub fn fingerprint_from_pem(cert_pem: &str) -> Result<String> {
    let der =
        CertificateDer::from_pem_slice(cert_pem.as_bytes()).context("invalid certificate PEM")?;
    Ok(fingerprint_der(&der))
}

fn load(
    cert_pem: &str,
    key_pem: &str,
) -> Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>)> {
    let cert = CertificateDer::from_pem_slice(cert_pem.as_bytes()).context("certificate")?;
    let key = PrivateKeyDer::from_pem_slice(key_pem.as_bytes()).context("private key")?;
    Ok((vec![cert], key))
}

/// TLS server configuration for a destination. A client certificate is
/// requested but optional: recent LocalSend clients present one (mutual TLS),
/// older ones do not. When present, its fingerprint is the sender's identity.
pub fn server_config(cert_pem: &str, key_pem: &str) -> Result<Arc<rustls::ServerConfig>> {
    let (certs, key) = load(cert_pem, key_pem)?;
    let provider = provider();
    let verifier = Arc::new(AnyClientCert {
        algs: provider.signature_verification_algorithms,
    });
    let mut cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_client_cert_verifier(verifier)
        .with_single_cert(certs, key)?;
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(cfg))
}

/// TLS server configuration for the web interface (no client certificate).
pub fn web_server_config(cert_pem: &str, key_pem: &str) -> Result<Arc<rustls::ServerConfig>> {
    let (certs, key) = load(cert_pem, key_pem)?;
    let mut cfg = rustls::ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(certs, key)?;
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(cfg))
}

/// TLS client configuration used to answer discovery (`/register`) with the
/// destination's own certificate as client certificate. Peer certificates are
/// self-signed by design; when the expected fingerprint is known it is pinned.
pub fn client_config(
    cert_pem: &str,
    key_pem: &str,
    pinned: Option<String>,
) -> Result<rustls::ClientConfig> {
    let (certs, key) = load(cert_pem, key_pem)?;
    let provider = provider();
    let verifier = Arc::new(SelfSignedServer {
        algs: provider.signature_verification_algorithms,
        pinned: pinned.map(|p| p.to_uppercase()),
    });
    let mut cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(certs, key)?;
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(cfg)
}

#[derive(Debug)]
struct AnyClientCert {
    algs: WebPkiSupportedAlgorithms,
}

impl ClientCertVerifier for AnyClientCert {
    fn offer_client_auth(&self) -> bool {
        true
    }
    fn client_auth_mandatory(&self) -> bool {
        false
    }
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn verify_client_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        // Self-signed by design. Possession of the private key is proven by the
        // handshake signature below; identity = certificate fingerprint.
        Ok(ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algs)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algs)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

#[derive(Debug)]
struct SelfSignedServer {
    algs: WebPkiSupportedAlgorithms,
    pinned: Option<String>,
}

impl ServerCertVerifier for SelfSignedServer {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if let Some(expected) = &self.pinned
            && &fingerprint_der(end_entity) != expected
        {
            return Err(rustls::Error::General(
                "certificate fingerprint mismatch".into(),
            ));
        }
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algs)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algs)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_roundtrip() {
        let id = generate_identity("LocalSend User").unwrap();
        assert_eq!(id.fingerprint.len(), 64);
        assert!(
            id.fingerprint
                .chars()
                .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
        );
        assert_eq!(fingerprint_from_pem(&id.cert_pem).unwrap(), id.fingerprint);
        server_config(&id.cert_pem, &id.key_pem).unwrap();
        client_config(&id.cert_pem, &id.key_pem, None).unwrap();
        let other = generate_identity("LocalSend User").unwrap();
        assert_ne!(other.fingerprint, id.fingerprint);
    }
}
