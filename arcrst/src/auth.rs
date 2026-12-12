//! ArcGIS REST authentication requests and request authentication.

pub use crate::auth_driver::SharedAuthenticator;
use crate::{ArcGis, Error, HttpBody, HttpRequest, HttpResponse};
pub use arcauth::protocol::{GeneratedToken, OAuthEndpoints, OAuthToken};
pub use arcauth::{PkceChallenge, TokenPlacement};
use std::sync::Arc;
use std::{future::Future, pin::Pin};

pub type AuthenticationFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Authentication, Error>> + Send + 'a>>;
pub trait RequestAuthenticator: Send + Sync {
    fn authenticate(&self) -> AuthenticationFuture<'_>;

    fn authenticate_for<'a>(&'a self, _target_url: &'a str) -> AuthenticationFuture<'a> {
        self.authenticate()
    }

    fn authenticate_request<'a>(&'a self, request: &'a HttpRequest) -> AuthenticationFuture<'a> {
        self.authenticate_for(&request.uri)
    }

    fn observe_response(
        &self,
        _request: &HttpRequest,
        _response: &HttpResponse,
    ) -> Result<(), Error> {
        Ok(())
    }

    /// Invalidates rejected credentials; returns whether a retry may obtain new credentials.
    fn invalidate(&self, _authentication: &Authentication) -> bool {
        false
    }

    fn challenge(
        &self,
        authentication: &Authentication,
        _request: &HttpRequest,
        _response: &HttpResponse,
    ) -> Result<bool, Error> {
        Ok(self.invalidate(authentication))
    }
}

/// Composes request authenticators in order. Later authenticators see the
/// request produced by earlier ones, including token parameters and body fields.
pub struct RequestAuthenticatorChain {
    providers: Vec<Arc<dyn RequestAuthenticator>>,
}

impl RequestAuthenticatorChain {
    pub fn new(providers: Vec<Arc<dyn RequestAuthenticator>>) -> Self {
        Self { providers }
    }
}

impl RequestAuthenticator for RequestAuthenticatorChain {
    fn authenticate(&self) -> AuthenticationFuture<'_> {
        Box::pin(async {
            Err(Error::InvalidRequest(
                "authentication chain requires the HTTP request",
            ))
        })
    }

    fn authenticate_request<'a>(&'a self, request: &'a HttpRequest) -> AuthenticationFuture<'a> {
        Box::pin(async move {
            let mut request = request.clone();
            let mut slots = [false; 4];
            let mut credentials = Vec::with_capacity(self.providers.len());
            for provider in &self.providers {
                let credential = provider.authenticate_request(&request).await?;
                credential.reserve_slots(&mut slots)?;
                request = credential.apply(request);
                credentials.push(credential);
            }
            Ok(Authentication::Chain(credentials))
        })
    }

    fn observe_response(
        &self,
        request: &HttpRequest,
        response: &HttpResponse,
    ) -> Result<(), Error> {
        for provider in &self.providers {
            provider.observe_response(request, response)?;
        }
        Ok(())
    }

    fn challenge(
        &self,
        authentication: &Authentication,
        request: &HttpRequest,
        response: &HttpResponse,
    ) -> Result<bool, Error> {
        let Authentication::Chain(credentials) = authentication else {
            return Err(Error::InvalidRequest("invalid authentication chain state"));
        };
        if credentials.len() != self.providers.len() {
            return Err(Error::InvalidRequest("invalid authentication chain state"));
        }
        let mut request = request.clone();
        let mut retry = false;
        for (provider, credential) in self.providers.iter().zip(credentials) {
            retry |= provider.challenge(credential, &request, response)?;
            request = credential.apply(request);
        }
        Ok(retry)
    }
}

impl RequestAuthenticator for arcauth::provider::Authenticator {
    fn authenticate(&self) -> AuthenticationFuture<'_> {
        Box::pin(async {
            Err(Error::InvalidRequest(
                "arcauth requires the target URL for origin validation",
            ))
        })
    }

    fn authenticate_for<'a>(&'a self, target_url: &'a str) -> AuthenticationFuture<'a> {
        Box::pin(async move {
            let (sender, receiver) = futures_channel::oneshot::channel();
            arcauth::provider::Authenticator::authenticate(
                self,
                target_url,
                Box::new(move |result| {
                    let _ = sender.send(result);
                }),
            );
            match receiver.await {
                Ok(Ok(Some(token))) => Ok(Authentication::Token(Token(token))),
                Ok(Ok(None)) => Ok(Authentication::None),
                Ok(Err(error)) => Err(error.into()),
                Err(_) => Err(Error::Transport(
                    "authentication completion was dropped".into(),
                )),
            }
        })
    }

    fn invalidate(&self, authentication: &Authentication) -> bool {
        if let Authentication::Token(token) = authentication {
            arcauth::provider::Authenticator::invalidate(self, token.value());
            true
        } else {
            false
        }
    }
}

fn authenticate_credentials<'a>(
    provider: &'a dyn arcauth::provider::CredentialProvider,
    target_url: &'a str,
) -> AuthenticationFuture<'a> {
    Box::pin(async move {
        let (sender, receiver) = futures_channel::oneshot::channel();
        provider.authenticate_credentials(
            target_url,
            Box::new(move |result| {
                let _ = sender.send(result);
            }),
        );
        let credentials = receiver
            .await
            .map_err(|_| Error::Transport("authentication completion was dropped".into()))??;
        Ok(Authentication::Chain(
            credentials
                .into_iter()
                .map(|credential| match credential {
                    arcauth::provider::Credential::Token(token) => {
                        Authentication::Token(Token(token))
                    }
                    arcauth::provider::Credential::Basic(basic) => {
                        Authentication::Basic(BasicCredentials(basic))
                    }
                })
                .collect(),
        ))
    })
}

macro_rules! impl_shared_provider {
    ($provider:ty) => {
        impl RequestAuthenticator for $provider {
            fn authenticate(&self) -> AuthenticationFuture<'_> {
                Box::pin(async {
                    Err(Error::InvalidRequest(
                        "arcauth requires the target URL for origin validation",
                    ))
                })
            }

            fn authenticate_for<'a>(&'a self, target_url: &'a str) -> AuthenticationFuture<'a> {
                authenticate_credentials(self, target_url)
            }

            fn invalidate(&self, authentication: &Authentication) -> bool {
                fn invalidate_tokens(
                    provider: &dyn arcauth::provider::CredentialProvider,
                    auth: &Authentication,
                ) -> bool {
                    match auth {
                        Authentication::Token(token) => {
                            provider.invalidate_credential(token.value());
                            true
                        }
                        Authentication::Chain(items) => items.iter().fold(false, |found, item| {
                            invalidate_tokens(provider, item) || found
                        }),
                        _ => false,
                    }
                }
                invalidate_tokens(self, authentication)
            }
        }
    };
}
impl_shared_provider!(arcauth::provider::BasicProvider);
impl_shared_provider!(arcauth::provider::CredentialChain);

impl RequestAuthenticator for arcauth::digest::DigestAuthenticator {
    fn authenticate(&self) -> AuthenticationFuture<'_> {
        Box::pin(async { Err(Error::InvalidRequest("Digest requires the HTTP request")) })
    }

    fn authenticate_request<'a>(&'a self, request: &'a HttpRequest) -> AuthenticationFuture<'a> {
        Box::pin(async move {
            let body = match &request.body {
                HttpBody::Empty => Some(Vec::new()),
                HttpBody::Form(fields) => Some(encode_fields(fields).into_bytes()),
                HttpBody::Bytes { bytes, .. } => Some(bytes.to_vec()),
                HttpBody::Multipart(body) => Some(crate::client::encode_multipart(body)?.0),
            };
            Ok(
                match self.authorization(request.method.as_str(), &request.uri, body.as_deref())? {
                    Some(header) => Authentication::Header(AuthorizationHeader(header)),
                    None => Authentication::None,
                },
            )
        })
    }

    fn challenge(
        &self,
        _authentication: &Authentication,
        request: &HttpRequest,
        response: &HttpResponse,
    ) -> Result<bool, Error> {
        if response.status != 401 {
            return Ok(false);
        }
        for (name, value) in &response.headers {
            if name.eq_ignore_ascii_case("www-authenticate")
                && arcauth::digest::find_challenge(value)?.is_some()
            {
                arcauth::digest::DigestAuthenticator::challenge(self, &request.uri, value)?;
                return Ok(true);
            }
        }
        Ok(false)
    }
}

impl RequestAuthenticator for arcauth::cookies::CookieSession {
    fn authenticate(&self) -> AuthenticationFuture<'_> {
        Box::pin(async {
            Err(Error::InvalidRequest(
                "cookie session requires the HTTP request",
            ))
        })
    }

    fn authenticate_request<'a>(&'a self, request: &'a HttpRequest) -> AuthenticationFuture<'a> {
        Box::pin(async move {
            if request
                .headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("cookie"))
            {
                return Err(Error::InvalidRequest(
                    "cookie session conflicts with Cookie header",
                ));
            }
            Ok(match self.header(&request.uri)? {
                Some(header) => Authentication::Cookie(CookieHeader(header)),
                None => Authentication::None,
            })
        })
    }

    fn observe_response(
        &self,
        request: &HttpRequest,
        response: &HttpResponse,
    ) -> Result<(), Error> {
        for (_, value) in response
            .headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
        {
            self.store(&request.uri, value)?;
        }
        Ok(())
    }

    fn challenge(
        &self,
        authentication: &Authentication,
        request: &HttpRequest,
        response: &HttpResponse,
    ) -> Result<bool, Error> {
        if !response
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
        {
            return Ok(false);
        }
        let previous = match authentication {
            Authentication::None => None,
            Authentication::Cookie(header) => Some(header.0.as_str()),
            _ => return Err(Error::InvalidRequest("invalid cookie authentication state")),
        };
        Ok(self.header(&request.uri)?.as_deref() != previous)
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct AuthorizationHeader(String);

impl std::fmt::Debug for AuthorizationHeader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AuthorizationHeader(<redacted>)")
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct CookieHeader(String);

impl std::fmt::Debug for CookieHeader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CookieHeader(<redacted>)")
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct Token(arcauth::Token);

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}

impl Token {
    pub(crate) fn from_shared(token: arcauth::Token) -> Self {
        Self(token)
    }

    /// Creates a token with the given placement.
    ///
    /// # Errors
    /// Rejects an empty token value.
    pub fn new(value: impl Into<String>, placement: TokenPlacement) -> Result<Self, Error> {
        arcauth::Token::new(value, placement)
            .map(Self)
            .map_err(Error::from)
    }

    pub fn value(&self) -> &str {
        self.0.value()
    }

    pub fn placement(&self) -> TokenPlacement {
        self.0.placement()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct ApiKey(arcauth::ApiKey);

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}

impl ApiKey {
    /// Creates an API key.
    ///
    /// # Errors
    /// Rejects an empty key value.
    pub fn new(value: impl Into<String>) -> Result<Self, Error> {
        arcauth::ApiKey::new(value).map(Self).map_err(Error::from)
    }

    pub fn value(&self) -> &str {
        self.0.value()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct BasicCredentials(arcauth::BasicCredentials);

impl std::fmt::Debug for BasicCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}

impl BasicCredentials {
    /// Creates username/password credentials.
    ///
    /// # Errors
    /// Rejects empty usernames or passwords.
    pub fn new(username: impl Into<String>, password: impl Into<String>) -> Result<Self, Error> {
        arcauth::BasicCredentials::new(username, password)
            .map(Self)
            .map_err(Error::from)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Authentication {
    #[default]
    None,
    Token(Token),
    ApiKey(ApiKey),
    Basic(BasicCredentials),
    Header(AuthorizationHeader),
    Cookie(CookieHeader),
    Chain(Vec<Authentication>),
}
impl Authentication {
    fn reserve_slots(&self, slots: &mut [bool; 4]) -> Result<(), Error> {
        let slot = match self {
            Self::None => return Ok(()),
            Self::Token(token) => match token.placement() {
                TokenPlacement::Bearer => 0,
                TokenPlacement::EsriBearer => 1,
                TokenPlacement::Parameter => 2,
            },
            Self::ApiKey(_) => 1,
            Self::Basic(_) | Self::Header(_) => 0,
            Self::Cookie(_) => 3,
            Self::Chain(credentials) => {
                for credential in credentials {
                    credential.reserve_slots(slots)?;
                }
                return Ok(());
            }
        };
        if std::mem::replace(&mut slots[slot], true) {
            return Err(Error::InvalidRequest("authentication credentials conflict"));
        }
        Ok(())
    }

    pub(crate) fn apply(&self, mut request: HttpRequest) -> HttpRequest {
        match self {
            Self::None => {}
            Self::Token(token) => match token.placement() {
                TokenPlacement::Bearer => request.headers.push((
                    "Authorization".to_owned(),
                    format!("Bearer {}", token.value()),
                )),
                TokenPlacement::EsriBearer => request.headers.push((
                    "X-Esri-Authorization".to_owned(),
                    format!("Bearer {}", token.value()),
                )),
                TokenPlacement::Parameter => match &mut request.body {
                    HttpBody::Form(fields) => {
                        fields.push(("token".to_owned(), token.value().to_owned()))
                    }
                    _ => append_query(&mut request.uri, "token", token.value()),
                },
            },
            Self::ApiKey(key) => request.headers.push((
                "X-Esri-Authorization".to_owned(),
                format!("Bearer {}", key.value()),
            )),
            Self::Basic(c) => request
                .headers
                .push(("Authorization".to_owned(), c.0.authorization_header())),
            Self::Header(header) => {
                request
                    .headers
                    .retain(|(name, _)| !name.eq_ignore_ascii_case("Authorization"));
                request
                    .headers
                    .push(("Authorization".to_owned(), header.0.clone()));
            }
            Self::Cookie(header) => request.headers.push(("Cookie".into(), header.0.clone())),
            Self::Chain(v) => {
                for a in v {
                    request = a.apply(request);
                }
            }
        }
        request
    }
    pub fn chain(authenticators: impl IntoIterator<Item = Authentication>) -> Self {
        Self::Chain(authenticators.into_iter().collect())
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
    fn shared(&self) -> arcauth::protocol::GenerateTokenRequest {
        arcauth::protocol::GenerateTokenRequest {
            username: self.username.clone(),
            password: self.password.clone(),
            referer: self.referer.clone(),
            expiration_minutes: self.expiration_minutes,
            ip: self.ip.clone(),
        }
    }
    pub fn form_fields(&self) -> Vec<(String, String)> {
        self.shared().form_fields()
    }
    pub fn execute(
        &self,
        client: &ArcGis,
        token_endpoint: &str,
    ) -> impl Future<Output = Result<GeneratedToken, Error>> + Send {
        async move {
            let issuer = arcauth::provider::https_origin(token_endpoint)?;
            crate::auth_driver::exchange(
                client.authentication_transport(),
                |transport, complete| {
                    arcauth::provider::generate_token_once(
                        transport,
                        &issuer,
                        token_endpoint,
                        &self.shared(),
                        complete,
                    );
                },
            )
            .await
        }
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
    fn shared(&self) -> arcauth::protocol::FederatedServerTokenRequest {
        arcauth::protocol::FederatedServerTokenRequest {
            portal_token: self.portal_token.clone(),
            server_url: self.server_url.clone(),
            expiration_minutes: self.expiration_minutes,
        }
    }
    pub fn form_fields(&self) -> Vec<(String, String)> {
        self.shared().form_fields()
    }
    pub fn execute(
        &self,
        client: &ArcGis,
        portal_url: &str,
    ) -> impl Future<Output = Result<GeneratedToken, Error>> + Send {
        let endpoint = format!(
            "{}/sharing/rest/generateToken",
            ArcGis::service_url(portal_url)
        );
        async move {
            let issuer = arcauth::provider::https_origin(&endpoint)?;
            crate::auth_driver::exchange(
                client.authentication_transport(),
                |transport, complete| {
                    arcauth::provider::federated_token_once(
                        transport,
                        &issuer,
                        &endpoint,
                        &self.shared(),
                        complete,
                    );
                },
            )
            .await
        }
    }
}
pub struct GenerateTokenProvider {
    inner: crate::auth_driver::SharedAuthenticator,
    token_endpoint: String,
    placement: TokenPlacement,
}
impl std::fmt::Debug for GenerateTokenProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GenerateTokenProvider")
            .field("token_endpoint", &self.token_endpoint)
            .field("placement", &self.placement)
            .finish_non_exhaustive()
    }
}
impl GenerateTokenProvider {
    pub fn new(
        client: ArcGis,
        token_endpoint: impl Into<String>,
        request: GenerateTokenRequest,
        placement: TokenPlacement,
    ) -> Result<Self, Error> {
        let te = token_endpoint.into();
        let inner = client.shared_authenticator(
            arcauth::provider::Kind::GenerateToken(arcauth::protocol::GenerateTokenRequest {
                username: request.username,
                password: request.password,
                referer: request.referer,
                ip: request.ip,
                expiration_minutes: request.expiration_minutes,
            }),
            te.clone(),
            placement,
        )?;
        Ok(Self {
            inner,
            token_endpoint: te,
            placement,
        })
    }
    pub fn for_portal(
        client: ArcGis,
        portal_url: impl AsRef<str>,
        username: impl Into<String>,
        password: impl Into<String>,
    ) -> Result<Self, Error> {
        let p = ArcGis::service_url(portal_url.as_ref());
        Self::new(
            client,
            format!("{p}/sharing/rest/generateToken"),
            GenerateTokenRequest {
                username: username.into(),
                password: password.into(),
                referer: Some(p),
                expiration_minutes: Some(60),
                ip: None,
            },
            TokenPlacement::Parameter,
        )
    }
}
impl RequestAuthenticator for GenerateTokenProvider {
    fn authenticate(&self) -> AuthenticationFuture<'_> {
        self.inner.authenticate_for(&self.token_endpoint)
    }

    fn authenticate_for<'a>(&'a self, target: &'a str) -> AuthenticationFuture<'a> {
        self.inner.authenticate_for(target)
    }

    fn invalidate(&self, auth: &Authentication) -> bool {
        self.inner.invalidate(auth)
    }
}

pub struct PortalTokenProvider {
    inner: Result<crate::auth_driver::SharedAuthenticator, String>,
    token_endpoint: String,
}
impl PortalTokenProvider {
    pub fn new(client: ArcGis, portal_url: impl AsRef<str>) -> Self {
        let p = ArcGis::service_url(portal_url.as_ref());
        let token_endpoint = format!("{p}/sharing/rest/generateToken");
        let inner = client
            .shared_authenticator(
                arcauth::provider::Kind::PortalDiscovery {
                    referer: p,
                    expiration_minutes: Some(120),
                },
                token_endpoint.clone(),
                TokenPlacement::Parameter,
            )
            .map_err(|error| error.to_string());
        Self {
            inner,
            token_endpoint,
        }
    }
}
impl RequestAuthenticator for PortalTokenProvider {
    fn authenticate(&self) -> AuthenticationFuture<'_> {
        self.authenticate_for(&self.token_endpoint)
    }

    fn authenticate_for<'a>(&'a self, target: &'a str) -> AuthenticationFuture<'a> {
        match &self.inner {
            Ok(inner) => inner.authenticate_for(target),
            Err(error) => Box::pin(async move { Err(Error::Transport(error.clone())) }),
        }
    }

    fn invalidate(&self, auth: &Authentication) -> bool {
        self.inner
            .as_ref()
            .is_ok_and(|inner| inner.invalidate(auth))
    }
}
impl std::fmt::Debug for PortalTokenProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PortalTokenProvider")
            .field("token_endpoint", &self.token_endpoint)
            .finish_non_exhaustive()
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
    fn shared(&self) -> arcauth::protocol::OAuthGrant {
        match self {
            Self::ClientCredentials {
                client_id,
                client_secret,
            } => arcauth::protocol::OAuthGrant::ClientCredentials {
                client_id: client_id.clone(),
                client_secret: client_secret.clone(),
            },
            Self::Password {
                client_id,
                client_secret,
                username,
                password,
                scope,
            } => arcauth::protocol::OAuthGrant::Password {
                client_id: client_id.clone(),
                client_secret: client_secret.clone(),
                username: username.clone(),
                password: password.clone(),
                scope: scope.clone(),
            },
            Self::RefreshToken {
                client_id,
                refresh_token,
                client_secret,
            } => arcauth::protocol::OAuthGrant::RefreshToken {
                client_id: client_id.clone(),
                refresh_token: refresh_token.clone(),
                client_secret: client_secret.clone(),
            },
            Self::AuthorizationCode {
                client_id,
                redirect_uri,
                code,
                code_verifier,
                client_secret,
            } => arcauth::protocol::OAuthGrant::AuthorizationCode {
                client_id: client_id.clone(),
                redirect_uri: redirect_uri.clone(),
                code: code.clone(),
                code_verifier: code_verifier.clone(),
                client_secret: client_secret.clone(),
            },
            Self::ExchangeRefreshToken {
                client_id,
                refresh_token,
                redirect_uri,
            } => arcauth::protocol::OAuthGrant::ExchangeRefreshToken {
                client_id: client_id.clone(),
                refresh_token: refresh_token.clone(),
                redirect_uri: redirect_uri.clone(),
            },
        }
    }
    pub fn form_fields(&self) -> Vec<(String, String)> {
        self.shared().form_fields()
    }
    pub async fn execute(
        &self,
        client: &ArcGis,
        endpoints: &OAuthEndpoints,
    ) -> Result<OAuthToken, Error> {
        let endpoint = endpoints.token_url();
        let issuer = arcauth::provider::https_origin(&endpoint)?;
        crate::auth_driver::exchange(client.authentication_transport(), |transport, complete| {
            arcauth::provider::oauth_token_once(
                transport,
                &issuer,
                &endpoint,
                &self.shared(),
                complete,
            );
        })
        .await
    }
}

pub struct OAuthTokenProviderInner {
    endpoints: OAuthEndpoints,
    token_endpoint: String,
    provider: Result<crate::auth_driver::SharedAuthenticator, String>,
}
#[derive(Clone)]
pub struct OAuthTokenProvider(Arc<OAuthTokenProviderInner>);

impl OAuthTokenProvider {
    pub fn new(
        client: ArcGis,
        endpoints: OAuthEndpoints,
        client_id: impl Into<String>,
        client_secret: impl Into<String>,
    ) -> Self {
        Self::from_kind(
            client,
            endpoints,
            arcauth::provider::Kind::ClientCredentials {
                client_id: client_id.into(),
                client_secret: client_secret.into(),
            },
        )
    }
    pub fn refresh_token(
        client: ArcGis,
        endpoints: OAuthEndpoints,
        client_id: impl Into<String>,
        refresh_token: impl Into<String>,
        client_secret: Option<String>,
    ) -> Self {
        Self::from_kind(
            client,
            endpoints,
            arcauth::provider::Kind::RefreshToken {
                client_id: client_id.into(),
                refresh_token: refresh_token.into(),
                client_secret,
            },
        )
    }

    fn from_kind(client: ArcGis, endpoints: OAuthEndpoints, kind: arcauth::provider::Kind) -> Self {
        let token_endpoint = endpoints.token_url();
        let provider = client
            .shared_authenticator(kind, token_endpoint.clone(), TokenPlacement::Bearer)
            .map_err(|error| error.to_string());
        Self(Arc::new(OAuthTokenProviderInner {
            endpoints,
            token_endpoint,
            provider,
        }))
    }
}

impl RequestAuthenticator for OAuthTokenProvider {
    fn authenticate(&self) -> AuthenticationFuture<'_> {
        self.authenticate_for(&self.0.token_endpoint)
    }

    fn authenticate_for<'a>(&'a self, target: &'a str) -> AuthenticationFuture<'a> {
        match &self.0.provider {
            Ok(inner) => inner.authenticate_for(target),
            Err(error) => Box::pin(async move { Err(Error::Transport(error.clone())) }),
        }
    }

    fn invalidate(&self, auth: &Authentication) -> bool {
        self.0
            .provider
            .as_ref()
            .is_ok_and(|inner| inner.invalidate(auth))
    }
}

impl std::fmt::Debug for OAuthTokenProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OAuthTokenProvider")
            .field("endpoints", &self.0.endpoints)
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct AuthorizationCodeRequest {
    pub client_id: String,
    pub redirect_uri: String,
    pub code: String,
    pub code_verifier: String,
    pub client_secret: Option<String>,
}
impl AuthorizationCodeRequest {
    pub fn to_grant(&self) -> OAuthGrant {
        OAuthGrant::AuthorizationCode {
            client_id: self.client_id.clone(),
            redirect_uri: self.redirect_uri.clone(),
            code: self.code.clone(),
            code_verifier: self.code_verifier.clone(),
            client_secret: self.client_secret.clone(),
        }
    }
    pub async fn execute(
        &self,
        client: &ArcGis,
        endpoints: &OAuthEndpoints,
    ) -> Result<OAuthToken, Error> {
        self.to_grant().execute(client, endpoints).await
    }
}

fn append_query(uri: &mut String, name: &str, value: &str) {
    let fragment = uri.find('#').unwrap_or(uri.len());
    let separator = if uri[..fragment].contains('?') {
        '&'
    } else {
        '?'
    };
    uri.insert_str(
        fragment,
        &format!("{separator}{}={}", encode(name), encode(value)),
    );
}
pub(crate) fn encode(value: &str) -> String {
    value
        .bytes()
        .flat_map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                vec![char::from(b)]
            }
            _ => format!("%{b:02X}").chars().collect(),
        })
        .collect()
}
pub(crate) fn encode_fields(fields: &[(String, String)]) -> String {
    fields
        .iter()
        .map(|(n, v)| format!("{}={}", encode(n), encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}
impl RequestAuthenticator for Authentication {
    fn authenticate(&self) -> AuthenticationFuture<'_> {
        let a = self.clone();
        Box::pin(async move { Ok(a) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_credentials_precede_fragments() {
        let mut uri = "https://example.test/path?x=1#fragment".to_owned();
        append_query(&mut uri, "token", "secret");
        assert_eq!(uri, "https://example.test/path?x=1&token=secret#fragment");
    }

    #[test]
    fn shared_oauth_grant_preserves_fields_without_debugging_secrets() {
        let grant = OAuthGrant::ExchangeRefreshToken {
            client_id: "client".into(),
            refresh_token: "sensitive-refresh-token".into(),
            redirect_uri: "app://redirect".into(),
        };
        assert!(
            grant
                .form_fields()
                .contains(&("grant_type".into(), "exchange_refresh_token".into()))
        );
        assert!(!format!("{grant:?}").contains("sensitive-refresh-token"));
        let password = OAuthGrant::Password {
            client_id: "client".into(),
            client_secret: None,
            username: "user".into(),
            password: "sensitive-password".into(),
            scope: Some("scope".into()),
        };
        assert!(
            password
                .form_fields()
                .contains(&("grant_type".into(), "password".into()))
        );
        assert!(!format!("{password:?}").contains("sensitive-password"));
    }
}
