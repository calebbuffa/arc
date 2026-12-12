//! Transport-independent ArcGIS authentication request definitions.

use serde::Deserialize;

#[derive(Clone, Deserialize, Eq, PartialEq)]
pub struct GeneratedToken {
    pub token: String,
    pub expires: Option<u64>,
    pub ssl: Option<bool>,
}

impl std::fmt::Debug for GeneratedToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeneratedToken")
            .field("token", &"<redacted>")
            .field("expires", &self.expires)
            .finish()
    }
}

#[derive(Clone, Deserialize, Eq, PartialEq)]
pub struct OAuthToken {
    pub access_token: String,
    pub token_type: Option<String>,
    pub expires_in: Option<u64>,
    pub refresh_token: Option<String>,
    pub refresh_token_expires_in: Option<u64>,
    pub scope: Option<String>,
}

impl std::fmt::Debug for OAuthToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OAuthToken")
            .field("access_token", &"<redacted>")
            .field("expires_in", &self.expires_in)
            .finish()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OAuthEndpoints {
    base_url: String,
}

impl OAuthEndpoints {
    pub fn portal(portal_url: impl AsRef<str>) -> Self {
        Self {
            base_url: format!(
                "{}/sharing/rest/oauth2",
                portal_url.as_ref().trim_end_matches('/')
            ),
        }
    }

    pub fn new(oauth_url: impl Into<String>) -> Self {
        Self {
            base_url: oauth_url.into().trim_end_matches('/').to_owned(),
        }
    }

    pub fn authorize_url(&self) -> String {
        format!("{}/authorize", self.base_url)
    }

    pub fn token_url(&self) -> String {
        format!("{}/token", self.base_url)
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct GenerateTokenRequest {
    pub username: String,
    pub password: String,
    pub referer: Option<String>,
    pub expiration_minutes: Option<u16>,
    pub ip: Option<String>,
}

impl std::fmt::Debug for GenerateTokenRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GenerateTokenRequest")
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .finish()
    }
}

impl GenerateTokenRequest {
    pub fn form_fields(&self) -> Vec<(String, String)> {
        let client = if self.referer.is_some() {
            "referer"
        } else if self.ip.is_some() {
            "ip"
        } else {
            "requestip"
        };
        let mut fields = vec![
            ("username".into(), self.username.clone()),
            ("password".into(), self.password.clone()),
            ("client".into(), client.into()),
        ];
        if let Some(referer) = &self.referer {
            fields.push(("referer".into(), referer.clone()));
        }
        if let Some(ip) = &self.ip {
            fields.push(("ip".into(), ip.clone()));
        }
        if let Some(expiration) = self.expiration_minutes {
            fields.push(("expiration".into(), expiration.to_string()));
        }
        fields
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct FederatedServerTokenRequest {
    pub portal_token: String,
    pub server_url: String,
    pub expiration_minutes: Option<u16>,
}

impl std::fmt::Debug for FederatedServerTokenRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FederatedServerTokenRequest")
            .field("portal_token", &"<redacted>")
            .field("server_url", &self.server_url)
            .finish()
    }
}

impl FederatedServerTokenRequest {
    pub fn form_fields(&self) -> Vec<(String, String)> {
        let mut fields = vec![
            ("token".into(), self.portal_token.clone()),
            ("serverUrl".into(), self.server_url.clone()),
        ];
        if let Some(expiration) = self.expiration_minutes {
            fields.push(("expiration".into(), expiration.to_string()));
        }
        fields
    }
}

#[derive(Clone, Eq, PartialEq)]
pub enum OAuthGrant {
    ClientCredentials {
        client_id: String,
        client_secret: String,
    },
    Password {
        client_id: String,
        client_secret: Option<String>,
        username: String,
        password: String,
        scope: Option<String>,
    },
    RefreshToken {
        client_id: String,
        refresh_token: String,
        client_secret: Option<String>,
    },
    AuthorizationCode {
        client_id: String,
        redirect_uri: String,
        code: String,
        code_verifier: String,
        client_secret: Option<String>,
    },
    ExchangeRefreshToken {
        client_id: String,
        refresh_token: String,
        redirect_uri: String,
    },
}

impl std::fmt::Debug for OAuthGrant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match self {
            Self::ClientCredentials { .. } => "ClientCredentials",
            Self::Password { .. } => "Password",
            Self::RefreshToken { .. } => "RefreshToken",
            Self::AuthorizationCode { .. } => "AuthorizationCode",
            Self::ExchangeRefreshToken { .. } => "ExchangeRefreshToken",
        };
        f.debug_tuple("OAuthGrant").field(&kind).finish()
    }
}

impl OAuthGrant {
    pub fn form_fields(&self) -> Vec<(String, String)> {
        match self {
            Self::ClientCredentials {
                client_id,
                client_secret,
            } => vec![
                ("client_id".into(), client_id.clone()),
                ("client_secret".into(), client_secret.clone()),
                ("grant_type".into(), "client_credentials".into()),
            ],
            Self::Password {
                client_id,
                client_secret,
                username,
                password,
                scope,
            } => {
                let mut fields = vec![
                    ("client_id".into(), client_id.clone()),
                    ("username".into(), username.clone()),
                    ("password".into(), password.clone()),
                    ("grant_type".into(), "password".into()),
                ];
                if let Some(secret) = client_secret {
                    fields.push(("client_secret".into(), secret.clone()));
                }
                if let Some(scope) = scope {
                    fields.push(("scope".into(), scope.clone()));
                }
                fields
            }
            Self::RefreshToken {
                client_id,
                refresh_token,
                client_secret,
            } => {
                let mut fields = vec![
                    ("client_id".into(), client_id.clone()),
                    ("refresh_token".into(), refresh_token.clone()),
                    ("grant_type".into(), "refresh_token".into()),
                ];
                if let Some(secret) = client_secret {
                    fields.push(("client_secret".into(), secret.clone()));
                }

                fields
            }
            Self::AuthorizationCode {
                client_id,
                redirect_uri,
                code,
                code_verifier,
                client_secret,
            } => {
                let mut fields = vec![
                    ("client_id".into(), client_id.clone()),
                    ("redirect_uri".into(), redirect_uri.clone()),
                    ("code".into(), code.clone()),
                    ("code_verifier".into(), code_verifier.clone()),
                    ("grant_type".into(), "authorization_code".into()),
                ];
                if let Some(secret) = client_secret {
                    fields.push(("client_secret".into(), secret.clone()));
                }
                fields
            }
            Self::ExchangeRefreshToken {
                client_id,
                refresh_token,
                redirect_uri,
            } => vec![
                ("client_id".into(), client_id.clone()),
                ("refresh_token".into(), refresh_token.clone()),
                ("redirect_uri".into(), redirect_uri.clone()),
                ("grant_type".into(), "exchange_refresh_token".into()),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_token_requests_select_binding_without_debugging_passwords() {
        let mut request = GenerateTokenRequest {
            username: "user".into(),
            password: "sensitive-password".into(),
            referer: None,
            expiration_minutes: Some(60),
            ip: None,
        };
        assert!(
            request
                .form_fields()
                .contains(&("client".into(), "requestip".into()))
        );
        request.ip = Some("192.0.2.1".into());
        assert!(
            request
                .form_fields()
                .contains(&("client".into(), "ip".into()))
        );
        request.referer = Some("https://example.test".into());
        assert!(
            request
                .form_fields()
                .contains(&("client".into(), "referer".into()))
        );
        assert!(!format!("{request:?}").contains("sensitive-password"));
    }
}
