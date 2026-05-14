use std::sync::Arc;

use rcgen::generate_simple_self_signed;
use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use vel_core::{VelError, VelResult};

/// Generate a self-signed TLS config for the server.
/// Returns (ServerConfig, DER-encoded certificate bytes for sharing with clients).
pub fn make_server_tls(hostnames: Vec<String>) -> VelResult<(Arc<ServerConfig>, Vec<u8>)> {
    let cert = generate_simple_self_signed(hostnames)
        .map_err(|e| VelError::Platform(format!("cert generation failed: {e}")))?;

    let cert_der: Vec<u8> = cert.cert.der().to_vec();
    let key_der = cert.signing_key.serialize_der();

    let config = ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| VelError::Platform(format!("TLS protocol error: {e}")))?
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(cert_der.clone())],
            PrivateKeyDer::try_from(key_der)
                .map_err(|e| VelError::Platform(format!("invalid private key: {e}")))?,
        )
        .map_err(|e| VelError::Platform(format!("TLS config error: {e}")))?;

    Ok((Arc::new(config), cert_der))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_server_config() {
        let (config, cert_der) = make_server_tls(vec!["vel.local".into()]).unwrap();
        assert!(!cert_der.is_empty());
        // config is Arc — just check it's usable
        let _ = Arc::clone(&config);
    }

    #[test]
    fn cert_der_is_non_empty() {
        let (_, cert_der) = make_server_tls(vec!["localhost".into()]).unwrap();
        assert!(cert_der.len() > 64, "cert DER should be substantial");
    }
}
