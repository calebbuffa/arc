//! Origin-isolated HTTP cookie sessions.

use crate::provider::{self, Error};
use cookie_store::{CookieError, CookieStore, RawCookie};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use url::Url;

#[derive(Clone)]
pub struct CookieSession {
    inner: Arc<Inner>,
}

struct Inner {
    origins: Vec<String>,
    stores: Mutex<HashMap<String, CookieStore>>,
}

impl CookieSession {
    pub fn new(origins: &[String]) -> Result<Self, Error> {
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
            inner: Arc::new(Inner {
                origins,
                stores: Mutex::new(HashMap::new()),
            }),
        })
    }

    fn target(&self, target: &str) -> Result<(String, Url), Error> {
        let origin = provider::https_origin(target)?;
        if !self.inner.origins.contains(&origin) {
            return Err(Error::new("resource origin is not trusted"));
        }
        let url = Url::parse(target).map_err(|_| Error::new("invalid cookie URL"))?;
        Ok((origin, url))
    }

    /// Stores one Set-Cookie field from a response at `target`.
    pub fn store(&self, target: &str, value: &str) -> Result<(), Error> {
        let (origin, url) = self.target(target)?;
        if value.len() > 4096 || value.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
            return Err(Error::new("invalid Set-Cookie header"));
        }
        let cookie =
            RawCookie::parse(value).map_err(|_| Error::new("invalid Set-Cookie header"))?;
        let name_valid = !cookie.name().is_empty()
            && cookie
                .name()
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte));
        let value_valid = cookie.value().bytes().all(|byte| {
            byte == b'!'
                || (b'#'..=b'+').contains(&byte)
                || (b'-'..=b':').contains(&byte)
                || (b'<'..=b'[').contains(&byte)
                || (b']'..=b'~').contains(&byte)
        });
        if !name_valid
            || !value_valid
            || (cookie.name().starts_with("__Secure-") && cookie.secure() != Some(true))
            || (cookie.name().starts_with("__Host-")
                && (cookie.secure() != Some(true)
                    || cookie.path() != Some("/")
                    || cookie.domain().is_some()))
        {
            return Err(Error::new("invalid Set-Cookie header"));
        }
        let mut stores = self.inner.stores.lock().expect("cookie session poisoned");
        match stores.entry(origin).or_default().insert_raw(&cookie, &url) {
            Ok(_) | Err(CookieError::Expired) => Ok(()),
            Err(_) => Err(Error::new("Set-Cookie is not valid for the response URL")),
        }
    }

    /// Returns the Cookie header value for a trusted target, if any cookies match.
    pub fn header(&self, target: &str) -> Result<Option<String>, Error> {
        let (origin, url) = self.target(target)?;
        let stores = self.inner.stores.lock().expect("cookie session poisoned");
        let Some(store) = stores.get(&origin) else {
            return Ok(None);
        };
        let mut cookies = store.matches(&url);
        cookies.sort_by_key(|cookie| std::cmp::Reverse(cookie.path.to_string().len()));
        let value = cookies
            .iter()
            .map(|cookie| format!("{}={}", cookie.name(), cookie.value()))
            .collect::<Vec<_>>()
            .join("; ");
        Ok((!value.is_empty()).then_some(value))
    }

    pub fn clear(&self) {
        self.inner
            .stores
            .lock()
            .expect("cookie session poisoned")
            .clear();
    }
}

impl std::fmt::Debug for CookieSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CookieSession")
            .field("origins", &self.inner.origins)
            .field("cookies", &"<redacted>")
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_remain_origin_and_path_scoped_and_can_be_expired() {
        let jar = CookieSession::new(&[
            "https://example.test".into(),
            "https://sub.example.test".into(),
        ])
        .unwrap();
        jar.store(
            "https://example.test/a/login",
            "sid=secret; Path=/a; Secure; HttpOnly",
        )
        .unwrap();
        jar.store(
            "https://example.test/a/login",
            "root=value; Domain=example.test; Path=/; Secure",
        )
        .unwrap();
        assert_eq!(
            jar.header("https://example.test/a/x").unwrap().unwrap(),
            "sid=secret; root=value"
        );
        assert_eq!(
            jar.header("https://example.test/b").unwrap().unwrap(),
            "root=value"
        );
        assert!(jar.header("https://sub.example.test/a").unwrap().is_none());
        assert!(jar.header("https://other.test/").is_err());
        assert!(
            jar.store("https://example.test/", "sid=bad\r\nInjected: yes")
                .is_err()
        );
        assert!(
            jar.store(
                "https://example.test/",
                "__Host-sid=value; Secure; Domain=example.test; Path=/"
            )
            .is_err()
        );
        jar.store("https://example.test/a", "sid=; Path=/a; Max-Age=0")
            .unwrap();
        assert_eq!(
            jar.header("https://example.test/a").unwrap().unwrap(),
            "root=value"
        );
        assert!(!format!("{jar:?}").contains("secret"));
        jar.clear();
        assert!(jar.header("https://example.test/a").unwrap().is_none());
    }
}
