//! HTTP Digest authentication scoped to explicitly trusted HTTPS origins.

use crate::{
    BasicCredentials,
    provider::{self, Error},
};
use digest_auth::{AuthContext, HttpMethod, Qop, WwwAuthenticateHeader};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

#[derive(Clone)]
pub struct DigestAuthenticator(Arc<Inner>);

struct Inner {
    credentials: BasicCredentials,
    origins: Vec<String>,
    challenges: Mutex<HashMap<String, WwwAuthenticateHeader>>,
}

/// Finds a Digest challenge in a possibly combined WWW-Authenticate field.
pub fn find_challenge(header: &str) -> Result<Option<&str>, Error> {
    if header.len() > 16384 || header.chars().any(|c| c.is_control()) {
        return Err(Error::new("invalid authentication challenge"));
    }
    let bytes = header.as_bytes();
    let mut boundaries = vec![0];
    let (mut quoted, mut escaped) = (false, false);
    for (index, &byte) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
        } else if quoted && byte == b'\\' {
            escaped = true;
        } else if byte == b'"' {
            quoted = !quoted;
        } else if byte == b',' && !quoted {
            boundaries.push(index + 1);
        }
    }
    if quoted || escaped {
        return Err(Error::new("invalid authentication challenge"));
    }
    let mut start = None;
    for &boundary in &boundaries {
        let part = &header[boundary..];
        let trimmed = part.trim_start();
        let word_end = trimmed
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
            .unwrap_or(trimmed.len());
        let word = &trimmed[..word_end];
        let rest = &trimmed[word_end..];
        let is_scheme =
            !word.is_empty() && rest.starts_with(' ') && !rest.trim_start().starts_with('=');
        if is_scheme {
            if let Some(start) = start {
                return Ok(Some(header[start..boundary - 1].trim()));
            }
            if word.eq_ignore_ascii_case("Digest") {
                start = Some(boundary + part.len() - trimmed.len());
            }
        }
    }
    Ok(start.map(|start| header[start..].trim()))
}

impl DigestAuthenticator {
    pub fn new(credentials: BasicCredentials, origins: &[String]) -> Result<Self, Error> {
        provider::validate_basic(&credentials)?;
        let origins = origins
            .iter()
            .map(|value| provider::configured_origin(value))
            .collect::<Result<Vec<_>, _>>()?;
        if origins.is_empty() {
            return Err(Error::new(
                "at least one trusted resource origin is required",
            ));
        }
        Ok(Self(Arc::new(Inner {
            credentials,
            origins,
            challenges: Mutex::new(HashMap::new()),
        })))
    }

    fn trusted_origin(&self, url: &str) -> Result<String, Error> {
        let origin = provider::https_origin(url)?;
        if self.0.origins.contains(&origin) {
            Ok(origin)
        } else {
            Err(Error::new("resource origin is not trusted"))
        }
    }

    /// Accepts one Digest WWW-Authenticate challenge received from the given resource.
    pub fn challenge(&self, url: &str, header: &str) -> Result<(), Error> {
        let origin = self.trusted_origin(url)?;
        let header = find_challenge(header)?.ok_or_else(|| Error::new("not a Digest challenge"))?;
        let (scheme, parameters) = header
            .split_once(' ')
            .ok_or_else(|| Error::new("invalid Digest challenge"))?;
        if !scheme.eq_ignore_ascii_case("digest") {
            return Err(Error::new("not a Digest challenge"));
        }
        let mut parsed = digest_auth::parse(&format!("Digest {parameters}"))
            .map_err(|_| Error::new("invalid or unsupported Digest challenge"))?;
        if parsed.nonce.is_empty() || parsed.realm.is_empty() {
            return Err(Error::new("invalid Digest challenge"));
        }
        let mut challenges = self.0.challenges.lock().expect("Digest state poisoned");
        if let Some(previous) = challenges.get(&origin)
            && previous.nonce == parsed.nonce
            && previous.realm == parsed.realm
        {
            parsed.nc = previous.nc;
        }
        challenges.insert(origin, parsed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn hash(value: &str) -> String {
        Sha256::digest(value.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn digest_authorization_validates_origin_nonce_and_wire_hash() {
        let auth = DigestAuthenticator::new(
            BasicCredentials::new("user", "password").unwrap(),
            &["https://example.test".into()],
        )
        .unwrap();
        let url = "https://example.test/path?x=1";
        assert!(auth.authorization("GET", url, Some(b"")).unwrap().is_none());
        let challenge = r#"Digest realm="realm", nonce="nonce", algorithm=SHA-256, qop="auth""#;
        assert!(auth.challenge("https://other.test", challenge).is_err());
        auth.challenge(url, challenge).unwrap();
        let first = auth.authorization("GET", url, Some(b"")).unwrap().unwrap();
        let parsed = digest_auth::AuthorizationHeader::parse(&first).unwrap();
        let a1 = hash("user:realm:password");
        let a2 = hash("GET:/path?x=1");
        assert_eq!(
            parsed.response,
            hash(&format!(
                "{a1}:nonce:{:08x}:{}:auth:{a2}",
                parsed.nc,
                parsed.cnonce.as_deref().unwrap()
            ))
        );
        auth.challenge(url, challenge).unwrap();
        let second = auth.authorization("GET", url, Some(b"")).unwrap().unwrap();
        assert_eq!(
            digest_auth::AuthorizationHeader::parse(&second).unwrap().nc,
            parsed.nc + 1
        );
        assert!(
            auth.authorization("GET", "https://other.test", Some(b""))
                .is_err()
        );
        auth.challenge(url, r#"Digest realm="realm", nonce="new", qop="auth-int""#)
            .unwrap();
        assert!(auth.authorization("POST", url, None).is_err());
        assert!(
            auth.authorization("POST", url, Some(b"payload"))
                .unwrap()
                .is_some()
        );
        let combined = r#"Basic realm="other", Digest realm="a,b", nonce="new", qop="auth", Bearer realm="other""#;
        auth.challenge(url, combined).unwrap();
        let header = auth.authorization("GET", url, Some(b"")).unwrap().unwrap();
        assert_eq!(
            digest_auth::AuthorizationHeader::parse(&header)
                .unwrap()
                .realm,
            "a,b"
        );
        assert!(find_challenge(r#"Basic realm="only""#).unwrap().is_none());
        assert!(find_challenge(r#"Digest realm="unclosed"#).is_err());
    }
}

impl DigestAuthenticator {
    /// Returns no header until a challenge has been accepted for this origin.
    /// Pass the exact wire body for auth-int, or None when it is unavailable.
    pub fn authorization(
        &self,
        method: &str,
        url: &str,
        body: Option<&[u8]>,
    ) -> Result<Option<String>, Error> {
        let origin = self.trusted_origin(url)?;
        if method.is_empty() || !method.bytes().all(|c| c.is_ascii_uppercase() || c == b'-') {
            return Err(Error::new("invalid HTTP method"));
        }
        let tail = &url[8..];
        let resource = match tail.find(['/', '?', '#']) {
            Some(index) => &tail[index..],
            None => "",
        };
        let resource = resource.split('#').next().unwrap_or_default();
        let uri = if resource.is_empty() {
            "/".to_owned()
        } else if resource.starts_with('?') {
            format!("/{resource}")
        } else {
            resource.to_owned()
        };
        let mut challenges = self.0.challenges.lock().expect("Digest state poisoned");
        let Some(challenge) = challenges.get_mut(&origin) else {
            return Ok(None);
        };
        if challenge.nc == u32::MAX {
            return Err(Error::new("Digest nonce count exhausted"));
        }
        let mut current = challenge.clone();
        if body.is_none()
            && let Some(qop) = &mut current.qop
        {
            qop.retain(|value| *value != Qop::AUTH_INT);
            if qop.is_empty() {
                return Err(Error::new(
                    "Digest auth-int requires the exact request body",
                ));
            }
        }
        let context = AuthContext::new_with_method(
            self.0.credentials.username(),
            self.0.credentials.password(),
            uri.as_str(),
            body,
            HttpMethod::from(method),
        );
        let result = current
            .respond(&context)
            .map_err(|_| Error::new("cannot produce Digest authorization"))?
            .to_string();
        if result.chars().any(|c| c.is_control()) {
            return Err(Error::new("invalid Digest authorization"));
        }
        challenge.nc = current.nc;
        Ok(Some(result))
    }
}
