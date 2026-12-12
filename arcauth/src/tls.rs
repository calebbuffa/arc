//! Origin-scoped TLS client identities for HTTP transports.

use crate::provider::{self, Error};
use std::sync::Arc;

#[derive(Clone)]
pub struct ClientIdentity {
    inner: Arc<Identity>,
}

struct Identity {
    pem: Vec<u8>,
    origins: Vec<String>,
}

impl ClientIdentity {
    /// The PEM contains the client certificate chain and its private key.
    /// The transport must parse the identity and reject invalid key material.
    pub fn new(pem: Vec<u8>, origins: &[String]) -> Result<Self, Error> {
        if pem.is_empty() {
            return Err(Error::new("client identity must not be empty"));
        }
        let origins = origins
            .iter()
            .map(|origin| provider::configured_origin(origin))
            .collect::<Result<Vec<_>, _>>()?;
        if origins.is_empty() {
            return Err(Error::new(
                "at least one trusted resource origin is required",
            ));
        }
        Ok(Self {
            inner: Arc::new(Identity { pem, origins }),
        })
    }

    /// Secret key material; never log or persist without secure storage.
    pub fn pem(&self) -> &[u8] {
        &self.inner.pem
    }

    pub fn validate_target(&self, url: &str) -> Result<(), Error> {
        if self.inner.origins.contains(&provider::https_origin(url)?) {
            Ok(())
        } else {
            Err(Error::new("resource origin is not trusted"))
        }
    }
}

impl std::fmt::Debug for ClientIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientIdentity")
            .field("pem", &"<redacted>")
            .field("origins", &self.inner.origins)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_enforces_origin_and_redacts_key_material() {
        let identity = ClientIdentity::new(
            b"secret identity".to_vec(),
            &["https://example.test".to_owned()],
        )
        .unwrap();
        assert!(
            identity
                .validate_target("https://EXAMPLE.test:443/path")
                .is_ok()
        );
        assert!(identity.validate_target("https://other.test/path").is_err());
        assert!(
            identity
                .validate_target("http://example.test/path")
                .is_err()
        );
        assert!(!format!("{identity:?}").contains("secret identity"));
    }
}
