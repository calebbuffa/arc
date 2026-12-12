//! Transport-independent, callback-based ArcGIS token acquisition.

use crate::{Token, TokenPlacement};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug)]
pub struct Error {
    pub message: &'static str,
    pub http_status: u16,
}

impl Error {
    pub fn new(message: &'static str) -> Self {
        Self {
            message,
            http_status: 0,
        }
    }

    pub fn http(message: &'static str, http_status: u16) -> Self {
        Self {
            message,
            http_status,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for Error {}

pub type Completion<T> = Box<dyn FnOnce(Result<T, Error>) + Send + 'static>;

/// Receives the authorization URL and returns the actual redirect URI and parameters.
pub trait InteractiveLogin: Send + Sync {
    fn authorize(
        &self,
        authorize_url: &str,
        redirect_uri: &str,
        completion: Completion<AuthorizationResponse>,
    );
}

pub struct AuthorizationResponse {
    pub redirect_uri: String,
    pub state: String,
    pub code: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Credential {
    Token(Token),
    Basic(crate::BasicCredentials),
}

/// Produces credentials for a particular resource. Implementations must complete exactly once.
pub trait CredentialProvider: Send + Sync {
    fn authenticate_credentials(&self, target: &str, completion: Completion<Vec<Credential>>);
    fn invalidate_credential(&self, _rejected_value: &str) {}
}

#[derive(Clone)]
pub struct BasicProvider {
    credentials: crate::BasicCredentials,
    trusted_origins: Vec<String>,
}

impl BasicProvider {
    pub fn new(credentials: crate::BasicCredentials, origins: &[String]) -> Result<Self, Error> {
        validate_basic(&credentials)?;
        let trusted_origins = origins
            .iter()
            .map(|value| configured_origin(value))
            .collect::<Result<Vec<_>, _>>()?;
        if trusted_origins.is_empty() {
            return Err(Error::new(
                "at least one trusted resource origin is required",
            ));
        }
        Ok(Self {
            credentials,
            trusted_origins,
        })
    }
}

pub(crate) fn validate_basic(credentials: &crate::BasicCredentials) -> Result<(), Error> {
    if credentials.username().contains(':')
        || credentials
            .username()
            .chars()
            .chain(credentials.password().chars())
            .any(char::is_control)
    {
        return Err(Error::new("invalid Basic credentials"));
    }
    Ok(())
}

impl CredentialProvider for BasicProvider {
    fn authenticate_credentials(&self, target: &str, completion: Completion<Vec<Credential>>) {
        let result = origin(target).and_then(|origin| {
            if self.trusted_origins.contains(&origin) {
                Ok(vec![Credential::Basic(self.credentials.clone())])
            } else {
                Err(Error::new("resource origin is not trusted"))
            }
        });
        completion(result);
    }
}

#[derive(Clone)]
pub struct CredentialChain {
    providers: Vec<Arc<dyn CredentialProvider>>,
}

impl CredentialChain {
    pub fn new(providers: Vec<Arc<dyn CredentialProvider>>) -> Self {
        Self { providers }
    }
}

impl CredentialProvider for CredentialChain {
    fn authenticate_credentials(&self, target: &str, completion: Completion<Vec<Credential>>) {
        if self.providers.is_empty() {
            completion(Ok(Vec::new()));
            return;
        }
        struct Pending {
            remaining: usize,
            results: Vec<Option<Result<Vec<Credential>, Error>>>,
            completion: Option<Completion<Vec<Credential>>>,
        }
        let pending = Arc::new(Mutex::new(Pending {
            remaining: self.providers.len(),
            results: vec![None; self.providers.len()],
            completion: Some(completion),
        }));
        for (index, provider) in self.providers.iter().enumerate() {
            let pending = pending.clone();
            provider.authenticate_credentials(
                target,
                Box::new(move |result| {
                    let mut pending = pending.lock().expect("credential chain lock poisoned");
                    pending.results[index] = Some(result);
                    pending.remaining -= 1;
                    if pending.remaining != 0 {
                        return;
                    }
                    let completion = pending.completion.take().expect("completion is present");
                    let mut credentials = Vec::new();
                    let mut slots = [false; 3];
                    let result = pending.results.iter_mut().try_for_each(|result| {
                        for credential in result.take().expect("completed provider")? {
                            let slot = match &credential {
                                Credential::Basic(_) => 0,
                                Credential::Token(token) => match token.placement() {
                                    TokenPlacement::Bearer => 0,
                                    TokenPlacement::EsriBearer => 1,
                                    TokenPlacement::Parameter => 2,
                                },
                            };
                            if std::mem::replace(&mut slots[slot], true) {
                                return Err(Error::new("authentication credentials conflict"));
                            }
                            credentials.push(credential);
                        }
                        Ok(())
                    });
                    drop(pending);
                    completion(result.map(|()| credentials));
                }),
            );
        }
    }

    fn invalidate_credential(&self, rejected_value: &str) {
        for provider in &self.providers {
            provider.invalidate_credential(rejected_value);
        }
    }
}

pub struct HttpRequest {
    pub url: String,
    pub body: String,
    pub headers: Vec<(String, String)>,
}

pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// POSTs without recursive resource authentication, verifies TLS, refuses redirects,
/// and completes exactly once. Explicit transport-level authentication may be used.
/// Implementations and their completions must be thread-safe and must not panic.
pub trait Transport: Send + Sync {
    fn post(&self, request: HttpRequest, completion: Completion<HttpResponse>);
}

/// Thread-safe secure storage for refresh tokens.
pub trait TokenStore: Send + Sync {
    fn load(&self) -> Result<Option<String>, Error>;
    fn save(&self, refresh_token: &str) -> Result<(), Error>;
}

#[derive(Clone)]
pub struct OAuthTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: SystemTime,
}

#[derive(Clone)]
pub struct AuthorizationSession {
    pub authorize_url: String,
    token_url: String,
    client_id: String,
    redirect_uri: String,
    state: String,
    verifier: String,
    used: Arc<AtomicBool>,
}

impl AuthorizationSession {
    pub(crate) fn state(&self) -> &str {
        &self.state
    }

    pub(crate) fn verifier(&self) -> &str {
        &self.verifier
    }

    /// Creates a single-use PKCE session. The caller must validate the redirect URI.
    pub fn new(
        authorize_endpoint: &str,
        token_endpoint: &str,
        client_id: &str,
        redirect_uri: &str,
    ) -> Result<Self, Error> {
        let issuer = origin(authorize_endpoint)?;
        validate_endpoint(authorize_endpoint, &issuer)?;
        validate_endpoint(token_endpoint, &issuer)?;
        if client_id.is_empty() || redirect_uri.is_empty() {
            return Err(Error::new("invalid OAuth authorization configuration"));
        }
        let mut verifier_bytes = [0; 32];
        let mut state_bytes = [0; 32];
        getrandom::fill(&mut verifier_bytes)
            .map_err(|_| Error::new("secure random generation failed"))?;
        getrandom::fill(&mut state_bytes)
            .map_err(|_| Error::new("secure random generation failed"))?;
        let verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);
        let state = URL_SAFE_NO_PAD.encode(state_bytes);
        let challenge = crate::PkceChallenge::from_verifier(&verifier);
        let query = form(&[
            ("client_id", client_id),
            ("response_type", "code"),
            ("redirect_uri", redirect_uri),
            ("state", &state),
            ("code_challenge", challenge.challenge()),
            ("code_challenge_method", "S256"),
        ]);
        Ok(Self {
            authorize_url: format!("{authorize_endpoint}?{query}"),
            token_url: token_endpoint.to_owned(),
            client_id: client_id.to_owned(),
            redirect_uri: redirect_uri.to_owned(),
            state,
            verifier,
            used: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn exchange(
        &self,
        transport: &Arc<dyn Transport>,
        returned_state: &str,
        code: &str,
        completion: Completion<OAuthTokens>,
    ) {
        self.exchange_with_secret(transport, returned_state, code, None, completion);
    }

    fn exchange_with_secret(
        &self,
        transport: &Arc<dyn Transport>,
        returned_state: &str,
        code: &str,
        client_secret: Option<String>,
        completion: Completion<OAuthTokens>,
    ) {
        if self.used.swap(true, Ordering::AcqRel)
            || returned_state.is_empty()
            || returned_state != self.state
            || code.is_empty()
        {
            completion(Err(Error::new(
                "invalid or already used OAuth authorization response",
            )));
            return;
        }
        let grant = crate::protocol::OAuthGrant::AuthorizationCode {
            client_id: self.client_id.clone(),
            redirect_uri: self.redirect_uri.clone(),
            code: code.to_owned(),
            code_verifier: self.verifier.clone(),
            client_secret,
        };
        post_fields(
            transport,
            &self.token_url,
            grant.form_fields(),
            false,
            completion,
        );
    }
}

#[derive(Clone)]
pub enum Kind {
    Anonymous,
    ApiKey(String),
    ClientCredentials {
        client_id: String,
        client_secret: String,
    },
    /// OAuth resource-owner password grant. Deprecated by OAuth security best practices.
    Password {
        client_id: String,
        client_secret: Option<String>,
        username: String,
        password: String,
        scope: Option<String>,
    },
    RefreshToken {
        client_id: String,
        client_secret: Option<String>,
        refresh_token: String,
    },
    /// Begin an authorization-code/PKCE login when no refresh token is available.
    Interactive {
        client_id: String,
        client_secret: Option<String>,
    },
    PortalPassword {
        username: String,
        password: String,
        referer: String,
    },
    /// Attempt portal-issued token discovery without submitting a username or password.
    PortalDiscovery {
        referer: String,
        expiration_minutes: Option<u16>,
    },
    GenerateToken(crate::protocol::GenerateTokenRequest),
    FederatedServer {
        server_url: String,
        portal: Authenticator,
    },
}

pub struct Configuration {
    pub kind: Kind,
    pub trusted_origins: Vec<String>,
    pub placement: TokenPlacement,
    pub issuer_origin: String,
    pub token_endpoint: String,
    pub initial_token: Option<OAuthTokens>,
    pub store: Option<Arc<dyn TokenStore>>,
}

struct State {
    kind: Kind,
    cached: Option<OAuthTokens>,
    refresh_at: SystemTime,
    refresh_dirty: bool,
    pending: bool,
    generation: u64,
    waiters: Vec<Completion<Option<Token>>>,
}

struct Inner {
    trusted_origins: Vec<String>,
    placement: TokenPlacement,
    issuer_origin: String,
    token_endpoint: String,
    store: Option<Arc<dyn TokenStore>>,
    transport: Option<Arc<dyn Transport>>,
    interactive: Mutex<Option<InteractiveConfiguration>>,
    state: Mutex<State>,
}

#[derive(Clone)]
struct InteractiveConfiguration {
    authorize_endpoint: String,
    redirect_uri: String,
    handler: Arc<dyn InteractiveLogin>,
}

#[derive(Clone)]
pub struct Authenticator(Arc<Inner>);

fn valid_secret(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|c| (0x21..0x7f).contains(&c))
}

fn origin(url: &str) -> Result<String, Error> {
    let tail = url
        .strip_prefix("https://")
        .ok_or_else(|| Error::new("URL must use HTTPS"))?;
    if url
        .bytes()
        .any(|c| !(0x21..0x7f).contains(&c) || c == b'\\')
    {
        return Err(Error::new("invalid character in URL"));
    }
    let authority = tail.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains(['@', '%', '[', ']']) {
        return Err(Error::new("invalid HTTPS authority"));
    }
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if host.is_empty()
        || !host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
    {
        return Err(Error::new("invalid HTTPS host"));
    }
    let mut result = format!("https://{}", host.to_ascii_lowercase());
    if let Some(port) = port {
        if port.is_empty() || port.len() > 5 || !port.bytes().all(|c| c.is_ascii_digit()) {
            return Err(Error::new("invalid HTTPS port"));
        }
        let port = port
            .parse::<u16>()
            .map_err(|_| Error::new("invalid HTTPS port"))?;
        if port == 0 {
            return Err(Error::new("invalid HTTPS port"));
        }
        if port != 443 {
            result.push_str(&format!(":{port}"));
        }
    }
    Ok(result)
}

/// Returns the normalized HTTPS origin used for authentication trust checks.
pub fn https_origin(url: &str) -> Result<String, Error> {
    origin(url)
}

pub(crate) fn configured_origin(url: &str) -> Result<String, Error> {
    let result = origin(url)?;
    let tail = &url[8..];
    if let Some(index) = tail.find(['/', '?', '#'])
        && &tail[index..] != "/"
    {
        return Err(Error::new(
            "trusted origins must not contain a path, query, or fragment",
        ));
    }
    Ok(result)
}

/// Validates an HTTPS token endpoint against its explicitly trusted issuer origin.
pub fn validate_endpoint(url: &str, issuer: &str) -> Result<(), Error> {
    if origin(url)? != configured_origin(issuer)? || url.contains(['?', '#']) {
        return Err(Error::new(
            "token endpoint must belong to issuer and have no query or fragment",
        ));
    }
    Ok(())
}

fn encode(value: &str) -> String {
    let mut result = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            result.push(char::from(b));
        } else {
            use std::fmt::Write;
            write!(result, "%{b:02X}").expect("writing to a string cannot fail");
        }
    }
    result
}

fn form(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn parse_token(
    response: HttpResponse,
    legacy: bool,
    started: SystemTime,
) -> Result<OAuthTokens, Error> {
    let status = response.status;
    if !legacy
        && (status == 400 || (200..300).contains(&status))
        && serde_json::from_str::<serde_json::Value>(&response.body)
            .ok()
            .and_then(|json| {
                json.get("error")
                    .and_then(|value| value.as_str())
                    .map(str::to_owned)
            })
            .as_deref()
            == Some("invalid_grant")
    {
        return Err(Error::http("OAuth grant is invalid", status));
    }
    if !(200..300).contains(&status) {
        return Err(Error::http("token endpoint returned an HTTP error", status));
    }
    let json: serde_json::Value = serde_json::from_str(&response.body).map_err(|_| {
        Error::http(
            "token endpoint returned an invalid response or error",
            status,
        )
    })?;
    if !json.is_object() || json.get("error").is_some() {
        return Err(Error::http(
            "token endpoint returned an invalid response or error",
            status,
        ));
    }
    if !legacy
        && let Some(kind) = json.get("token_type")
        && !kind
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("bearer"))
    {
        return Err(Error::http("unsupported OAuth token type", status));
    }
    let value = json
        .get(if legacy { "token" } else { "access_token" })
        .and_then(|v| v.as_str())
        .filter(|s| valid_secret(s))
        .ok_or_else(|| Error::http("token response is missing an access token", status))?;
    let expires = json
        .get(if legacy { "expires" } else { "expires_in" })
        .and_then(|v| v.as_u64())
        .filter(|v| *v > 0)
        .ok_or_else(|| Error::http("token response has invalid or missing expiry", status))?;
    let expires_at = if legacy {
        UNIX_EPOCH.checked_add(Duration::from_millis(expires))
    } else {
        started.checked_add(Duration::from_secs(expires))
    }
    .ok_or_else(|| Error::http("token expiry is out of range", status))?;
    if expires_at <= SystemTime::now() {
        return Err(Error::http("token has already expired", status));
    }
    let refresh_token = match json.get("refresh_token") {
        None | Some(serde_json::Value::Null) => None,
        Some(value) => Some(
            value
                .as_str()
                .filter(|s| valid_secret(s))
                .ok_or_else(|| Error::http("invalid refresh token", status))?
                .to_owned(),
        ),
    };
    Ok(OAuthTokens {
        access_token: value.to_owned(),
        refresh_token,
        expires_at,
    })
}

fn post_fields_raw(
    transport: &Arc<dyn Transport>,
    url: &str,
    mut fields: Vec<(String, String)>,
    completion: Completion<HttpResponse>,
) {
    fields.insert(0, ("f".into(), "json".into()));
    let fields = fields
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect::<Vec<_>>();
    let request = HttpRequest {
        url: url.to_owned(),
        body: form(&fields),
        headers: vec![
            (
                "Content-Type".into(),
                "application/x-www-form-urlencoded".into(),
            ),
            ("Accept".into(), "application/json".into()),
        ],
    };
    let keep_transport_alive = transport.clone();
    transport.post(
        request,
        Box::new(move |response| {
            let _transport = keep_transport_alive;
            completion(response.map_err(|error| {
                Error::http("authentication transport failed", error.http_status)
            }));
        }),
    );
}

fn post_fields(
    transport: &Arc<dyn Transport>,
    url: &str,
    fields: Vec<(String, String)>,
    legacy: bool,
    completion: Completion<OAuthTokens>,
) {
    let started = SystemTime::now();
    post_fields_raw(
        transport,
        url,
        fields,
        Box::new(move |response| {
            completion(response.and_then(|response| parse_token(response, legacy, started)));
        }),
    );
}

fn valid_oauth_grant(grant: &crate::protocol::OAuthGrant) -> bool {
    match grant {
        crate::protocol::OAuthGrant::ClientCredentials {
            client_id,
            client_secret,
        } => !client_id.is_empty() && !client_secret.is_empty(),
        crate::protocol::OAuthGrant::Password {
            client_id,
            username,
            password,
            ..
        } => !client_id.is_empty() && !username.is_empty() && !password.is_empty(),
        crate::protocol::OAuthGrant::RefreshToken {
            client_id,
            refresh_token,
            ..
        } => !client_id.is_empty() && valid_secret(refresh_token),
        crate::protocol::OAuthGrant::AuthorizationCode {
            client_id,
            redirect_uri,
            code,
            code_verifier,
            ..
        } => {
            !client_id.is_empty()
                && !redirect_uri.is_empty()
                && !code.is_empty()
                && !code_verifier.is_empty()
        }
        crate::protocol::OAuthGrant::ExchangeRefreshToken {
            client_id,
            refresh_token,
            redirect_uri,
        } => !client_id.is_empty() && valid_secret(refresh_token) && !redirect_uri.is_empty(),
    }
}

/// Exchanges an OAuth grant without browser or redirect handling.
/// Callers performing authorization-code login must validate the redirect and state themselves.
pub fn exchange_oauth(
    transport: &Arc<dyn Transport>,
    issuer_origin: &str,
    token_endpoint: &str,
    grant: &crate::protocol::OAuthGrant,
    completion: Completion<OAuthTokens>,
) {
    if let Err(error) = validate_endpoint(token_endpoint, issuer_origin) {
        completion(Err(error));
        return;
    }
    if !valid_oauth_grant(grant) {
        completion(Err(Error::new("invalid OAuth grant")));
        return;
    }
    post_fields(
        transport,
        token_endpoint,
        grant.form_fields(),
        false,
        completion,
    );
}

fn exchange_once<T: serde::de::DeserializeOwned + Send + 'static>(
    transport: &Arc<dyn Transport>,
    issuer_origin: &str,
    endpoint: &str,
    fields: Vec<(String, String)>,
    valid_response: fn(&T) -> bool,
    completion: Completion<T>,
) {
    if let Err(error) = validate_endpoint(endpoint, issuer_origin) {
        completion(Err(error));
        return;
    }
    post_fields_raw(
        transport,
        endpoint,
        fields,
        Box::new(move |response| {
            let result = response.and_then(|response| {
                if !(200..300).contains(&response.status) {
                    return Err(Error::http(
                        "token endpoint returned an HTTP error",
                        response.status,
                    ));
                }
                let json: serde_json::Value = serde_json::from_str(&response.body)
                    .map_err(|_| Error::http("invalid token response", response.status))?;
                if !json.is_object() || json.get("error").is_some() {
                    return Err(Error::http(
                        "token endpoint returned an invalid response or error",
                        response.status,
                    ));
                }
                let value = serde_json::from_value(json)
                    .map_err(|_| Error::http("invalid token response", response.status))?;
                if !valid_response(&value) {
                    return Err(Error::http("invalid token response", response.status));
                }
                Ok(value)
            });
            completion(result);
        }),
    );
}

fn valid_generate_token(request: &crate::protocol::GenerateTokenRequest) -> bool {
    !request.username.is_empty()
        && !request.password.is_empty()
        && !request.referer.as_ref().is_some_and(String::is_empty)
        && !request
            .ip
            .as_ref()
            .is_some_and(|value| value.parse::<std::net::IpAddr>().is_err())
        && !(request.referer.is_some() && request.ip.is_some())
        && request.expiration_minutes != Some(0)
}

/// Performs a single legacy ArcGIS generateToken request.
pub fn generate_token_once(
    transport: &Arc<dyn Transport>,
    issuer_origin: &str,
    endpoint: &str,
    request: &crate::protocol::GenerateTokenRequest,
    completion: Completion<crate::protocol::GeneratedToken>,
) {
    if !valid_generate_token(request) {
        completion(Err(Error::new("invalid generateToken configuration")));
        return;
    }
    exchange_once(
        transport,
        issuer_origin,
        endpoint,
        request.form_fields(),
        |token: &crate::protocol::GeneratedToken| valid_secret(&token.token),
        completion,
    );
}

/// Performs a single portal-to-federated-server token exchange.
pub fn federated_token_once(
    transport: &Arc<dyn Transport>,
    issuer_origin: &str,
    endpoint: &str,
    request: &crate::protocol::FederatedServerTokenRequest,
    completion: Completion<crate::protocol::GeneratedToken>,
) {
    if !valid_secret(&request.portal_token)
        || origin(&request.server_url).is_err()
        || request.server_url.contains(['?', '#'])
        || request.expiration_minutes == Some(0)
    {
        completion(Err(Error::new("invalid federated token request")));
        return;
    }
    exchange_once(
        transport,
        issuer_origin,
        endpoint,
        request.form_fields(),
        |token: &crate::protocol::GeneratedToken| valid_secret(&token.token),
        completion,
    );
}

/// Performs a single OAuth exchange and returns the server's response fields.
pub fn oauth_token_once(
    transport: &Arc<dyn Transport>,
    issuer_origin: &str,
    endpoint: &str,
    grant: &crate::protocol::OAuthGrant,
    completion: Completion<crate::protocol::OAuthToken>,
) {
    if !valid_oauth_grant(grant) {
        completion(Err(Error::new("invalid OAuth grant")));
        return;
    }
    exchange_once(
        transport,
        issuer_origin,
        endpoint,
        grant.form_fields(),
        |token: &crate::protocol::OAuthToken| {
            valid_secret(&token.access_token)
                && token
                    .token_type
                    .as_ref()
                    .is_none_or(|kind| kind.eq_ignore_ascii_case("bearer"))
                && token
                    .refresh_token
                    .as_ref()
                    .is_none_or(|token| valid_secret(token))
        },
        completion,
    );
}

impl Authenticator {
    pub fn new(
        mut config: Configuration,
        transport: Option<Arc<dyn Transport>>,
    ) -> Result<Self, Error> {
        let trusted_origins = config
            .trusted_origins
            .iter()
            .map(|value| configured_origin(value))
            .collect::<Result<Vec<_>, _>>()?;
        if !matches!(config.kind, Kind::Anonymous) && trusted_origins.is_empty() {
            return Err(Error::new(
                "at least one trusted resource origin is required",
            ));
        }
        if !matches!(config.kind, Kind::Anonymous | Kind::ApiKey(_)) {
            if transport.is_none() {
                return Err(Error::new("an unauthenticated HTTP transport is required"));
            }
            validate_endpoint(&config.token_endpoint, &config.issuer_origin)?;
        }
        if config.store.is_some()
            && !matches!(
                config.kind,
                Kind::RefreshToken { .. }
                    | Kind::Interactive { .. }
                    | Kind::Password { .. }
                    | Kind::ClientCredentials { .. }
            )
        {
            return Err(Error::new(
                "refresh token storage requires renewable OAuth authentication",
            ));
        }
        if config.initial_token.is_some() && !matches!(config.kind, Kind::RefreshToken { .. }) {
            return Err(Error::new(
                "initial token is supported only with refresh-token authentication",
            ));
        }
        if let Some(initial) = &config.initial_token {
            if !valid_secret(&initial.access_token) || initial.expires_at <= SystemTime::now() {
                return Err(Error::new(
                    "initial OAuth access token is invalid or expired",
                ));
            }
            if let Some(refresh) = &initial.refresh_token {
                if !valid_secret(refresh) {
                    return Err(Error::new("initial OAuth refresh token is invalid"));
                }
                if let Kind::RefreshToken { refresh_token, .. } = &mut config.kind {
                    *refresh_token = refresh.clone();
                }
            }
        }
        if let Kind::RefreshToken { refresh_token, .. } = &mut config.kind
            && refresh_token.is_empty()
            && let Some(store) = &config.store
        {
            *refresh_token = store
                .load()
                .map_err(|e| Error::http("refresh token storage failed", e.http_status))?
                .unwrap_or_default();
        }
        if let Some(store) = &config.store {
            let client = match &config.kind {
                Kind::Password {
                    client_id,
                    client_secret,
                    ..
                }
                | Kind::Interactive {
                    client_id,
                    client_secret,
                } => Some((client_id.clone(), client_secret.clone())),
                Kind::ClientCredentials {
                    client_id,
                    client_secret,
                } => Some((client_id.clone(), Some(client_secret.clone()))),
                _ => None,
            };
            if let Some((client_id, client_secret)) = client
                && let Some(refresh_token) = store
                    .load()
                    .map_err(|e| Error::http("refresh token storage failed", e.http_status))?
            {
                if !valid_secret(&refresh_token) {
                    return Err(Error::new("stored refresh token is invalid"));
                }
                config.kind = Kind::RefreshToken {
                    client_id,
                    client_secret,
                    refresh_token,
                };
            }
        }
        match &config.kind {
            Kind::Anonymous => {}
            Kind::ApiKey(key) if !valid_secret(key) => {
                return Err(Error::new("API key is invalid"));
            }
            Kind::ApiKey(_) => {}
            Kind::ClientCredentials {
                client_id,
                client_secret,
            } if client_id.is_empty() || client_secret.is_empty() => {
                return Err(Error::new("client credentials are required"));
            }
            Kind::Password {
                client_id,
                username,
                password,
                ..
            } if client_id.is_empty() || username.is_empty() || password.is_empty() => {
                return Err(Error::new("client ID, username and password are required"));
            }
            Kind::RefreshToken {
                client_id,
                refresh_token,
                ..
            } if client_id.is_empty() || !valid_secret(refresh_token) => {
                return Err(Error::new("client ID and refresh token are required"));
            }
            Kind::Interactive { client_id, .. } if client_id.is_empty() => {
                return Err(Error::new("client ID is required"));
            }
            Kind::PortalPassword {
                username,
                password,
                referer,
            } if username.is_empty() || password.is_empty() || referer.is_empty() => {
                return Err(Error::new(
                    "portal username, password and referer are required",
                ));
            }
            Kind::PortalDiscovery {
                referer,
                expiration_minutes,
            } if referer.is_empty() || *expiration_minutes == Some(0) => {
                return Err(Error::new(
                    "portal discovery requires a referer and valid expiration",
                ));
            }
            Kind::GenerateToken(request) => {
                if !valid_generate_token(request) {
                    return Err(Error::new("invalid generateToken configuration"));
                }
            }
            Kind::FederatedServer { server_url, .. }
                if (!trusted_origins.contains(&origin(server_url)?)
                    || server_url.contains(['?', '#'])) =>
            {
                return Err(Error::new(
                    "federated server must have a trusted HTTPS origin",
                ));
            }
            _ => {}
        }
        if let (Some(store), Some(initial)) = (&config.store, &config.initial_token)
            && let Some(refresh) = &initial.refresh_token
        {
            store
                .save(refresh)
                .map_err(|e| Error::http("refresh token storage failed", e.http_status))?;
        }
        let refresh_at = config
            .initial_token
            .as_ref()
            .map(refresh_time)
            .unwrap_or(UNIX_EPOCH);
        Ok(Self(Arc::new(Inner {
            trusted_origins,
            placement: config.placement,
            issuer_origin: config.issuer_origin,
            token_endpoint: config.token_endpoint,
            store: config.store,
            transport,
            interactive: Mutex::new(None),
            state: Mutex::new(State {
                kind: config.kind,
                cached: config.initial_token,
                refresh_at,
                refresh_dirty: false,
                pending: false,
                generation: 0,
                waiters: Vec::new(),
            }),
        })))
    }

    /// Enables interactive PKCE recovery when the OAuth server rejects a refresh token.
    /// The handler returns the received redirect URI without the OAuth response parameters.
    pub fn set_interactive_login(
        &self,
        authorize_endpoint: &str,
        redirect_uri: &str,
        handler: Arc<dyn InteractiveLogin>,
    ) -> Result<(), Error> {
        validate_endpoint(authorize_endpoint, &self.0.issuer_origin)?;
        if redirect_uri.is_empty() || redirect_uri.chars().any(char::is_control) {
            return Err(Error::new("invalid OAuth redirect URI"));
        }
        if !matches!(
            self.0
                .state
                .lock()
                .expect("authentication state poisoned")
                .kind,
            Kind::RefreshToken { .. }
                | Kind::Interactive { .. }
                | Kind::Password { .. }
                | Kind::ClientCredentials { .. }
        ) {
            return Err(Error::new(
                "interactive login requires renewable OAuth authentication",
            ));
        }
        *self
            .0
            .interactive
            .lock()
            .expect("interactive login state poisoned") = Some(InteractiveConfiguration {
            authorize_endpoint: authorize_endpoint.to_owned(),
            redirect_uri: redirect_uri.to_owned(),
            handler,
        });
        Ok(())
    }

    pub fn authenticate(&self, target_url: &str, completion: Completion<Option<Token>>) {
        let kind = self
            .0
            .state
            .lock()
            .expect("authentication state poisoned")
            .kind
            .clone();
        if matches!(kind, Kind::Anonymous) {
            completion(Ok(None));
            return;
        }
        let target = match origin(target_url) {
            Ok(value) if self.0.trusted_origins.contains(&value) => value,
            _ => {
                completion(Err(Error::new("resource origin is not trusted")));
                return;
            }
        };
        if let Kind::FederatedServer { server_url, .. } = &kind
            && !origin(server_url).is_ok_and(|value| value == target)
        {
            completion(Err(Error::new(
                "resource origin does not match the federated server",
            )));
            return;
        }
        if let Kind::ApiKey(key) = &kind {
            completion(Ok(Some(
                Token::new(key, self.0.placement).expect("validated API key"),
            )));
            return;
        }
        let mut state = self.0.state.lock().expect("authentication state poisoned");
        if let Some(cached) = &state.cached
            && state.refresh_at > SystemTime::now()
        {
            let credential = Token::new(&cached.access_token, self.0.placement)
                .expect("validated cached access token");
            drop(state);
            completion(Ok(Some(credential)));
            return;
        }
        state.waiters.push(completion);
        if state.pending {
            return;
        }
        state.pending = true;
        state.generation = state.generation.wrapping_add(1);
        let generation = state.generation;
        let kind = state.kind.clone();
        drop(state);
        self.request_token(kind, generation);
    }

    pub fn invalidate(&self, rejected: &str) {
        let mut state = self.0.state.lock().expect("authentication state poisoned");
        if state
            .cached
            .as_ref()
            .is_some_and(|token| token.access_token == rejected)
        {
            state.cached = None;
        }
    }

    fn request_token(&self, kind: Kind, generation: u64) {
        let this = self.clone();
        let done: Completion<OAuthTokens> = Box::new(move |token| this.finish(generation, token));
        let transport = self.0.transport.as_ref().expect("validated transport");
        match kind {
            Kind::Interactive {
                client_id,
                client_secret,
            } => {
                let interactive = self
                    .0
                    .interactive
                    .lock()
                    .expect("interactive login state poisoned")
                    .clone();
                if let Some(interactive) = interactive {
                    self.reauthenticate(generation, client_id, client_secret, interactive);
                } else {
                    done(Err(Error::new("interactive login handler is required")));
                }
            }
            Kind::ClientCredentials {
                client_id,
                client_secret,
            } => {
                let grant = crate::protocol::OAuthGrant::ClientCredentials {
                    client_id,
                    client_secret,
                };
                post_fields(
                    transport,
                    &self.0.token_endpoint,
                    grant.form_fields(),
                    false,
                    done,
                );
            }
            Kind::Password {
                client_id,
                client_secret,
                username,
                password,
                scope,
            } => {
                let grant = crate::protocol::OAuthGrant::Password {
                    client_id,
                    client_secret: client_secret.filter(|value| !value.is_empty()),
                    username,
                    password,
                    scope: scope.filter(|value| !value.is_empty()),
                };
                post_fields(
                    transport,
                    &self.0.token_endpoint,
                    grant.form_fields(),
                    false,
                    done,
                );
            }
            Kind::RefreshToken {
                client_id,
                client_secret,
                refresh_token,
            } => {
                let grant = crate::protocol::OAuthGrant::RefreshToken {
                    client_id: client_id.clone(),
                    refresh_token,
                    client_secret: client_secret.clone().filter(|value| !value.is_empty()),
                };
                let this = self.clone();
                post_fields(
                    transport,
                    &self.0.token_endpoint,
                    grant.form_fields(),
                    false,
                    Box::new(move |result| {
                        let interactive = if result
                            .as_ref()
                            .is_err_and(|error| error.message == "OAuth grant is invalid")
                        {
                            this.0
                                .interactive
                                .lock()
                                .expect("interactive login state poisoned")
                                .clone()
                        } else {
                            None
                        };
                        if let Some(interactive) = interactive {
                            this.reauthenticate(generation, client_id, client_secret, interactive);
                        } else {
                            done(result);
                        }
                    }),
                );
            }
            Kind::PortalPassword {
                username,
                password,
                referer,
            } => {
                let request = crate::protocol::GenerateTokenRequest {
                    username,
                    password,
                    referer: Some(referer),
                    expiration_minutes: None,
                    ip: None,
                };
                post_fields(
                    transport,
                    &self.0.token_endpoint,
                    request.form_fields(),
                    true,
                    done,
                );
            }
            Kind::PortalDiscovery {
                referer,
                expiration_minutes,
            } => {
                let mut fields = vec![
                    ("client".into(), "referer".into()),
                    ("referer".into(), referer),
                ];
                if let Some(minutes) = expiration_minutes {
                    fields.push(("expiration".into(), minutes.to_string()));
                }
                post_fields(transport, &self.0.token_endpoint, fields, true, done);
            }
            Kind::GenerateToken(request) => {
                post_fields(
                    transport,
                    &self.0.token_endpoint,
                    request.form_fields(),
                    true,
                    done,
                );
            }
            Kind::FederatedServer { server_url, portal } => {
                let this = self.clone();
                portal.authenticate(
                    &self.0.issuer_origin,
                    Box::new(move |result| match result {
                        Err(error) => done(Err(error)),
                        Ok(None) => done(Err(Error::new(
                            "federated exchange requires a portal token",
                        ))),
                        Ok(Some(token)) => {
                            let request = crate::protocol::FederatedServerTokenRequest {
                                portal_token: token.value().to_owned(),
                                server_url,
                                expiration_minutes: None,
                            };
                            post_fields(
                                this.0.transport.as_ref().expect("validated transport"),
                                &this.0.token_endpoint,
                                request.form_fields(),
                                true,
                                done,
                            );
                        }
                    }),
                );
            }
            _ => done(Err(Error::new("unsupported token request"))),
        }
    }

    fn reauthenticate(
        &self,
        generation: u64,
        client_id: String,
        client_secret: Option<String>,
        interactive: InteractiveConfiguration,
    ) {
        let session = match AuthorizationSession::new(
            &interactive.authorize_endpoint,
            &self.0.token_endpoint,
            &client_id,
            &interactive.redirect_uri,
        ) {
            Ok(session) => session,
            Err(error) => {
                self.finish(generation, Err(error));
                return;
            }
        };
        let url = session.authorize_url.clone();
        let expected_redirect = interactive.redirect_uri.clone();
        let this = self.clone();
        let handler = interactive.handler.clone();
        interactive.handler.authorize(
            &url,
            &interactive.redirect_uri,
            Box::new(move |response| {
                let _handler = handler;
                let response = match response {
                    Ok(response) if response.redirect_uri == expected_redirect => response,
                    Ok(_) => {
                        this.finish(
                            generation,
                            Err(Error::new("OAuth redirect URI does not match")),
                        );
                        return;
                    }
                    Err(error) => {
                        this.finish(generation, Err(error));
                        return;
                    }
                };
                let transport = this
                    .0
                    .transport
                    .as_ref()
                    .expect("validated transport")
                    .clone();
                let done = this.clone();
                let retry_secret = client_secret.clone();
                session.exchange_with_secret(
                    &transport,
                    &response.state,
                    &response.code,
                    client_secret.filter(|value| !value.is_empty()),
                    Box::new(move |result| {
                        let result = result.and_then(|tokens| {
                            if tokens.refresh_token.is_none() {
                                if done.0.store.is_some() {
                                    return Err(Error::new(
                                        "interactive login did not issue a refresh token for storage",
                                    ));
                                }
                                let mut state = done.0.state.lock().expect("authentication state poisoned");
                                if state.pending && state.generation == generation {
                                    state.kind = Kind::Interactive {
                                        client_id,
                                        client_secret: retry_secret,
                                    };
                                }
                            }
                            Ok(tokens)
                        });
                        done.finish(generation, result);
                    }),
                );
            }),
        );
    }

    fn finish(&self, generation: u64, mut token: Result<OAuthTokens, Error>) {
        {
            let mut state = self.0.state.lock().expect("authentication state poisoned");
            if !state.pending || state.generation != generation {
                return;
            }
            if token
                .as_ref()
                .is_ok_and(|t| t.expires_at <= SystemTime::now())
            {
                token = Err(Error::new("token expired before it could be used"));
            }
            if let Ok(issued) = &token
                && let Some(rotated) = &issued.refresh_token
            {
                match &mut state.kind {
                    Kind::RefreshToken { refresh_token, .. } => {
                        *refresh_token = rotated.clone();
                        state.refresh_dirty = true;
                    }
                    Kind::ClientCredentials {
                        client_id,
                        client_secret,
                    } => {
                        state.kind = Kind::RefreshToken {
                            client_id: client_id.clone(),
                            client_secret: Some(client_secret.clone()),
                            refresh_token: rotated.clone(),
                        };
                        state.refresh_dirty = true;
                    }
                    Kind::Password {
                        client_id,
                        client_secret,
                        ..
                    }
                    | Kind::Interactive {
                        client_id,
                        client_secret,
                    } => {
                        state.kind = Kind::RefreshToken {
                            client_id: client_id.clone(),
                            client_secret: client_secret.clone(),
                            refresh_token: rotated.clone(),
                        };
                        state.refresh_dirty = true;
                    }
                    _ => {}
                }
            }
        }
        let refresh_to_save = {
            let state = self.0.state.lock().expect("authentication state poisoned");
            if token.is_ok() && state.refresh_dirty {
                match &state.kind {
                    Kind::RefreshToken { refresh_token, .. } => Some(refresh_token.clone()),
                    _ => None,
                }
            } else {
                None
            }
        };
        if let (Some(store), Some(refresh)) = (&self.0.store, refresh_to_save) {
            if let Err(error) = store.save(&refresh) {
                token = Err(Error::http(
                    "refresh token storage failed",
                    error.http_status,
                ));
            } else {
                self.0
                    .state
                    .lock()
                    .expect("authentication state poisoned")
                    .refresh_dirty = false;
            }
        }
        let mut state = self.0.state.lock().expect("authentication state poisoned");
        if !state.pending || state.generation != generation {
            return;
        }
        if token
            .as_ref()
            .is_ok_and(|t| t.expires_at <= SystemTime::now())
        {
            token = Err(Error::new("token expired before it could be used"));
        }
        if let Ok(issued) = &token {
            state.refresh_at = refresh_time(issued);
            state.cached = Some(issued.clone());
        }
        state.pending = false;
        let waiters = std::mem::take(&mut state.waiters);
        drop(state);
        for waiter in waiters {
            let result = match &token {
                Ok(issued) if issued.expires_at > SystemTime::now() => Ok(Some(
                    Token::new(&issued.access_token, self.0.placement)
                        .expect("validated access token"),
                )),
                Ok(_) => Err(Error::new("token expired before it could be used")),
                Err(error) => Err(error.clone()),
            };
            waiter(result);
        }
    }
}

fn refresh_time(token: &OAuthTokens) -> SystemTime {
    let remaining = token
        .expires_at
        .duration_since(SystemTime::now())
        .unwrap_or_default();
    token.expires_at - Duration::from_secs(30).min(remaining / 10)
}

impl CredentialProvider for Authenticator {
    fn authenticate_credentials(&self, target: &str, completion: Completion<Vec<Credential>>) {
        self.authenticate(
            target,
            Box::new(move |result| {
                completion(result.map(|token| token.into_iter().map(Credential::Token).collect()));
            }),
        );
    }

    fn invalidate_credential(&self, rejected_value: &str) {
        self.invalidate(rejected_value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::atomic::AtomicUsize;

    #[derive(Default)]
    struct ManualTransport {
        requests: Mutex<VecDeque<(HttpRequest, Completion<HttpResponse>)>>,
    }

    impl Transport for ManualTransport {
        fn post(&self, request: HttpRequest, completion: Completion<HttpResponse>) {
            self.requests
                .lock()
                .unwrap()
                .push_back((request, completion));
        }
    }

    #[derive(Default)]
    struct ManualLogin {
        requests: Mutex<VecDeque<(String, String, Completion<AuthorizationResponse>)>>,
    }

    impl InteractiveLogin for ManualLogin {
        fn authorize(
            &self,
            authorize_url: &str,
            redirect_uri: &str,
            completion: Completion<AuthorizationResponse>,
        ) {
            self.requests.lock().unwrap().push_back((
                authorize_url.to_owned(),
                redirect_uri.to_owned(),
                completion,
            ));
        }
    }

    fn config(kind: Kind) -> Configuration {
        Configuration {
            kind,
            trusted_origins: vec!["https://example.test".into()],
            placement: TokenPlacement::Bearer,
            issuer_origin: "https://issuer.test".into(),
            token_endpoint: "https://issuer.test/token".into(),
            initial_token: None,
            store: None,
        }
    }

    #[test]
    fn origin_validation_prevents_credentials_leaving_trusted_origins() {
        let auth = Authenticator::new(config(Kind::ApiKey("secret".into())), None).unwrap();
        let result = Arc::new(Mutex::new(Vec::new()));
        for url in [
            "https://EXAMPLE.test:443/path",
            "https://example.test.attacker.test/path",
            "https://example.test@attacker.test/path",
            "http://example.test/path",
        ] {
            let result = result.clone();
            auth.authenticate(
                url,
                Box::new(move |v| result.lock().unwrap().push(v.is_ok())),
            );
        }
        assert_eq!(*result.lock().unwrap(), [true, false, false, false]);
    }

    #[test]
    fn credential_chains_preserve_order_and_fail_closed_for_untrusted_or_conflicting_members() {
        let basic = Arc::new(
            BasicProvider::new(
                crate::BasicCredentials::new("user", "password").unwrap(),
                &["https://example.test".into()],
            )
            .unwrap(),
        );
        let mut token_config = config(Kind::ApiKey("token".into()));
        token_config.placement = TokenPlacement::EsriBearer;
        let token = Arc::new(Authenticator::new(token_config, None).unwrap());
        let chain = CredentialChain::new(vec![basic.clone(), token.clone()]);
        chain.authenticate_credentials(
            "https://example.test/path",
            Box::new(|result| {
                let result = result.unwrap();
                assert!(matches!(
                    result.as_slice(),
                    [Credential::Basic(_), Credential::Token(_)]
                ));
            }),
        );
        chain.authenticate_credentials(
            "https://example.test.attacker.test",
            Box::new(|result| assert!(result.is_err())),
        );
        let conflict = CredentialChain::new(vec![basic.clone(), basic]);
        conflict.authenticate_credentials(
            "https://example.test",
            Box::new(|result| assert!(result.is_err())),
        );
        assert!(
            BasicProvider::new(
                crate::BasicCredentials::new("user:name", "password").unwrap(),
                &["https://example.test".into()]
            )
            .is_err()
        );
    }

    #[test]
    fn credential_chain_waits_for_async_members_and_preserves_provider_order() {
        let transport = Arc::new(ManualTransport::default());
        let make_provider = |placement| {
            let mut config = config(Kind::ClientCredentials {
                client_id: "id".into(),
                client_secret: "secret".into(),
            });
            config.placement = placement;
            Arc::new(Authenticator::new(config, Some(transport.clone())).unwrap())
                as Arc<dyn CredentialProvider>
        };
        let chain = CredentialChain::new(vec![
            make_provider(TokenPlacement::Bearer),
            make_provider(TokenPlacement::EsriBearer),
        ]);
        let completed = Arc::new(AtomicUsize::new(0));
        let output = completed.clone();
        chain.authenticate_credentials(
            "https://example.test",
            Box::new(move |result| {
                let credentials = result.unwrap();
                assert!(
                    matches!(credentials.as_slice(), [Credential::Token(a), Credential::Token(b)]
                if a.value() == "first" && b.value() == "second")
                );
                output.fetch_add(1, Ordering::SeqCst);
            }),
        );
        let mut requests = transport.requests.lock().unwrap();
        let (_, first) = requests.pop_front().unwrap();
        let (_, second) = requests.pop_front().unwrap();
        drop(requests);
        second(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"second","expires_in":120}"#.into(),
        }));
        assert_eq!(completed.load(Ordering::SeqCst), 0);
        first(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"first","expires_in":120}"#.into(),
        }));
        assert_eq!(completed.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn concurrent_requests_share_refresh_and_invalidation_only_evicts_matching_token() {
        let transport = Arc::new(ManualTransport::default());
        let auth = Authenticator::new(
            config(Kind::ClientCredentials {
                client_id: "id".into(),
                client_secret: "secret".into(),
            }),
            Some(transport.clone()),
        )
        .unwrap();
        let results = Arc::new(Mutex::new(Vec::new()));
        for _ in 0..2 {
            let results = results.clone();
            auth.authenticate(
                "https://example.test/resource",
                Box::new(move |value| {
                    results
                        .lock()
                        .unwrap()
                        .push(value.unwrap().unwrap().value().to_owned());
                }),
            );
        }
        assert_eq!(transport.requests.lock().unwrap().len(), 1);
        let (_, completion) = transport.requests.lock().unwrap().pop_front().unwrap();
        completion(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"issued","expires_in":120}"#.into(),
        }));
        assert_eq!(*results.lock().unwrap(), ["issued", "issued"]);
        auth.invalidate("different");
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_ok())),
        );
        assert!(transport.requests.lock().unwrap().is_empty());
        auth.invalidate("issued");
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_err())),
        );
        let (_, completion) = transport.requests.lock().unwrap().pop_front().unwrap();
        completion(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"expired"}"#.into(),
        }));
    }

    #[test]
    fn rejected_refresh_coalesces_interactive_recovery_and_rotates_credentials() {
        let transport = Arc::new(ManualTransport::default());
        let login = Arc::new(ManualLogin::default());
        let auth = Authenticator::new(
            config(Kind::RefreshToken {
                client_id: "id".into(),
                client_secret: Some("secret".into()),
                refresh_token: "old".into(),
            }),
            Some(transport.clone()),
        )
        .unwrap();
        auth.set_interactive_login(
            "https://issuer.test/authorize",
            "app://callback",
            login.clone(),
        )
        .unwrap();
        let results = Arc::new(Mutex::new(Vec::new()));
        for _ in 0..2 {
            let results = results.clone();
            auth.authenticate(
                "https://example.test",
                Box::new(move |result| {
                    results
                        .lock()
                        .unwrap()
                        .push(result.unwrap().unwrap().value().to_owned());
                }),
            );
        }
        let (_, refresh) = transport.requests.lock().unwrap().pop_front().unwrap();
        refresh(Ok(HttpResponse {
            status: 400,
            body: r#"{"error":"invalid_grant"}"#.into(),
        }));
        let (url, redirect, respond) = login.requests.lock().unwrap().pop_front().unwrap();
        assert_eq!(redirect, "app://callback");
        let state = url
            .split('&')
            .find_map(|part| part.strip_prefix("state="))
            .unwrap();
        respond(Ok(AuthorizationResponse {
            redirect_uri: redirect,
            state: state.into(),
            code: "code".into(),
        }));
        let (exchange, complete) = transport.requests.lock().unwrap().pop_front().unwrap();
        assert!(exchange.body.contains("grant_type=authorization_code"));
        assert!(exchange.body.contains("code_verifier="));
        assert!(exchange.body.contains("client_secret=secret"));
        complete(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"new","expires_in":120,"refresh_token":"rotated"}"#.into(),
        }));
        assert_eq!(*results.lock().unwrap(), ["new", "new"]);
        auth.invalidate("new");
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_err())),
        );
        let (refresh, complete) = transport.requests.lock().unwrap().pop_front().unwrap();
        assert!(refresh.body.contains("refresh_token=rotated"));
        complete(Ok(HttpResponse {
            status: 503,
            body: String::new(),
        }));
        assert!(login.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn interactive_authentication_starts_without_a_refresh_token_and_then_renews() {
        let transport = Arc::new(ManualTransport::default());
        let login = Arc::new(ManualLogin::default());
        let auth = Authenticator::new(
            config(Kind::Interactive {
                client_id: "id".into(),
                client_secret: None,
            }),
            Some(transport.clone()),
        )
        .unwrap();
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_err())),
        );
        auth.set_interactive_login(
            "https://issuer.test/authorize",
            "app://callback",
            login.clone(),
        )
        .unwrap();
        let completed = Arc::new(AtomicUsize::new(0));
        for _ in 0..2 {
            let completed = completed.clone();
            auth.authenticate(
                "https://example.test",
                Box::new(move |result| {
                    assert_eq!(result.unwrap().unwrap().value(), "issued");
                    completed.fetch_add(1, Ordering::SeqCst);
                }),
            );
        }
        assert!(transport.requests.lock().unwrap().is_empty());
        let (url, redirect_uri, respond) = login.requests.lock().unwrap().pop_front().unwrap();
        let state = url
            .split('&')
            .find_map(|part| part.strip_prefix("state="))
            .unwrap();
        respond(Ok(AuthorizationResponse {
            redirect_uri,
            state: state.into(),
            code: "code".into(),
        }));
        let (request, complete) = transport.requests.lock().unwrap().pop_front().unwrap();
        assert!(request.body.contains("grant_type=authorization_code"));
        assert!(!request.body.contains("client_secret="));
        complete(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"issued","expires_in":120,"refresh_token":"new"}"#.into(),
        }));
        assert_eq!(completed.load(Ordering::SeqCst), 2);
        auth.invalidate("issued");
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_err())),
        );
        let (request, complete) = transport.requests.lock().unwrap().pop_front().unwrap();
        assert!(request.body.contains("refresh_token=new"));
        complete(Err(Error::new("network unavailable")));
    }

    #[test]
    fn interactive_access_token_without_refresh_reauthenticates_after_invalidation() {
        let transport = Arc::new(ManualTransport::default());
        let login = Arc::new(ManualLogin::default());
        let auth = Authenticator::new(
            config(Kind::Interactive {
                client_id: "id".into(),
                client_secret: None,
            }),
            Some(transport.clone()),
        )
        .unwrap();
        auth.set_interactive_login(
            "https://issuer.test/authorize",
            "app://callback",
            login.clone(),
        )
        .unwrap();
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_ok())),
        );
        let (url, redirect_uri, respond) = login.requests.lock().unwrap().pop_front().unwrap();
        let state = url
            .split('&')
            .find_map(|part| part.strip_prefix("state="))
            .unwrap();
        respond(Ok(AuthorizationResponse {
            redirect_uri,
            state: state.into(),
            code: "code".into(),
        }));
        let (_, complete) = transport.requests.lock().unwrap().pop_front().unwrap();
        complete(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"issued","expires_in":120}"#.into(),
        }));
        auth.invalidate("issued");
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_err())),
        );
        let (_, _, respond) = login.requests.lock().unwrap().pop_front().unwrap();
        respond(Err(Error::new("cancelled")));
        assert!(transport.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn interactive_recovery_rejects_unmatched_redirects_without_exchanging_code() {
        let transport = Arc::new(ManualTransport::default());
        let login = Arc::new(ManualLogin::default());
        let auth = Authenticator::new(
            config(Kind::RefreshToken {
                client_id: "id".into(),
                client_secret: None,
                refresh_token: "old".into(),
            }),
            Some(transport.clone()),
        )
        .unwrap();
        auth.set_interactive_login(
            "https://issuer.test/authorize",
            "app://callback",
            login.clone(),
        )
        .unwrap();
        for wrong_uri in [false, true] {
            let completed = Arc::new(AtomicUsize::new(0));
            let output = completed.clone();
            auth.authenticate(
                "https://example.test",
                Box::new(move |result| {
                    assert!(result.is_err());
                    output.fetch_add(1, Ordering::SeqCst);
                }),
            );
            let (_, refresh) = transport.requests.lock().unwrap().pop_front().unwrap();
            refresh(Ok(HttpResponse {
                status: 400,
                body: r#"{"error":"invalid_grant"}"#.into(),
            }));
            let (url, _, respond) = login.requests.lock().unwrap().pop_front().unwrap();
            let state = url
                .split('&')
                .find_map(|part| part.strip_prefix("state="))
                .unwrap();
            respond(Ok(AuthorizationResponse {
                redirect_uri: if wrong_uri {
                    "app://other"
                } else {
                    "app://callback"
                }
                .into(),
                state: if wrong_uri { state } else { "wrong" }.into(),
                code: "code".into(),
            }));
            assert_eq!(completed.load(Ordering::SeqCst), 1);
        }
        assert!(transport.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn authorization_sessions_are_single_use_even_after_invalid_state() {
        let transport = Arc::new(ManualTransport::default());
        let transport_dyn: Arc<dyn Transport> = transport.clone();
        let session = AuthorizationSession::new(
            "https://issuer.test/authorize",
            "https://issuer.test/token",
            "client",
            "app://redirect",
        )
        .unwrap();
        let copy = session.clone();
        session.exchange(
            &transport_dyn,
            "wrong",
            "code",
            Box::new(|result| assert!(result.is_err())),
        );
        copy.exchange(
            &transport_dyn,
            &session.state,
            "code",
            Box::new(|result| assert!(result.is_err())),
        );
        assert!(transport.requests.lock().unwrap().is_empty());
    }

    #[test]
    fn rotated_refresh_tokens_are_retained_when_persistence_fails() {
        struct Store(AtomicUsize);
        impl TokenStore for Store {
            fn load(&self) -> Result<Option<String>, Error> {
                Ok(None)
            }
            fn save(&self, refresh_token: &str) -> Result<(), Error> {
                assert_eq!(refresh_token, "rotated");
                if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
                    Err(Error::new("store failure"))
                } else {
                    Ok(())
                }
            }
        }

        let transport = Arc::new(ManualTransport::default());
        let store = Arc::new(Store(AtomicUsize::new(0)));
        let mut settings = config(Kind::RefreshToken {
            client_id: "id".into(),
            client_secret: None,
            refresh_token: "original".into(),
        });
        settings.store = Some(store.clone());
        let auth = Authenticator::new(settings, Some(transport.clone())).unwrap();
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_err())),
        );
        let (first, complete) = transport.requests.lock().unwrap().pop_front().unwrap();
        assert!(first.body.contains("refresh_token=original"));
        complete(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"issued","expires_in":120,"refresh_token":"rotated"}"#.into(),
        }));
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_ok())),
        );
        let (second, complete) = transport.requests.lock().unwrap().pop_front().unwrap();
        assert!(second.body.contains("refresh_token=rotated"));
        complete(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"issued","expires_in":120}"#.into(),
        }));
        assert_eq!(store.0.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn password_grant_switches_to_and_restores_rotating_refresh_tokens() {
        #[derive(Default)]
        struct Store(Mutex<Option<String>>);
        impl TokenStore for Store {
            fn load(&self) -> Result<Option<String>, Error> {
                Ok(self.0.lock().unwrap().clone())
            }
            fn save(&self, token: &str) -> Result<(), Error> {
                *self.0.lock().unwrap() = Some(token.into());
                Ok(())
            }
        }
        let transport = Arc::new(ManualTransport::default());
        let store = Arc::new(Store::default());
        let settings = || {
            let mut config = config(Kind::Password {
                client_id: "client".into(),
                client_secret: None,
                username: "user".into(),
                password: "password".into(),
                scope: Some("scope".into()),
            });
            config.store = Some(store.clone());
            config
        };
        let auth = Authenticator::new(settings(), Some(transport.clone())).unwrap();
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_ok())),
        );
        let (request, completion) = transport.requests.lock().unwrap().pop_front().unwrap();
        assert!(
            request.body.contains("grant_type=password") && request.body.contains("scope=scope")
        );
        completion(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"issued","expires_in":120,"refresh_token":"first"}"#.into(),
        }));
        assert_eq!(store.load().unwrap().as_deref(), Some("first"));
        auth.invalidate("issued");
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_ok())),
        );
        let (request, completion) = transport.requests.lock().unwrap().pop_front().unwrap();
        assert!(
            request.body.contains("grant_type=refresh_token")
                && request.body.contains("refresh_token=first")
        );
        assert!(!request.body.contains("password="));
        completion(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"renewed","expires_in":120,"refresh_token":"second"}"#.into(),
        }));
        assert_eq!(store.load().unwrap().as_deref(), Some("second"));
        let restored = Authenticator::new(settings(), Some(transport.clone())).unwrap();
        restored.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_ok())),
        );
        let (request, completion) = transport.requests.lock().unwrap().pop_front().unwrap();
        assert!(
            request.body.contains("refresh_token=second") && !request.body.contains("password=")
        );
        completion(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"restored","expires_in":120}"#.into(),
        }));
    }

    #[test]
    fn generate_token_bindings_are_validated_and_sent() {
        for (referer, ip, binding) in [
            (Some("https://app.test"), None, "client=referer"),
            (None, Some("192.0.2.1"), "client=ip"),
            (None, None, "client=requestip"),
        ] {
            let transport = Arc::new(ManualTransport::default());
            let auth = Authenticator::new(
                config(Kind::GenerateToken(crate::protocol::GenerateTokenRequest {
                    username: "user".into(),
                    password: "password".into(),
                    referer: referer.map(str::to_owned),
                    ip: ip.map(str::to_owned),
                    expiration_minutes: Some(60),
                })),
                Some(transport.clone()),
            )
            .unwrap();
            auth.authenticate(
                "https://example.test",
                Box::new(|result| assert!(result.is_ok())),
            );
            let (request, completion) = transport.requests.lock().unwrap().pop_front().unwrap();
            assert!(request.body.contains(binding) && request.body.contains("expiration=60"));
            let expires = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis()
                + 120_000;
            completion(Ok(HttpResponse {
                status: 200,
                body: format!(r#"{{"token":"issued","expires":{expires}}}"#),
            }));
        }
        let request = crate::protocol::GenerateTokenRequest {
            username: "user".into(),
            password: "password".into(),
            referer: Some("https://app.test".into()),
            ip: Some("192.0.2.1".into()),
            expiration_minutes: None,
        };
        assert!(
            Authenticator::new(
                config(Kind::GenerateToken(request)),
                Some(Arc::new(ManualTransport::default()))
            )
            .is_err()
        );
    }

    #[test]
    fn portal_discovery_surfaces_failures_and_renews_successful_tokens() {
        let transport = Arc::new(ManualTransport::default());
        let auth = Authenticator::new(
            config(Kind::PortalDiscovery {
                referer: "https://example.test".into(),
                expiration_minutes: Some(120),
            }),
            Some(transport.clone()),
        )
        .unwrap();
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_err())),
        );
        let (request, completion) = transport.requests.lock().unwrap().pop_front().unwrap();
        assert!(request.body.contains("client=referer"));
        assert!(!request.body.contains("username=") && !request.body.contains("password="));
        completion(Err(Error::new("network unavailable")));
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_ok())),
        );
        let (_, completion) = transport.requests.lock().unwrap().pop_front().unwrap();
        let expires = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis()
            + 120_000;
        completion(Ok(HttpResponse {
            status: 200,
            body: format!(r#"{{"token":"discovered","expires":{expires}}}"#),
        }));
        auth.invalidate("discovered");
        auth.authenticate(
            "https://example.test",
            Box::new(|result| assert!(result.is_err())),
        );
        let (_, completion) = transport.requests.lock().unwrap().pop_front().unwrap();
        completion(Ok(HttpResponse {
            status: 200,
            body: r#"{"error":{"code":403}}"#.into(),
        }));
    }

    #[test]
    fn one_shot_exchanges_validate_requests_and_responses() {
        let transport = Arc::new(ManualTransport::default());
        let shared: Arc<dyn Transport> = transport.clone();
        let grant = crate::protocol::OAuthGrant::ClientCredentials {
            client_id: "client".into(),
            client_secret: "secret".into(),
        };
        oauth_token_once(
            &shared,
            "https://issuer.test",
            "https://other.test/token",
            &grant,
            Box::new(|result| assert!(result.is_err())),
        );
        assert!(transport.requests.lock().unwrap().is_empty());
        for body in [
            r#"{"error":{"code":498}}"#,
            r#"{"access_token":""}"#,
            r#"{"access_token":"token","token_type":"Basic"}"#,
        ] {
            oauth_token_once(
                &shared,
                "https://issuer.test",
                "https://issuer.test/token",
                &grant,
                Box::new(|result| assert!(result.is_err())),
            );
            let (_, complete) = transport.requests.lock().unwrap().pop_front().unwrap();
            complete(Ok(HttpResponse {
                status: 200,
                body: body.into(),
            }));
        }
    }

    #[test]
    fn federated_tokens_are_scoped_to_the_configured_server() {
        let transport = Arc::new(ManualTransport::default());
        let mut portal_config = config(Kind::ApiKey("portal-token".into()));
        portal_config.trusted_origins = vec!["https://issuer.test".into()];
        let portal = Authenticator::new(portal_config, None).unwrap();
        let mut settings = config(Kind::FederatedServer {
            server_url: "https://example.test/arcgis".into(),
            portal,
        });
        settings.trusted_origins.push("https://other.test".into());
        let auth = Authenticator::new(settings, Some(transport.clone())).unwrap();
        auth.authenticate(
            "https://other.test",
            Box::new(|result| assert!(result.is_err())),
        );
        assert!(transport.requests.lock().unwrap().is_empty());
        auth.authenticate(
            "https://example.test/resource",
            Box::new(|result| assert_eq!(result.unwrap().unwrap().value(), "server-token")),
        );
        let (request, completion) = transport.requests.lock().unwrap().pop_front().unwrap();
        assert!(request.body.contains("token=portal-token"));
        assert!(
            request
                .body
                .contains("serverUrl=https%3A%2F%2Fexample.test%2Farcgis")
        );
        let expires = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis()
            + 120_000;
        completion(Ok(HttpResponse {
            status: 200,
            body: format!(r#"{{"token":"server-token","expires":{expires}}}"#),
        }));
    }

    #[test]
    fn raw_oauth_grants_reject_untrusted_endpoints_and_redact_secrets() {
        let transport = Arc::new(ManualTransport::default());
        let transport_dyn: Arc<dyn Transport> = transport.clone();
        let grant = crate::protocol::OAuthGrant::ExchangeRefreshToken {
            client_id: "client".into(),
            refresh_token: "sensitive-refresh-token".into(),
            redirect_uri: "app://redirect".into(),
        };
        assert!(!format!("{grant:?}").contains("sensitive-refresh-token"));
        exchange_oauth(
            &transport_dyn,
            "https://issuer.test",
            "https://other.test/token",
            &grant,
            Box::new(|result| assert!(result.is_err())),
        );
        assert!(transport.requests.lock().unwrap().is_empty());
        exchange_oauth(
            &transport_dyn,
            "https://issuer.test",
            "https://issuer.test/token",
            &grant,
            Box::new(|result| assert!(result.is_ok())),
        );
        let (request, completion) = transport.requests.lock().unwrap().pop_front().unwrap();
        assert!(request.body.contains("grant_type=exchange_refresh_token"));
        completion(Ok(HttpResponse {
            status: 200,
            body: r#"{"access_token":"issued","expires_in":120}"#.into(),
        }));
    }
}
