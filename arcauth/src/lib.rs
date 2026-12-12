//! Shared ArcGIS authentication primitives.

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use rand::{Rng as _, distr::Alphanumeric};
use sha2::{Digest as _, Sha256};

pub mod cookies;
pub mod digest;
mod ffi;
pub mod integrated;
pub mod protocol;
pub mod provider;
pub mod tls;

/// An invalid authentication value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidCredential(pub &'static str);

impl std::fmt::Display for InvalidCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for InvalidCredential {}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TokenPlacement {
    #[default]
    Parameter,
    Bearer,
    EsriBearer,
}

#[derive(Clone, Eq, PartialEq)]
pub struct Token {
    value: String,
    placement: TokenPlacement,
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Token")
            .field("value", &"<redacted>")
            .field("placement", &self.placement)
            .finish()
    }
}

impl Token {
    /// Creates a token with the given placement.
    ///
    /// # Errors
    /// Rejects an empty token value.
    pub fn new(
        value: impl Into<String>,
        placement: TokenPlacement,
    ) -> Result<Self, InvalidCredential> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(InvalidCredential("token value must not be empty"));
        }
        Ok(Self { value, placement })
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn placement(&self) -> TokenPlacement {
        self.placement
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct ApiKey(String);

impl ApiKey {
    /// Creates an API key.
    ///
    /// # Errors
    /// Rejects an empty key value.
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidCredential> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(InvalidCredential("API key must not be empty"));
        }
        Ok(Self(value))
    }

    pub fn value(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("ApiKey").field(&"<redacted>").finish()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct BasicCredentials {
    username: String,
    password: String,
}

impl BasicCredentials {
    /// Creates username/password credentials.
    ///
    /// # Errors
    /// Rejects empty usernames or passwords.
    pub fn new(
        username: impl Into<String>,
        password: impl Into<String>,
    ) -> Result<Self, InvalidCredential> {
        let username = username.into();
        if username.trim().is_empty() {
            return Err(InvalidCredential("username must not be empty"));
        }
        let password = password.into();
        if password.is_empty() {
            return Err(InvalidCredential("password must not be empty"));
        }
        Ok(Self { username, password })
    }

    pub fn username(&self) -> &str {
        &self.username
    }

    pub fn password(&self) -> &str {
        &self.password
    }

    pub fn authorization_header(&self) -> String {
        format!(
            "Basic {}",
            STANDARD.encode(format!("{}:{}", self.username, self.password))
        )
    }
}

impl std::fmt::Debug for BasicCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BasicCredentials")
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .finish()
    }
}

#[derive(Clone)]
pub struct PkceChallenge {
    verifier: String,
    challenge: String,
}

impl std::fmt::Debug for PkceChallenge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PkceChallenge")
            .field("verifier", &"<redacted>")
            .field("challenge", &self.challenge)
            .finish()
    }
}

impl PkceChallenge {
    pub fn generate() -> Self {
        let verifier: String = rand::rng()
            .sample_iter(&Alphanumeric)
            .take(64)
            .map(char::from)
            .collect();
        Self::from_verifier(verifier)
    }

    pub fn from_verifier(verifier: impl Into<String>) -> Self {
        let verifier = verifier.into();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        Self {
            verifier,
            challenge,
        }
    }

    pub fn verifier(&self) -> &str {
        &self.verifier
    }

    pub fn challenge(&self) -> &str {
        &self.challenge
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_pkce_challenges_match_their_verifiers() {
        let pkce = PkceChallenge::generate();
        assert_eq!(pkce.verifier().len(), 64);
        assert!(pkce.verifier().bytes().all(|c| c.is_ascii_alphanumeric()));
        assert_eq!(
            pkce.challenge(),
            PkceChallenge::from_verifier(pkce.verifier()).challenge()
        );
        assert!(!format!("{pkce:?}").contains(pkce.verifier()));
    }

    #[test]
    fn credentials_reject_empty_values_and_redact_secrets() {
        assert!(Token::new(" ", TokenPlacement::Bearer).is_err());
        assert!(ApiKey::new(" ").is_err());
        assert!(BasicCredentials::new("user", "").is_err());

        let secret = "do-not-log-this-secret";
        assert!(
            !format!("{:?}", Token::new(secret, TokenPlacement::Bearer).unwrap()).contains(secret)
        );
        assert!(!format!("{:?}", ApiKey::new(secret).unwrap()).contains(secret));
        assert!(!format!("{:?}", BasicCredentials::new("user", secret).unwrap()).contains(secret));
    }
}
