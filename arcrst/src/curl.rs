//! Optional libcurl transport for connection-bound authentication.

use crate::{
    Error,
    client::{HttpBody, HttpMethod, HttpRequest, HttpResponse, RestTransport, TransportFuture},
};
use ::curl::easy::{Auth, Easy, HttpVersion, List};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// A no-redirect HTTPS transport for NTLM or Negotiate.
pub struct CurlTransport {
    identity: arcauth::integrated::Identity,
    client_identity: Option<arcauth::tls::ClientIdentity>,
    ca_bundle: Option<PathBuf>,
    integrated_token_requests: bool,
    integrated_preflight_url: Option<String>,
}

impl CurlTransport {
    /// An optional CA bundle replaces libcurl's default CA bundle.
    pub fn new(identity: arcauth::integrated::Identity, ca_bundle: Option<PathBuf>) -> Self {
        Self {
            identity,
            client_identity: None,
            ca_bundle,
            integrated_token_requests: false,
            integrated_preflight_url: None,
        }
    }

    /// Use the configured identity for token endpoints that require integrated auth.
    pub fn with_integrated_token_requests(mut self) -> Self {
        self.integrated_token_requests = true;
        self
    }

    /// Authenticate with a safe GET on this same-origin URL before mutating requests.
    pub fn with_integrated_preflight_url(mut self, url: impl Into<String>) -> Self {
        self.integrated_preflight_url = Some(url.into());
        self
    }

    /// Also use a client certificate when the libcurl TLS backend supports PEM blobs.
    pub fn with_client_identity(mut self, identity: arcauth::tls::ClientIdentity) -> Self {
        self.client_identity = Some(identity);
        self
    }

    fn send_inner(&self, request: HttpRequest, integrated: bool) -> TransportFuture<'_> {
        let identity = self.identity.clone();
        let client_identity = self.client_identity.clone();
        let ca_bundle = self.ca_bundle.clone();
        let preflight_url = self.integrated_preflight_url.clone();
        Box::pin(async move {
            let origin = arcauth::provider::https_origin(&request.uri)?;
            if integrated {
                identity.validate_target(&request.uri)?;
                if let Some(preflight) = &preflight_url {
                    if arcauth::provider::https_origin(preflight)? != origin {
                        return Err(Error::InvalidRequest(
                            "integrated preflight must use the request origin",
                        )
                        .into());
                    }
                    identity.validate_target(preflight)?;
                    if let Some(client_identity) = &client_identity {
                        client_identity.validate_target(preflight)?;
                    }
                }
            }
            if let Some(client_identity) = &client_identity {
                client_identity.validate_target(&request.uri)?;
            }
            if integrated
                && request
                    .headers
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case("Authorization"))
            {
                return Err(Error::InvalidRequest(
                    "integrated authentication conflicts with Authorization",
                )
                .into());
            }
            let runtime = tokio::runtime::Handle::try_current()
                .map_err(|_| Error::Transport("curl transport requires a Tokio runtime".into()))?;
            let cancelled = Arc::new(AtomicBool::new(false));
            let guard = CancelGuard(cancelled.clone());
            let result = runtime
                .spawn_blocking(move || {
                    perform(
                        request,
                        identity,
                        client_identity,
                        ca_bundle,
                        integrated,
                        preflight_url,
                        cancelled,
                    )
                })
                .await
                .map_err(|_| Error::Transport("curl request task failed".into()))?;
            drop(guard);
            result.map_err(|error| error.into())
        })
    }
}

impl RestTransport for CurlTransport {
    fn send(&self, request: HttpRequest) -> TransportFuture<'_> {
        self.send_inner(request, true)
    }

    fn send_authentication(&self, request: HttpRequest) -> TransportFuture<'_> {
        self.send_inner(request, self.integrated_token_requests)
    }
}

extern "C" fn deny_new_socket(
    _: *mut c_void,
    _: curl_sys::curlsocktype,
    _: *mut curl_sys::curl_sockaddr,
) -> curl_sys::curl_socket_t {
    curl_sys::CURL_SOCKET_BAD
}

fn establish_integrated_connection(
    easy: &mut Easy,
    cancelled: &AtomicBool,
    preflight_url: Option<&str>,
) -> Result<(), Error> {
    let failed = |_| Error::Transport("integrated authentication preflight failed".into());
    if let Some(url) = preflight_url {
        easy.url(url).map_err(failed)?;
        easy.get(true).map_err(failed)?;
        easy.custom_request("GET").map_err(failed)?;
    } else {
        easy.nobody(true).map_err(failed)?;
        easy.custom_request("HEAD").map_err(failed)?;
    }
    let challenged = Cell::new(false);
    {
        let mut transfer = easy.transfer();
        transfer
            .header_function(|line| {
                if line.starts_with(b"HTTP/")
                    && line.split(|b| *b == b' ').nth(1) == Some(&b"401"[..])
                {
                    challenged.set(true);
                }
                true
            })
            .map_err(failed)?;
        transfer
            .write_function(|data| Ok(data.len()))
            .map_err(failed)?;
        transfer
            .progress_function(|_, _, _, _| !cancelled.load(Ordering::Acquire))
            .map_err(failed)?;
        transfer.perform().map_err(failed)?;
    }
    let status = easy.response_code().map_err(failed)?;
    if !challenged.get() || !(200..300).contains(&status) {
        return Err(Error::Transport(
            "integrated authentication preflight was not established".into(),
        ));
    }
    easy.nobody(false).map_err(failed)?;
    // The mutating request must not reconnect after the authenticated HEAD:
    // a new connection would lose connection-bound authentication.
    let status = unsafe {
        curl_sys::curl_easy_setopt(
            easy.raw(),
            curl_sys::CURLOPT_OPENSOCKETFUNCTION,
            deny_new_socket as curl_sys::curl_opensocket_callback,
        )
    };
    if status != curl_sys::CURLE_OK {
        return Err(Error::Transport(
            "cannot bind request to authenticated connection".into(),
        ));
    }
    Ok(())
}

struct CancelGuard(Arc<AtomicBool>);

impl Drop for CancelGuard {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

fn perform(
    request: HttpRequest,
    identity: arcauth::integrated::Identity,
    client_identity: Option<arcauth::tls::ClientIdentity>,
    ca_bundle: Option<PathBuf>,
    integrated: bool,
    preflight_url: Option<String>,
    cancelled: Arc<AtomicBool>,
) -> Result<HttpResponse, Error> {
    let failed = |_| Error::Transport("curl request failed".into());
    let mut easy = Easy::new();
    easy.url(&request.uri).map_err(failed)?;
    easy.follow_location(false).map_err(failed)?;
    easy.ssl_verify_peer(true).map_err(failed)?;
    easy.ssl_verify_host(true).map_err(failed)?;
    easy.signal(false).map_err(failed)?;
    easy.connect_timeout(std::time::Duration::from_secs(30))
        .map_err(failed)?;
    easy.progress(true).map_err(failed)?;
    if let Some(bundle) = ca_bundle {
        easy.cainfo(bundle).map_err(failed)?;
    }
    if let Some(identity) = client_identity {
        easy.ssl_cert_type("PEM").map_err(failed)?;
        easy.ssl_key_type("PEM").map_err(failed)?;
        easy.ssl_cert_blob(identity.pem()).map_err(failed)?;
        easy.ssl_key_blob(identity.pem()).map_err(failed)?;
    }
    if integrated {
        easy.http_version(HttpVersion::V11).map_err(failed)?;
        let version = ::curl::Version::get();
        let supported = match identity.scheme() {
            arcauth::integrated::Scheme::Ntlm => version.feature_ntlm(),
            arcauth::integrated::Scheme::Negotiate => version.feature_spnego(),
        };
        if !supported {
            return Err(Error::Transport(
                "curl does not support the integrated authentication scheme".into(),
            ));
        }
        if identity.credentials().is_none()
            && identity.scheme() == arcauth::integrated::Scheme::Ntlm
            && !version.feature_sspi()
        {
            return Err(Error::Transport(
                "default NTLM credentials require SSPI".into(),
            ));
        }
        let mut auth = Auth::new();
        match identity.scheme() {
            arcauth::integrated::Scheme::Ntlm => {
                auth.ntlm(true);
            }
            arcauth::integrated::Scheme::Negotiate => {
                auth.gssnegotiate(true);
            }
        }
        easy.http_auth(&auth).map_err(failed)?;
        let (username, password) = identity.credentials().unwrap_or(("", ""));
        easy.username(username).map_err(failed)?;
        easy.password(password).map_err(failed)?;
    }
    let mut headers = List::new();
    for (name, value) in request.headers {
        if !valid_header_name(&name)
            || value
                .bytes()
                .any(|byte| (byte < 0x20 && byte != b'\t') || byte == 0x7f)
        {
            return Err(Error::InvalidRequest("invalid HTTP header"));
        }
        let header = if value.is_empty() {
            format!("{name};")
        } else {
            format!("{name}: {value}")
        };
        headers.append(&header).map_err(failed)?;
    }
    let body = match request.body {
        HttpBody::Empty => Vec::new(),
        HttpBody::Form(fields) => {
            headers
                .append("Content-Type: application/x-www-form-urlencoded")
                .map_err(failed)?;
            crate::auth::encode_fields(&fields).into_bytes()
        }
        HttpBody::Bytes {
            bytes,
            content_type,
        } => {
            if let Some(content_type) = content_type {
                if content_type.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
                    return Err(Error::InvalidRequest("invalid content type"));
                }
                headers
                    .append(&format!("Content-Type: {content_type}"))
                    .map_err(failed)?;
            }
            bytes.to_vec()
        }
        HttpBody::Multipart(body) => {
            let (encoded, content_type) = crate::client::encode_multipart(&body)?;
            headers
                .append(&format!("Content-Type: {content_type}"))
                .map_err(failed)?;
            encoded
        }
    };
    let mut headers = Some(headers);
    if preflight_url.is_none() {
        easy.http_headers(headers.take().unwrap()).map_err(failed)?;
    }
    let guarded_request = integrated && (request.method != HttpMethod::Get || !body.is_empty());
    if guarded_request {
        establish_integrated_connection(&mut easy, &cancelled, preflight_url.as_deref())?;
        easy.url(&request.uri).map_err(failed)?;
    }
    if let Some(headers) = headers {
        easy.http_headers(headers).map_err(failed)?;
    }
    if request.method != HttpMethod::Get || !body.is_empty() {
        easy.post_fields_copy(&body).map_err(failed)?;
    }
    easy.custom_request(request.method.as_str())
        .map_err(failed)?;
    let response_headers = RefCell::new(Vec::<(String, String)>::new());
    let response_body = RefCell::new(Vec::new());
    let refused_replay = Cell::new(false);
    {
        let mut transfer = easy.transfer();
        transfer
            .header_function(|line| {
                if line.starts_with(b"HTTP/") {
                    if guarded_request
                        && line.split(|b| *b == b' ').nth(1).is_some_and(|status| {
                            [b"401".as_slice(), b"407", b"417"].contains(&status)
                        })
                    {
                        refused_replay.set(true);
                        return false;
                    }
                    response_headers.borrow_mut().clear();
                    response_body.borrow_mut().clear();
                    return true;
                }
                let Ok(line) = std::str::from_utf8(line) else {
                    return false;
                };
                if let Some((name, value)) = line.split_once(':') {
                    response_headers
                        .borrow_mut()
                        .push((name.to_owned(), value.trim().to_owned()));
                }
                true
            })
            .map_err(failed)?;
        transfer
            .write_function(|data| {
                response_body.borrow_mut().extend_from_slice(data);
                Ok(data.len())
            })
            .map_err(failed)?;
        transfer
            .progress_function(|_, _, _, _| !cancelled.load(Ordering::Acquire))
            .map_err(failed)?;
        if transfer.perform().is_err() {
            return Err(if refused_replay.get() {
                Error::Transport("refusing to replay an integrated authentication request".into())
            } else {
                Error::Transport("curl request failed".into())
            });
        }
    }
    let status = u16::try_from(easy.response_code().map_err(failed)?)
        .map_err(|_| Error::InvalidResponse("invalid HTTP status"))?;
    let headers = response_headers.into_inner();
    let content_type = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| value.clone());
    Ok(HttpResponse {
        status,
        headers,
        body: Arc::from(response_body.into_inner()),
        content_type,
    })
}

fn valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn integrated_transport_rejects_untrusted_or_conflicting_requests() {
        let identity = arcauth::integrated::Identity::new(
            arcauth::integrated::Scheme::Ntlm,
            None,
            &["https://example.test".into(), "https://other.test".into()],
        )
        .unwrap();
        let transport = CurlTransport::new(identity.clone(), None);
        let mut request = HttpRequest {
            method: HttpMethod::Get,
            uri: "https://untrusted.test/".into(),
            headers: Vec::new(),
            body: HttpBody::Empty,
        };
        assert!(transport.send(request.clone()).await.is_err());
        request.uri = "https://example.test/".into();
        request
            .headers
            .push(("Authorization".into(), "Bearer other".into()));
        assert!(transport.send(request).await.is_err());
        let transport = CurlTransport::new(identity, None)
            .with_integrated_preflight_url("https://other.test/safe");
        let request = HttpRequest {
            method: HttpMethod::Post,
            uri: "https://example.test/edit".into(),
            headers: Vec::new(),
            body: HttpBody::Empty,
        };
        assert!(transport.send(request).await.is_err());
    }
}
