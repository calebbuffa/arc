//! Configuration for connection-bound HTTP authentication.

use crate::provider::{self, Error};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scheme {
    Ntlm,
    Negotiate,
}

#[derive(Clone)]
pub struct Identity(Arc<Inner>);

struct Inner {
    scheme: Scheme,
    credentials: Option<(String, String)>,
    origins: Vec<String>,
}

impl Identity {
    /// With no credentials, the transport uses the platform's current identity.
    pub fn new(
        scheme: Scheme,
        credentials: Option<(String, String)>,
        origins: &[String],
    ) -> Result<Self, Error> {
        if let Some((username, password)) = &credentials
            && (username.is_empty()
                || username
                    .chars()
                    .chain(password.chars())
                    .any(char::is_control))
        {
            return Err(Error::new("invalid integrated authentication credentials"));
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
        Ok(Self(Arc::new(Inner {
            scheme,
            credentials,
            origins,
        })))
    }

    pub fn scheme(&self) -> Scheme {
        self.0.scheme
    }

    /// Credentials are secret and must not be logged.
    pub fn credentials(&self) -> Option<(&str, &str)> {
        self.0
            .credentials
            .as_ref()
            .map(|(username, password)| (username.as_str(), password.as_str()))
    }

    pub fn validate_target(&self, url: &str) -> Result<(), Error> {
        if self.0.origins.contains(&provider::https_origin(url)?) {
            Ok(())
        } else {
            Err(Error::new("resource origin is not trusted"))
        }
    }
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identity")
            .field("scheme", &self.0.scheme)
            .field("credentials", &"<redacted>")
            .field("origins", &self.0.origins)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_confines_credentials_to_trusted_https_origins() {
        let identity = Identity::new(
            Scheme::Negotiate,
            Some(("domain\\user".into(), "secret".into())),
            &["https://Example.test:443".into()],
        )
        .unwrap();
        assert!(
            identity
                .validate_target("https://example.test/path")
                .is_ok()
        );
        for target in [
            "http://example.test/",
            "https://example.test:444/",
            "https://other.example.test/",
        ] {
            assert!(identity.validate_target(target).is_err());
        }
        let debug = format!("{identity:?}");
        assert!(!debug.contains("secret"));
        assert!(!debug.contains("domain\\user"));
        assert!(Identity::new(Scheme::Ntlm, None, &[]).is_err());
    }
}
