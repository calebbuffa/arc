//! Optional Hyper transport adapter.
//!
//! This adapter intentionally accepts a prebuilt Hyper client. Applications
//! choose the connector (HTTP-only, rustls, native TLS, proxy, mTLS), Tokio
//! runtime, and enterprise authentication policy.

use std::sync::Arc;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full};
use hyper::{
    Request,
    body::Incoming,
    header::{HeaderName, HeaderValue},
};
use hyper_util::client::legacy::{Client, connect::Connect};

use crate::client::TransportFuture;
use crate::{HttpBody, HttpMethod, HttpRequest, HttpResponse, RestTransport};

/// A [`RestTransport`] backed by an application-configured Hyper client.
#[derive(Clone)]
pub struct HyperTransport<C> {
    client: Client<C, Full<Bytes>>,
    authentication_safe: bool,
}

impl<C> HyperTransport<C> {
    /// Wraps a preconfigured Hyper legacy client.
    pub fn new(client: Client<C, Full<Bytes>>) -> Self {
        Self {
            client,
            authentication_safe: false,
        }
    }

    /// The caller guarantees that the connector verifies TLS for HTTPS requests.
    pub fn new_verified_tls(client: Client<C, Full<Bytes>>) -> Self {
        Self {
            client,
            authentication_safe: true,
        }
    }
}

impl<C> RestTransport for HyperTransport<C>
where
    C: Connect + Clone + Send + Sync + 'static,
{
    fn send_authentication(&self, request: HttpRequest) -> TransportFuture<'_> {
        if self.authentication_safe {
            self.send(request)
        } else {
            Box::pin(async {
                Err(Box::new(std::io::Error::other(
                    "authentication requires a connector with verified TLS",
                ))
                    as Box<dyn std::error::Error + Send + Sync>)
            })
        }
    }

    fn send(&self, request: HttpRequest) -> TransportFuture<'_> {
        let client = self.client.clone();
        Box::pin(async move {
            let request = hyper_request(request)?;
            let response: hyper::Response<Incoming> = client.request(request).await?;
            let status = response.status().as_u16();
            let headers = response
                .headers()
                .iter()
                .map(|(name, value)| {
                    Ok((
                        name.as_str().to_owned(),
                        value.to_str().map_err(std::io::Error::other)?.to_owned(),
                    ))
                })
                .collect::<Result<Vec<_>, std::io::Error>>()?;
            let content_type = response
                .headers()
                .get(hyper::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let body = response.into_body().collect().await?.to_bytes();
            Ok(HttpResponse {
                status,
                headers,
                body: Arc::from(body.as_ref()),
                content_type,
            })
        })
    }
}

fn hyper_request(request: HttpRequest) -> Result<Request<Full<Bytes>>, std::io::Error> {
    let mut builder = Request::builder()
        .method(match request.method {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Delete => "DELETE",
        })
        .uri(request.uri);
    let headers = builder
        .headers_mut()
        .ok_or_else(|| std::io::Error::other("Hyper rejected request headers"))?;
    for (name, value) in request.headers {
        headers.insert(
            HeaderName::try_from(name).map_err(std::io::Error::other)?,
            HeaderValue::try_from(value).map_err(std::io::Error::other)?,
        );
    }
    let (body, content_type) = match request.body {
        HttpBody::Empty => (Bytes::new(), None),
        HttpBody::Form(fields) => (
            Bytes::from(
                fields
                    .into_iter()
                    .map(|(name, value)| format!("{}={}", encode(&name), encode(&value)))
                    .collect::<Vec<_>>()
                    .join("&"),
            ),
            Some("application/x-www-form-urlencoded".to_owned()),
        ),
        HttpBody::Bytes {
            bytes,
            content_type,
        } => (Bytes::from_owner(bytes), content_type),
        HttpBody::Multipart(body) => {
            let (encoded, content_type) =
                crate::client::encode_multipart(&body).map_err(std::io::Error::other)?;
            (Bytes::from(encoded), Some(content_type))
        }
    };
    if let Some(content_type) = &content_type {
        headers.insert(
            hyper::header::CONTENT_TYPE,
            HeaderValue::try_from(content_type.as_str()).map_err(std::io::Error::other)?,
        );
    }
    builder.body(Full::new(body)).map_err(std::io::Error::other)
}

fn encode(value: &str) -> String {
    value
        .bytes()
        .flat_map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                vec![char::from(byte)]
            }
            _ => format!("%{byte:02X}").chars().collect(),
        })
        .collect()
}
