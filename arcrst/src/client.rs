use crate::{
    ApiKey, Authentication, Error, OAuthEndpoints, RequestAuthenticator, Token,
    auth_driver::SharedAuthenticator, portal::Portal,
};
use serde::de::DeserializeOwned;
use std::{fmt::Debug, future::Future, pin::Pin, sync::Arc};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum HttpMethod {
    #[default]
    Get,
    Post,
    Put,
    Delete,
}

impl HttpMethod {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Delete => "DELETE",
        }
    }
}

impl std::fmt::Display for HttpMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(feature = "reqwest")]
impl TryFrom<reqwest::Method> for HttpMethod {
    type Error = Error;
    fn try_from(value: reqwest::Method) -> Result<Self, Self::Error> {
        match value {
            reqwest::Method::GET => Ok(Self::Get),
            reqwest::Method::POST => Ok(Self::Post),
            reqwest::Method::PUT => Ok(Self::Put),
            reqwest::Method::DELETE => Ok(Self::Delete),
            _ => Err(Error::Transport(format!(
                "Unsupported HTTP method: {}",
                value.as_str()
            ))),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HttpBody {
    Empty,
    Form(Vec<(String, String)>),
    Bytes {
        bytes: Arc<[u8]>,
        content_type: Option<String>,
    },
    Multipart(MultipartBody),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MultipartBody {
    boundary: String,
    parts: Vec<MultipartPart>,
}

impl MultipartBody {
    pub fn new() -> Self {
        Self::with_boundary(format!("arcrst-{:032x}", rand::random::<u128>()))
    }
    pub fn with_boundary(boundary: impl Into<String>) -> Self {
        Self {
            boundary: boundary.into(),
            parts: Vec::new(),
        }
    }
    pub fn field(&mut self, name: impl Into<String>, value: impl Into<String>) -> &mut Self {
        self.parts.push(MultipartPart {
            name: name.into(),
            file_name: None,
            content_type: None,
            bytes: Arc::from(value.into().into_bytes()),
        });
        self
    }
    pub fn file(
        &mut self,
        name: impl Into<String>,
        file_name: Option<impl Into<String>>,
        content_type: Option<impl Into<String>>,
        bytes: Arc<[u8]>,
    ) -> &mut Self {
        self.parts.push(MultipartPart {
            name: name.into(),
            file_name: file_name.map(Into::into),
            content_type: content_type.map(Into::into),
            bytes,
        });
        self
    }
    pub fn boundary(&self) -> &str {
        &self.boundary
    }
    pub fn parts(&self) -> &[MultipartPart] {
        &self.parts
    }
}

impl Default for MultipartBody {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MultipartPart {
    pub name: String,
    pub file_name: Option<String>,
    pub content_type: Option<String>,
    pub bytes: Arc<[u8]>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub uri: String,
    pub headers: Vec<(String, String)>,
    pub body: HttpBody,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Arc<[u8]>,
    pub content_type: Option<String>,
}

pub type TransportFuture<'a> = Pin<
    Box<
        dyn Future<Output = Result<HttpResponse, Box<dyn std::error::Error + Send + Sync>>>
            + Send
            + 'a,
    >,
>;

pub trait RestTransport: Send + Sync {
    fn send(&self, request: HttpRequest) -> TransportFuture<'_>;

    /// Sends a token request without resource-authentication middleware or redirects.
    /// Explicit transport-level authentication may be used. Implementations must verify
    /// TLS, avoid logging secrets and honor cancellation.
    fn send_authentication(&self, _request: HttpRequest) -> TransportFuture<'_> {
        Box::pin(async {
            Err(Box::new(std::io::Error::other(
                "transport does not support safe authentication requests",
            )) as Box<dyn std::error::Error + Send + Sync>)
        })
    }
}

#[derive(Clone, Debug)]
pub struct ArcGisRequest {
    pub(crate) request: HttpRequest,
}

#[derive(Clone)]
pub struct ArcGis {
    transport: Arc<dyn RestTransport>,
    authentication: Arc<dyn RequestAuthenticator>,
    portal_url: Option<Arc<str>>,
}

impl ArcGis {
    pub fn new(transport: impl RestTransport + 'static) -> Self {
        Self {
            transport: Arc::new(transport),
            authentication: Arc::new(Authentication::None),
            portal_url: None,
        }
    }

    pub fn connect_with(
        pu: impl AsRef<str>,
        transport: impl RestTransport + 'static,
    ) -> Result<Self, Error> {
        let pu = Self::service_url(pu.as_ref());
        if pu.is_empty() {
            return Err(Error::InvalidRequest("ArcGIS Portal URL must not be empty"));
        }
        let mut c = Self {
            transport: Arc::new(transport),
            authentication: Arc::new(Authentication::None),
            portal_url: Some(Arc::from(pu.as_str())),
        };
        let endpoint = format!("{pu}/sharing/rest/generateToken");
        c.authentication = Arc::new(c.shared_authenticator(
            arcauth::provider::Kind::PortalDiscovery {
                referer: pu,
                expiration_minutes: Some(120),
            },
            endpoint,
            arcauth::TokenPlacement::Parameter,
        )?);
        Ok(c)
    }

    pub fn portal_url(&self) -> Option<&str> {
        self.portal_url.as_deref()
    }

    pub fn portal(&self) -> Result<Portal, Error> {
        self.portal_url
            .as_ref()
            .map(|u| Portal::new(self.clone(), u.as_ref()))
            .ok_or(Error::InvalidRequest(
                "ArcGis has no Portal URL; use ArcGis::connect",
            ))
    }

    pub fn with_token(mut self, token: Token) -> Self {
        self.authentication = Arc::new(Authentication::Token(token));
        self
    }
    pub fn with_authentication(mut self, auth: Authentication) -> Self {
        self.authentication = Arc::new(auth);
        self
    }

    pub fn with_authentications(mut self, v: Vec<Authentication>) -> Self {
        self.authentication = Arc::new(Authentication::Chain(v));
        self
    }

    pub fn with_authenticator(mut self, auth: impl RequestAuthenticator + 'static) -> Self {
        self.authentication = Arc::new(auth);
        self
    }

    /// Adds an authenticator after the existing one. Request-dependent
    /// authenticators, such as Digest, must be added after token providers.
    pub fn and_authenticator(mut self, auth: impl RequestAuthenticator + 'static) -> Self {
        self.authentication = Arc::new(crate::auth::RequestAuthenticatorChain::new(vec![
            self.authentication,
            Arc::new(auth),
        ]));
        self
    }

    pub fn without_authentication(mut self) -> Self {
        self.authentication = Arc::new(Authentication::None);
        self
    }

    pub fn with_api_key(self, key: impl Into<String>) -> Result<Self, Error> {
        Ok(self.with_authentication(Authentication::ApiKey(ApiKey::new(key)?)))
    }

    pub fn with_password(
        self,
        username: impl Into<String>,
        password: impl Into<String>,
    ) -> Result<Self, Error> {
        let pu = self
            .portal_url()
            .map(|s| s.to_owned())
            .ok_or(Error::InvalidRequest("password auth requires a Portal URL"))?;
        let auth = self.shared_authenticator(
            arcauth::provider::Kind::PortalPassword {
                username: username.into(),
                password: password.into(),
                referer: pu.clone(),
            },
            format!("{pu}/sharing/rest/generateToken"),
            arcauth::TokenPlacement::Parameter,
        )?;
        Ok(self.with_authenticator(auth))
    }

    pub fn with_oauth(self, cid: impl Into<String>, cs: impl Into<String>) -> Result<Self, Error> {
        let pu = self
            .portal_url()
            .map(|s| s.to_owned())
            .ok_or(Error::InvalidRequest("OAuth requires a Portal URL"))?;
        let auth = self.shared_authenticator(
            arcauth::provider::Kind::ClientCredentials {
                client_id: cid.into(),
                client_secret: cs.into(),
            },
            OAuthEndpoints::portal(&pu).token_url(),
            arcauth::TokenPlacement::Bearer,
        )?;
        Ok(self.with_authenticator(auth))
    }

    pub(crate) fn shared_authenticator(
        &self,
        kind: arcauth::provider::Kind,
        endpoint: String,
        placement: arcauth::TokenPlacement,
    ) -> Result<SharedAuthenticator, Error> {
        let origin = arcauth::provider::https_origin(&endpoint)?;
        SharedAuthenticator::new(
            arcauth::provider::Configuration {
                kind,
                trusted_origins: vec![origin.clone()],
                placement,
                issuer_origin: origin,
                token_endpoint: endpoint,
                initial_token: None,
                store: None,
            },
            self.transport.clone(),
        )
    }

    pub fn service_url(url: &str) -> String {
        let mut u = url.trim_end_matches('/').to_owned();
        if u.ends_with("/sharing/rest") {
            u = u.trim_end_matches("/rest").to_owned();
        }
        if u.ends_with("/sharing") {
            u = u.trim_end_matches("/sharing").to_owned();
        }
        u
    }

    pub fn request(&self, base: &str, op: &str, query: &[(String, String)]) -> ArcGisRequest {
        let mut uri = if op.is_empty() {
            format!("{base}?f=json")
        } else if op.contains('?') {
            format!("{base}/{op}")
        } else {
            format!("{base}/{op}?f=json")
        };

        for (n, v) in query {
            uri.push(if uri.contains('?') { '&' } else { '?' });
            uri.push_str(&crate::auth::encode(n));
            uri.push('=');
            uri.push_str(&crate::auth::encode(v));
        }

        ArcGisRequest {
            request: HttpRequest {
                method: HttpMethod::Get,
                uri,
                headers: Vec::new(),
                body: HttpBody::Empty,
            },
        }
    }

    pub fn binary_request(&self, base: &str, op: &str) -> ArcGisRequest {
        ArcGisRequest {
            request: HttpRequest {
                method: HttpMethod::Get,
                uri: format!("{base}/{op}"),
                headers: Vec::new(),
                body: HttpBody::Empty,
            },
        }
    }

    pub fn form_request(&self, base: &str, op: &str, fields: &[(String, String)]) -> ArcGisRequest {
        let mut uri = if op.is_empty() {
            base.to_owned()
        } else {
            format!("{base}/{op}")
        };
        uri.push_str(if uri.contains('?') {
            "&f=json"
        } else {
            "?f=json"
        });
        ArcGisRequest {
            request: HttpRequest {
                method: HttpMethod::Post,
                uri,
                headers: Vec::new(),
                body: HttpBody::Form(fields.to_vec()),
            },
        }
    }

    pub fn body_request(
        &self,
        method: HttpMethod,
        base: &str,
        op: &str,
        query: &[(String, String)],
        body: Arc<[u8]>,
        ct: Option<String>,
    ) -> ArcGisRequest {
        let mut uri = if op.is_empty() {
            base.to_owned()
        } else {
            format!("{base}/{op}")
        };
        for (n, v) in query {
            uri.push(if uri.contains('?') { '&' } else { '?' });
            uri.push_str(&crate::auth::encode(n));
            uri.push('=');
            uri.push_str(&crate::auth::encode(v));
        }
        ArcGisRequest {
            request: HttpRequest {
                method,
                uri,
                headers: Vec::new(),
                body: HttpBody::Bytes {
                    bytes: body,
                    content_type: ct,
                },
            },
        }
    }

    pub fn multipart_request(&self, base: &str, op: &str, body: MultipartBody) -> ArcGisRequest {
        ArcGisRequest {
            request: HttpRequest {
                method: HttpMethod::Post,
                uri: format!("{base}/{op}"),
                headers: Vec::new(),
                body: HttpBody::Multipart(body),
            },
        }
    }

    pub fn fetch(
        &self,
        request: ArcGisRequest,
    ) -> Pin<Box<dyn Future<Output = Result<HttpResponse, Error>> + Send>> {
        let t = self.transport.clone();
        let a = self.authentication.clone();
        let p = self.portal_url.clone();
        Box::pin(async move {
            let mut retried = false;
            loop {
                let authentication = a.authenticate_request(&request.request).await?;
                let mut req = authentication.apply(request.request.clone());
                if let Some(pu) = p.as_ref() {
                    if !req
                        .headers
                        .iter()
                        .any(|(n, _)| n.eq_ignore_ascii_case("referer"))
                    {
                        req.headers.push(("Referer".to_owned(), pu.to_string()));
                    }
                }
                let resp = t
                    .send(req)
                    .await
                    .map_err(|e| Error::Transport(e.to_string()))?;
                a.observe_response(&request.request, &resp)?;
                let challenge = matches!(resp.status, 401 | 498 | 499)
                    || (resp.status == 200
                        && resp
                            .body
                            .iter()
                            .copied()
                            .find(|byte| !byte.is_ascii_whitespace())
                            == Some(b'{')
                        && serde_json::from_slice::<Json>(&resp.body)
                            .ok()
                            .and_then(|value| value.get("error")?.get("code")?.as_i64())
                            .is_some_and(|code| matches!(code, 401 | 498 | 499)));
                if challenge {
                    let can_retry = a.challenge(&authentication, &request.request, &resp)?;
                    if can_retry && !retried && request.request.method == HttpMethod::Get {
                        retried = true;
                        continue;
                    }
                }
                if resp.status == 200 {
                    return Ok(resp);
                }
                return match arcgis_error(&resp.body) {
                    Ok(Some(error)) => Err(Error::Service {
                        status: resp.status,
                        error,
                    }),
                    Ok(None) | Err(_) => Err(Error::HttpStatus {
                        status: resp.status,
                    }),
                };
            }
        })
    }

    pub fn fetch_json<T: DeserializeOwned>(
        &self,
        request: ArcGisRequest,
    ) -> Pin<Box<dyn Future<Output = Result<T, Error>> + Send>> {
        let f = self.fetch(request);
        Box::pin(async move {
            let r = f.await?;
            if let Some(ct) = &r.content_type {
                if ct.contains("octet-stream") || ct.contains("x-protobuf") || ct.contains("image/")
                {
                    return Err(Error::InvalidResponse("expected JSON but received binary"));
                }
            }
            let v: Json = serde_json::from_slice(&r.body).map_err(Error::Json)?;
            if let Some(e) = v
                .get("error")
                .and_then(|e| serde_json::from_value(e.clone()).ok())
            {
                return Err(Error::Service {
                    status: r.status,
                    error: e,
                });
            }
            serde_json::from_value(v).map_err(Error::Json)
        })
    }

    pub(crate) fn authentication_transport(&self) -> Arc<dyn RestTransport> {
        self.transport.clone()
    }
}

impl Debug for ArcGis {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ArcGis")
            .field("portal_url", &self.portal_url)
            .finish()
    }
}

/// The lossless ArcGIS JSON representation.
///
/// Most read operations are generic over `T: DeserializeOwned`; pass `Json`
/// explicitly when you want the raw, lossless document instead of your own
/// typed struct:
///
/// ```ignore
/// let raw = layer.query(request).page::<Json>().await?;
/// ```
pub type Json = serde_json::Value;

#[cfg(feature = "reqwest")]
impl Default for ArcGis {
    fn default() -> Self {
        Self::new(ReqwestTransport::default())
    }
}
#[cfg(feature = "reqwest")]
impl ArcGis {
    pub fn connect(portal_url: impl AsRef<str>) -> Result<Self, Error> {
        Self::connect_with(portal_url, ReqwestTransport::default())
    }
}
fn arcgis_error(bytes: &[u8]) -> Result<Option<crate::error::ArcGisErrorEnvelope>, Error> {
    let v: Json = serde_json::from_slice(bytes)?;
    Ok(v.get("error")
        .and_then(|e| serde_json::from_value(e.clone()).ok()))
}

#[cfg(feature = "reqwest")]
pub struct ReqwestTransport {
    client: reqwest::Client,
    authentication_safe: bool,
    client_identity: Option<arcauth::tls::ClientIdentity>,
}

#[cfg(feature = "reqwest")]
impl ReqwestTransport {
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            client,
            authentication_safe: false,
            client_identity: None,
        }
    }

    /// The caller guarantees that the client verifies TLS and never follows redirects.
    pub fn new_without_redirects(client: reqwest::Client) -> Self {
        Self {
            client,
            authentication_safe: true,
            client_identity: None,
        }
    }

    /// Builds a no-redirect TLS client with an origin-scoped client identity.
    /// Additional PEM roots are trusted along with the platform roots.
    pub fn with_client_identity(
        identity: arcauth::tls::ClientIdentity,
        additional_roots: &[Vec<u8>],
    ) -> Result<Self, Error> {
        let key = reqwest::Identity::from_pem(identity.pem())
            .map_err(|_| Error::InvalidRequest("invalid TLS client identity"))?;
        let mut builder = reqwest::Client::builder()
            .use_rustls_tls()
            .redirect(reqwest::redirect::Policy::none())
            .identity(key);
        for root in additional_roots {
            let root = reqwest::Certificate::from_pem(root)
                .map_err(|_| Error::InvalidRequest("invalid TLS root certificate"))?;
            builder = builder.add_root_certificate(root);
        }
        let client = builder
            .build()
            .map_err(|_| Error::Transport("cannot initialize TLS client".into()))?;
        Ok(Self {
            client,
            authentication_safe: true,
            client_identity: Some(identity),
        })
    }
}

#[cfg(feature = "reqwest")]
impl Default for ReqwestTransport {
    fn default() -> Self {
        Self::new_without_redirects(
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("failed to initialize HTTP client"),
        )
    }
}

#[cfg(feature = "reqwest")]
impl RestTransport for ReqwestTransport {
    fn send_authentication(&self, request: HttpRequest) -> TransportFuture<'_> {
        if self.authentication_safe {
            self.send(request)
        } else {
            Box::pin(async {
                Err(Box::new(std::io::Error::other(
                    "authentication requires a client configured without redirects",
                ))
                    as Box<dyn std::error::Error + Send + Sync>)
            })
        }
    }

    fn send(&self, request: HttpRequest) -> TransportFuture<'_> {
        let client = self.client.clone();
        let identity = self.client_identity.clone();
        Box::pin(async move {
            if let Some(identity) = identity {
                identity.validate_target(&request.uri)?;
            }
            let method = reqwest::Method::from_bytes(request.method.as_str().as_bytes())
                .map_err(|e| Error::Transport(e.to_string()))?;
            let mut req = client.request(method, &request.uri);
            for (n, v) in request.headers {
                req = req.header(n, v);
            }
            req = match request.body {
                HttpBody::Empty => req,
                HttpBody::Form(fields) => req
                    .header(
                        reqwest::header::CONTENT_TYPE,
                        "application/x-www-form-urlencoded",
                    )
                    .body(crate::auth::encode_fields(&fields)),
                HttpBody::Bytes {
                    bytes,
                    content_type,
                } => {
                    if let Some(ct) = content_type {
                        req = req.header(reqwest::header::CONTENT_TYPE, ct);
                    }
                    req.body(bytes.to_vec())
                }
                HttpBody::Multipart(body) => {
                    let (enc, ct) = encode_multipart(&body)?;
                    req.header(reqwest::header::CONTENT_TYPE, ct).body(enc)
                }
            };
            let resp = client
                .execute(req.build().map_err(|e| Error::Transport(e.to_string()))?)
                .await
                .map_err(|e| Error::Transport(e.to_string()))?;
            let status = resp.status().as_u16();
            let ct = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let headers = resp
                .headers()
                .iter()
                .map(|(n, v)| {
                    (
                        n.as_str().to_owned(),
                        v.to_str().unwrap_or_default().to_owned(),
                    )
                })
                .collect();
            let body: Arc<[u8]> = Arc::from(
                resp.bytes()
                    .await
                    .map_err(|e| Error::Transport(e.to_string()))?
                    .as_ref(),
            );
            Ok(HttpResponse {
                status,
                headers,
                body,
                content_type: ct,
            })
        })
    }
}

/// Returns the wire bytes and content type used by the built-in transports.
pub fn encode_multipart(body: &MultipartBody) -> Result<(Vec<u8>, String), Error> {
    let boundary = body.boundary();
    if boundary.is_empty()
        || boundary.len() > 70
        || !boundary
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
    {
        return Err(Error::InvalidRequest("invalid multipart boundary"));
    }
    fn quoted(value: &str) -> Result<String, Error> {
        if value.chars().any(char::is_control) {
            return Err(Error::InvalidRequest("invalid multipart disposition"));
        }
        Ok(value.replace('\\', "\\\\").replace('"', "\\\""))
    }
    let mut enc = Vec::new();
    for part in body.parts() {
        enc.extend_from_slice(format!("--{}\r\n", body.boundary()).as_bytes());
        let name = quoted(&part.name)?;
        let disp = match &part.file_name {
            Some(file_name) => format!(
                "Content-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\n",
                name,
                quoted(file_name)?
            ),
            None => format!("Content-Disposition: form-data; name=\"{}\"\r\n", name),
        };
        enc.extend_from_slice(disp.as_bytes());
        if let Some(ct) = &part.content_type {
            if ct.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
                return Err(Error::InvalidRequest("invalid multipart content type"));
            }
            enc.extend_from_slice(format!("Content-Type: {ct}\r\n").as_bytes());
        }
        enc.extend_from_slice(b"\r\n");
        enc.extend_from_slice(&part.bytes);
        enc.extend_from_slice(b"\r\n");
    }
    enc.extend_from_slice(format!("--{}--\r\n", body.boundary()).as_bytes());
    Ok((
        enc,
        format!("multipart/form-data; boundary={}", body.boundary()),
    ))
}

impl ArcGisRequest {
    pub fn method(&self) -> HttpMethod {
        self.request.method
    }
    pub fn uri(&self) -> &str {
        &self.request.uri
    }
    pub fn body(&self) -> &HttpBody {
        &self.request.body
    }
}

#[cfg(test)]
mod request_tests {
    use super::{ArcGis, HttpMethod, RestTransport};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    struct NoopTransport;

    impl RestTransport for NoopTransport {
        fn send(&self, _request: super::HttpRequest) -> super::TransportFuture<'_> {
            unreachable!()
        }
    }

    #[test]
    fn form_requests_request_json() {
        let client = ArcGis::new(NoopTransport);
        let request = client.form_request("https://example.test/token", "", &[]);

        assert_eq!(request.request.method, HttpMethod::Post);
        assert_eq!(request.request.uri, "https://example.test/token?f=json");
    }

    #[test]
    #[cfg(any(feature = "reqwest", feature = "hyper", feature = "curl"))]
    fn multipart_encoding_preserves_data_and_rejects_header_injection() {
        let mut body = super::MultipartBody::with_boundary("boundary");
        body.file(
            "upload",
            Some("a\"b.txt"),
            Some("text/plain"),
            Arc::from(&b"data"[..]),
        );
        let (encoded, content_type) = super::encode_multipart(&body).unwrap();
        let encoded = String::from_utf8(encoded).unwrap();
        assert!(encoded.contains("filename=\"a\\\"b.txt\""));
        assert!(encoded.contains("\r\n\r\ndata\r\n--boundary--\r\n"));
        assert_eq!(content_type, "multipart/form-data; boundary=boundary");
        body.field("bad\r\nInjected: header", "value");
        assert!(super::encode_multipart(&body).is_err());
        assert!(
            super::encode_multipart(&super::MultipartBody::with_boundary("bad boundary")).is_err()
        );
    }

    #[tokio::test]
    async fn shared_authenticator_drives_deferred_interactive_recovery() {
        use arcauth::provider::{AuthorizationResponse, Completion, InteractiveLogin};

        struct Transport;
        impl RestTransport for Transport {
            fn send(&self, request: super::HttpRequest) -> super::TransportFuture<'_> {
                assert!(request.headers.iter().any(|(name, value)| {
                    name == "Authorization" && value == "Bearer recovered"
                }));
                Box::pin(async {
                    Ok(super::HttpResponse {
                        status: 200,
                        headers: vec![],
                        body: Arc::from(&b"{}"[..]),
                        content_type: None,
                    })
                })
            }
            fn send_authentication(
                &self,
                request: super::HttpRequest,
            ) -> super::TransportFuture<'_> {
                let super::HttpBody::Bytes { bytes, .. } = request.body else {
                    panic!("expected token request body");
                };
                let body = String::from_utf8_lossy(&bytes);
                let (status, response) = if body.contains("grant_type=refresh_token") {
                    (400, r#"{"error":"invalid_grant"}"#)
                } else {
                    assert!(body.contains("grant_type=authorization_code"));
                    (
                        200,
                        r#"{"access_token":"recovered","refresh_token":"new","expires_in":120}"#,
                    )
                };
                Box::pin(async move {
                    Ok(super::HttpResponse {
                        status,
                        headers: vec![],
                        body: Arc::from(response.as_bytes()),
                        content_type: None,
                    })
                })
            }
        }
        type LoginRequest = (String, Completion<AuthorizationResponse>);
        struct Login(Mutex<Option<LoginRequest>>);
        impl InteractiveLogin for Login {
            fn authorize(
                &self,
                url: &str,
                _redirect: &str,
                completion: Completion<AuthorizationResponse>,
            ) {
                *self.0.lock().unwrap() = Some((url.to_owned(), completion));
            }
        }
        for kind in [
            arcauth::provider::Kind::RefreshToken {
                client_id: "client".into(),
                client_secret: None,
                refresh_token: "expired".into(),
            },
            arcauth::provider::Kind::Interactive {
                client_id: "client".into(),
                client_secret: None,
            },
        ] {
            let login = Arc::new(Login(Mutex::new(None)));
            let provider = crate::auth::SharedAuthenticator::new(
                arcauth::provider::Configuration {
                    kind,
                    trusted_origins: vec!["https://example.test".into()],
                    placement: arcauth::TokenPlacement::Bearer,
                    issuer_origin: "https://example.test".into(),
                    token_endpoint: "https://example.test/token".into(),
                    initial_token: None,
                    store: None,
                },
                Arc::new(Transport),
            )
            .unwrap();
            provider
                .provider()
                .set_interactive_login(
                    "https://example.test/authorize",
                    "app://callback",
                    login.clone(),
                )
                .unwrap();
            let client = ArcGis::new(Transport).with_authenticator(provider);
            let task = tokio::spawn(async move {
                client
                    .fetch(client.request("https://example.test", "", &[]))
                    .await
            });
            for _ in 0..1000 {
                if login.0.lock().unwrap().is_some() {
                    break;
                }
                tokio::task::yield_now().await;
            }
            let (url, complete) = login.0.lock().unwrap().take().unwrap();
            let state = url
                .split('&')
                .find_map(|part| part.strip_prefix("state="))
                .unwrap();
            complete(Ok(AuthorizationResponse {
                redirect_uri: "app://callback".into(),
                state: state.into(),
                code: "code".into(),
            }));
            assert!(task.await.unwrap().is_ok());
        }
    }

    #[tokio::test]
    async fn one_shot_authentication_uses_shared_exchange_and_safe_transport() {
        struct Transport(Arc<AtomicUsize>);
        impl RestTransport for Transport {
            fn send(&self, _: super::HttpRequest) -> super::TransportFuture<'_> {
                panic!("authentication must bypass resource transport")
            }

            fn send_authentication(
                &self,
                request: super::HttpRequest,
            ) -> super::TransportFuture<'_> {
                let count = self.0.fetch_add(1, Ordering::SeqCst);
                let super::HttpBody::Bytes { bytes, .. } = request.body else {
                    panic!("expected encoded authentication request");
                };
                let body = String::from_utf8_lossy(&bytes);
                assert!(body.contains("f=json"));
                let response = match count {
                    0 => {
                        assert!(body.contains("username=user"));
                        r#"{"token":"portal","expires":4102444800000,"ssl":true}"#
                    }
                    1 => {
                        assert!(body.contains("serverUrl=https%3A%2F%2Fserver.test"));
                        r#"{"token":"server"}"#
                    }
                    2 => {
                        assert!(body.contains("grant_type=client_credentials"));
                        r#"{"access_token":"oauth","token_type":"Bearer","expires_in":120,"scope":"read"}"#
                    }
                    _ => panic!("unexpected authentication request"),
                };
                Box::pin(async move {
                    tokio::task::yield_now().await;
                    Ok(super::HttpResponse {
                        status: 200,
                        headers: vec![],
                        body: Arc::from(response.as_bytes()),
                        content_type: Some("application/json".into()),
                    })
                })
            }
        }
        let count = Arc::new(AtomicUsize::new(0));
        let client = ArcGis::new(Transport(count.clone()));
        let request = crate::auth::GenerateTokenRequest {
            username: "user".into(),
            password: "password".into(),
            referer: None,
            expiration_minutes: None,
            ip: None,
        };
        let portal = request
            .execute(&client, "https://portal.test/token")
            .await
            .unwrap();
        assert_eq!(portal.token, "portal");
        let server = crate::auth::FederatedServerTokenRequest {
            portal_token: portal.token,
            server_url: "https://server.test".into(),
            expiration_minutes: None,
        }
        .execute(&client, "https://portal.test")
        .await
        .unwrap();
        assert_eq!(server.token, "server");
        let grant = crate::auth::OAuthGrant::ClientCredentials {
            client_id: "client".into(),
            client_secret: "secret".into(),
        };
        let token = grant
            .execute(
                &client,
                &crate::auth::OAuthEndpoints::new("https://portal.test/oauth"),
            )
            .await
            .unwrap();
        assert_eq!(token.scope.as_deref(), Some("read"));
        assert!(
            request
                .execute(&client, "http://portal.test/token")
                .await
                .is_err()
        );
        assert_eq!(count.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn cookie_session_tracks_response_cookies_for_subsequent_requests() {
        struct CookieTransport(AtomicUsize);
        impl RestTransport for CookieTransport {
            fn send(&self, request: super::HttpRequest) -> super::TransportFuture<'_> {
                let count = self.0.fetch_add(1, Ordering::SeqCst);
                let cookie = request
                    .headers
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("cookie"));
                match count {
                    0 => assert!(cookie.is_none()),
                    1 | 2 => assert_eq!(cookie.unwrap().1, "session=secret"),
                    3 => assert!(cookie.is_none()),
                    _ => panic!("unexpected request"),
                }
                Box::pin(async move {
                    Ok(super::HttpResponse {
                        status: if count == 0 { 401 } else { 200 },
                        headers: if count == 0 {
                            vec![(
                                "Set-Cookie".into(),
                                "session=secret; Path=/private; Secure; HttpOnly".into(),
                            )]
                        } else {
                            vec![]
                        },
                        body: Arc::from(&b"{}"[..]),
                        content_type: None,
                    })
                })
            }
        }
        let session =
            arcauth::cookies::CookieSession::new(&["https://example.test".into()]).unwrap();
        let client = ArcGis::new(CookieTransport(AtomicUsize::new(0))).with_authenticator(session);
        for path in ["private/login", "private/resource", "public"] {
            client
                .fetch(client.request("https://example.test", path, &[]))
                .await
                .unwrap();
        }
        assert!(
            client
                .fetch(client.request("https://other.test", "", &[]))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn cookie_challenges_retry_at_most_once_and_never_replay_mutations() {
        struct ChallengingTransport(Arc<AtomicUsize>);
        impl RestTransport for ChallengingTransport {
            fn send(&self, _: super::HttpRequest) -> super::TransportFuture<'_> {
                let count = self.0.fetch_add(1, Ordering::SeqCst);
                Box::pin(async move {
                    Ok(super::HttpResponse {
                        status: 401,
                        headers: vec![(
                            "Set-Cookie".into(),
                            format!("session={count}; Path=/; Secure"),
                        )],
                        body: Arc::from(&b"{}"[..]),
                        content_type: None,
                    })
                })
            }
        }
        let count = Arc::new(AtomicUsize::new(0));
        let session =
            arcauth::cookies::CookieSession::new(&["https://example.test".into()]).unwrap();
        let client = ArcGis::new(ChallengingTransport(count.clone())).with_authenticator(session);
        assert!(
            client
                .fetch(client.request("https://example.test", "", &[]))
                .await
                .is_err()
        );
        assert_eq!(count.load(Ordering::SeqCst), 2);
        assert!(
            client
                .fetch(client.form_request("https://example.test", "", &[]))
                .await
                .is_err()
        );
        assert_eq!(count.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn digest_auth_int_accepts_encoded_multipart_requests() {
        let digest = arcauth::digest::DigestAuthenticator::new(
            arcauth::BasicCredentials::new("user", "password").unwrap(),
            &["https://example.test".into()],
        )
        .unwrap();
        digest
            .challenge(
                "https://example.test",
                r#"Digest realm="realm", nonce="nonce", qop="auth-int""#,
            )
            .unwrap();
        let mut body = super::MultipartBody::with_boundary("boundary");
        body.field("field", "value");
        let client = ArcGis::new(NoopTransport);
        let request = client.multipart_request("https://example.test", "upload", body);
        let authentication =
            crate::RequestAuthenticator::authenticate_request(&digest, &request.request)
                .await
                .unwrap();
        let authenticated = authentication.apply(request.request);
        assert!(authenticated.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("authorization") && value.contains("qop=auth-int")
        }));
    }

    #[cfg(feature = "reqwest")]
    #[tokio::test]
    async fn default_transport_does_not_follow_redirects() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut buffer = [0; 1024];
            socket.read(&mut buffer).unwrap();
            write!(socket, "HTTP/1.1 302 Found\r\nLocation: http://{address}/next\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        let transport = super::ReqwestTransport::default();
        let response = transport
            .send(super::HttpRequest {
                method: HttpMethod::Get,
                uri: format!("http://{address}/start"),
                headers: vec![("X-Esri-Authorization".into(), "Bearer secret".into())],
                body: super::HttpBody::Empty,
            })
            .await
            .unwrap();
        assert_eq!(response.status, 302);
        server.join().unwrap();
    }

    #[tokio::test]
    async fn convenience_oauth_coalesces_and_recovers_after_cancellation() {
        use futures_channel::oneshot;
        use std::collections::VecDeque;

        struct State {
            waiting: Mutex<VecDeque<oneshot::Receiver<()>>>,
            token_requests: AtomicUsize,
            resource_requests: AtomicUsize,
        }
        struct Transport(Arc<State>);
        impl RestTransport for Transport {
            fn send(&self, request: super::HttpRequest) -> super::TransportFuture<'_> {
                assert!(
                    request
                        .headers
                        .iter()
                        .any(|(name, value)| name == "Authorization" && value == "Bearer issued")
                );
                self.0.resource_requests.fetch_add(1, Ordering::SeqCst);
                Box::pin(async {
                    Ok(super::HttpResponse {
                        status: 200,
                        headers: vec![],
                        body: Arc::from(&b"{}"[..]),
                        content_type: None,
                    })
                })
            }
            fn send_authentication(
                &self,
                request: super::HttpRequest,
            ) -> super::TransportFuture<'_> {
                assert_eq!(
                    request.uri,
                    "https://example.test/sharing/rest/oauth2/token"
                );
                assert!(
                    matches!(request.body, super::HttpBody::Bytes { ref bytes, .. } if String::from_utf8_lossy(bytes).contains("grant_type=client_credentials"))
                );
                self.0.token_requests.fetch_add(1, Ordering::SeqCst);
                let ready = self.0.waiting.lock().unwrap().pop_front().unwrap();
                Box::pin(async move {
                    ready.await.map_err(|error| {
                        Box::new(error) as Box<dyn std::error::Error + Send + Sync>
                    })?;
                    Ok(super::HttpResponse {
                        status: 200,
                        headers: vec![],
                        body: Arc::from(&b"{\"access_token\":\"issued\",\"expires_in\":120}"[..]),
                        content_type: Some("application/json".into()),
                    })
                })
            }
        }

        let (first_tx, first_rx) = oneshot::channel();
        let (second_tx, second_rx) = oneshot::channel();
        let state = Arc::new(State {
            waiting: Mutex::new(VecDeque::from([first_rx, second_rx])),
            token_requests: AtomicUsize::new(0),
            resource_requests: AtomicUsize::new(0),
        });
        let client = ArcGis::connect_with("https://example.test", Transport(state.clone()))
            .unwrap()
            .with_oauth("client", "secret")
            .unwrap();
        let first = tokio::spawn({
            let client = client.clone();
            async move {
                client
                    .fetch(client.request("https://example.test", "", &[]))
                    .await
            }
        });
        while state.token_requests.load(Ordering::SeqCst) < 1 {
            tokio::task::yield_now().await;
        }
        first.abort();
        assert!(first.await.is_err());
        assert!(first_tx.send(()).is_err());
        let a = tokio::spawn({
            let client = client.clone();
            async move {
                client
                    .fetch(client.request("https://example.test", "", &[]))
                    .await
            }
        });
        let b = tokio::spawn({
            let client = client.clone();
            async move {
                client
                    .fetch(client.request("https://example.test", "", &[]))
                    .await
            }
        });
        while state.token_requests.load(Ordering::SeqCst) < 2 {
            tokio::task::yield_now().await;
        }
        tokio::task::yield_now().await;
        second_tx.send(()).unwrap();
        assert!(a.await.unwrap().is_ok());
        assert!(b.await.unwrap().is_ok());
        assert_eq!(state.token_requests.load(Ordering::SeqCst), 2);
        assert_eq!(state.resource_requests.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn convenience_password_uses_shared_token_service_and_requires_safe_transport() {
        struct PasswordTransport;
        impl RestTransport for PasswordTransport {
            fn send(&self, request: super::HttpRequest) -> super::TransportFuture<'_> {
                assert!(request.uri.contains("token=issued"));
                Box::pin(async {
                    Ok(super::HttpResponse {
                        status: 200,
                        headers: vec![],
                        body: Arc::from(&b"{}"[..]),
                        content_type: None,
                    })
                })
            }
            fn send_authentication(
                &self,
                request: super::HttpRequest,
            ) -> super::TransportFuture<'_> {
                assert_eq!(
                    request.uri,
                    "https://example.test/sharing/rest/generateToken"
                );
                assert!(
                    matches!(request.body, super::HttpBody::Bytes { ref bytes, .. } if String::from_utf8_lossy(bytes).contains("client=referer"))
                );
                Box::pin(async {
                    Ok(super::HttpResponse {
                        status: 200,
                        headers: vec![],
                        body: Arc::from(&b"{\"token\":\"issued\",\"expires\":4102444800000}"[..]),
                        content_type: Some("application/json".into()),
                    })
                })
            }
        }
        let client = ArcGis::connect_with("https://example.test", PasswordTransport)
            .unwrap()
            .with_password("user", "password")
            .unwrap();
        assert!(
            client
                .fetch(client.request("https://example.test", "", &[]))
                .await
                .is_ok()
        );
        assert!(
            client
                .fetch(client.request("https://elsewhere.test", "", &[]))
                .await
                .is_err()
        );
        let unsafe_client = ArcGis::connect_with("https://example.test", NoopTransport)
            .unwrap()
            .with_password("user", "password")
            .unwrap();
        assert!(
            unsafe_client
                .fetch(unsafe_client.request("https://example.test", "", &[]))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn digest_challenge_retries_safe_requests_and_keeps_origin_boundary() {
        struct DigestTransport(Arc<AtomicUsize>);
        impl RestTransport for DigestTransport {
            fn send(&self, request: super::HttpRequest) -> super::TransportFuture<'_> {
                self.0.fetch_add(1, Ordering::SeqCst);
                let authorized = request.headers.iter().any(|(name, value)| {
                    name == "Authorization"
                        && value.starts_with("Digest ")
                        && value.contains("response=")
                });
                Box::pin(async move {
                    Ok(super::HttpResponse {
                        status: if authorized { 200 } else { 401 },
                        headers: if authorized {
                            vec![]
                        } else {
                            vec![(
                            "WWW-Authenticate".into(),
                            "Basic realm=\"other\", Digest realm=\"realm\", nonce=\"nonce\", algorithm=SHA-256, qop=\"auth\"".into(),
                        )]
                        },
                        body: Arc::from(&b"{}"[..]),
                        content_type: Some("application/json".into()),
                    })
                })
            }
        }
        let count = Arc::new(AtomicUsize::new(0));
        let auth = arcauth::digest::DigestAuthenticator::new(
            arcauth::BasicCredentials::new("user", "password").unwrap(),
            &["https://example.test".into()],
        )
        .unwrap();
        let client = ArcGis::new(DigestTransport(count.clone())).with_authenticator(auth);
        assert!(
            client
                .fetch(client.request("https://example.test", "", &[]))
                .await
                .is_ok()
        );
        assert_eq!(count.load(Ordering::SeqCst), 2);
        assert!(
            client
                .fetch(client.request("https://other.test", "", &[]))
                .await
                .is_err()
        );
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn digest_composes_with_renewable_query_tokens() {
        struct Transport {
            requests: Arc<Mutex<Vec<super::HttpRequest>>>,
            tokens: Arc<AtomicUsize>,
        }
        impl RestTransport for Transport {
            fn send(&self, request: super::HttpRequest) -> super::TransportFuture<'_> {
                let authorized = request.headers.iter().any(|(name, value)| {
                    if name != "Authorization" {
                        return false;
                    }
                    let target = request.uri.strip_prefix("https://example.test").unwrap();
                    let target = if target.starts_with('?') {
                        format!("/{target}")
                    } else {
                        target.to_owned()
                    };
                    assert!(value.contains(&format!("uri=\"{target}\"")));
                    true
                });
                self.requests.lock().unwrap().push(request);
                Box::pin(async move {
                    Ok(super::HttpResponse {
                        status: if authorized { 200 } else { 401 },
                        headers: if authorized {
                            vec![]
                        } else {
                            vec![(
                                "WWW-Authenticate".into(),
                                "Digest realm=\"realm\", nonce=\"nonce\", qop=\"auth-int\"".into(),
                            )]
                        },
                        body: Arc::from(&b"{}"[..]),
                        content_type: Some("application/json".into()),
                    })
                })
            }

            fn send_authentication(&self, _: super::HttpRequest) -> super::TransportFuture<'_> {
                let version = self.tokens.fetch_add(1, Ordering::SeqCst);
                Box::pin(async move {
                    Ok(super::HttpResponse {
                        status: 200,
                        headers: vec![],
                        body: Arc::from(
                            format!("{{\"token\":\"issued{version}\",\"expires\":4102444800000}}")
                                .into_bytes(),
                        ),
                        content_type: Some("application/json".into()),
                    })
                })
            }
        }
        let requests = Arc::new(Mutex::new(Vec::new()));
        let tokens = Arc::new(AtomicUsize::new(0));
        let digest = arcauth::digest::DigestAuthenticator::new(
            arcauth::BasicCredentials::new("user", "password").unwrap(),
            &["https://example.test".into()],
        )
        .unwrap();
        let client = ArcGis::connect_with(
            "https://example.test",
            Transport {
                requests: requests.clone(),
                tokens: tokens.clone(),
            },
        )
        .unwrap()
        .with_password("user", "password")
        .unwrap()
        .and_authenticator(digest);
        assert!(
            client
                .fetch(client.request("https://example.test", "", &[]))
                .await
                .is_ok()
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(tokens.load(Ordering::SeqCst), 2);
        assert_ne!(requests[0].uri, requests[1].uri);
    }

    #[tokio::test]
    async fn authenticator_chain_rejects_conflicting_authorization_headers() {
        let digest = arcauth::digest::DigestAuthenticator::new(
            arcauth::BasicCredentials::new("user", "password").unwrap(),
            &["https://example.test".into()],
        )
        .unwrap();
        digest
            .challenge(
                "https://example.test",
                "Digest realm=\"realm\", nonce=\"nonce\", qop=\"auth\"",
            )
            .unwrap();
        let token = crate::auth::Token::new("token", arcauth::TokenPlacement::Bearer).unwrap();
        let client = ArcGis::new(NoopTransport)
            .with_token(token)
            .and_authenticator(digest);
        assert!(matches!(
            client
                .fetch(client.request("https://example.test", "", &[]))
                .await,
            Err(crate::error::Error::InvalidRequest(
                "authentication credentials conflict"
            ))
        ));
    }

    #[cfg(feature = "reqwest")]
    #[test]
    fn client_identity_rejects_invalid_key_material() {
        let identity = arcauth::tls::ClientIdentity::new(
            b"not a PEM identity".to_vec(),
            &["https://example.test".into()],
        )
        .unwrap();
        assert!(super::ReqwestTransport::with_client_identity(identity, &[]).is_err());
    }

    #[tokio::test]
    async fn shared_authenticator_checks_the_resource_origin_before_sending() {
        struct RecordingTransport(Arc<Mutex<Vec<super::HttpRequest>>>);
        impl RestTransport for RecordingTransport {
            fn send(&self, request: super::HttpRequest) -> super::TransportFuture<'_> {
                self.0.lock().unwrap().push(request);
                Box::pin(async {
                    Ok(super::HttpResponse {
                        status: 200,
                        headers: vec![],
                        body: Arc::from(&b"{}"[..]),
                        content_type: Some("application/json".into()),
                    })
                })
            }
        }

        let sent = Arc::new(Mutex::new(Vec::new()));
        let auth = arcauth::provider::Authenticator::new(
            arcauth::provider::Configuration {
                kind: arcauth::provider::Kind::ApiKey("secret".into()),
                trusted_origins: vec!["https://example.test".into()],
                placement: arcauth::TokenPlacement::Bearer,
                issuer_origin: String::new(),
                token_endpoint: String::new(),
                initial_token: None,
                store: None,
            },
            None,
        )
        .unwrap();
        let client = ArcGis::new(RecordingTransport(sent.clone())).with_authenticator(auth);
        client
            .fetch(client.request("https://example.test", "", &[]))
            .await
            .unwrap();
        assert!(
            client
                .fetch(client.request("https://other.test", "", &[]))
                .await
                .is_err()
        );
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert!(
            sent[0]
                .headers
                .iter()
                .any(|(name, value)| { name == "Authorization" && value == "Bearer secret" })
        );
        drop(sent);

        let basic = arcauth::provider::BasicProvider::new(
            arcauth::BasicCredentials::new("user", "password").unwrap(),
            &["https://example.test".into()],
        )
        .unwrap();
        let auth = arcauth::provider::Authenticator::new(
            arcauth::provider::Configuration {
                kind: arcauth::provider::Kind::ApiKey("secret".into()),
                trusted_origins: vec!["https://example.test".into()],
                placement: arcauth::TokenPlacement::EsriBearer,
                issuer_origin: String::new(),
                token_endpoint: String::new(),
                initial_token: None,
                store: None,
            },
            None,
        )
        .unwrap();
        let chain = arcauth::provider::CredentialChain::new(vec![Arc::new(basic), Arc::new(auth)]);
        let sent = Arc::new(Mutex::new(Vec::new()));
        let client = ArcGis::new(RecordingTransport(sent.clone())).with_authenticator(chain);
        client
            .fetch(client.request("https://example.test", "", &[]))
            .await
            .unwrap();
        assert!(
            client
                .fetch(client.request("https://other.test", "", &[]))
                .await
                .is_err()
        );
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert!(
            sent[0]
                .headers
                .iter()
                .any(|(name, value)| name == "Authorization"
                    && value == "Basic dXNlcjpwYXNzd29yZA==")
        );
        assert!(
            sent[0]
                .headers
                .iter()
                .any(|(name, value)| name == "X-Esri-Authorization" && value == "Bearer secret")
        );
    }

    #[tokio::test]
    async fn shared_authentication_refreshes_challenges_without_replaying_mutations() {
        struct TokenTransport(AtomicUsize);
        impl arcauth::provider::Transport for TokenTransport {
            fn post(
                &self,
                _: arcauth::provider::HttpRequest,
                done: arcauth::provider::Completion<arcauth::provider::HttpResponse>,
            ) {
                let count = self.0.fetch_add(1, Ordering::SeqCst) + 1;
                done(Ok(arcauth::provider::HttpResponse {
                    status: 200,
                    body: format!(r#"{{"access_token":"token{count}","expires_in":120}}"#),
                }));
            }
        }
        struct ChallengeTransport(Arc<AtomicUsize>);
        impl RestTransport for ChallengeTransport {
            fn send(&self, _: super::HttpRequest) -> super::TransportFuture<'_> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Box::pin(async {
                    Ok(super::HttpResponse {
                        status: 200,
                        headers: vec![],
                        body: Arc::from(
                            &b" {\"error\":{\"code\":498,\"message\":\"expired\"}}"[..],
                        ),
                        content_type: Some("application/json".into()),
                    })
                })
            }
        }
        let tokens = Arc::new(TokenTransport(AtomicUsize::new(0)));
        let requests = Arc::new(AtomicUsize::new(0));
        let auth = arcauth::provider::Authenticator::new(
            arcauth::provider::Configuration {
                kind: arcauth::provider::Kind::ClientCredentials {
                    client_id: "id".into(),
                    client_secret: "secret".into(),
                },
                trusted_origins: vec!["https://example.test".into()],
                placement: arcauth::TokenPlacement::Bearer,
                issuer_origin: "https://issuer.test".into(),
                token_endpoint: "https://issuer.test/token".into(),
                initial_token: None,
                store: None,
            },
            Some(tokens.clone()),
        )
        .unwrap();
        let client = ArcGis::new(ChallengeTransport(requests.clone())).with_authenticator(auth);
        client
            .fetch(client.request("https://example.test", "", &[]))
            .await
            .unwrap();
        assert_eq!(requests.load(Ordering::SeqCst), 2);
        assert_eq!(tokens.0.load(Ordering::SeqCst), 2);
        client
            .fetch(client.form_request("https://example.test", "", &[]))
            .await
            .unwrap();
        assert_eq!(requests.load(Ordering::SeqCst), 3);
        assert_eq!(tokens.0.load(Ordering::SeqCst), 3);
    }
}
