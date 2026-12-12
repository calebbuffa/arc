use std::{future::Future, pin::Pin};

use serde::de::DeserializeOwned;

use crate::{ArcGis, ArcGisRequest, Error, HttpMethod, HttpResponse, Json, MultipartBody};

/// An explicit ArcGIS REST endpoint rooted at an absolute service URL.
///
/// This is the escape hatch for supported ArcGIS REST operations whose
/// version-specific JSON schemas are not yet represented by a typed client.
/// It performs no implicit paging, retries, fan-out, or conversion.
#[derive(Clone)]
pub struct RestEndpoint {
    client: ArcGis,
    base_url: String,
}

impl RestEndpoint {
    /// Creates an endpoint rooted at an ArcGIS REST URL.
    pub fn new(client: ArcGis, base_url: impl AsRef<str>) -> Self {
        Self {
            client,
            base_url: ArcGis::service_url(base_url.as_ref()),
        }
    }

    /// Returns the normalized endpoint root.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Returns a child endpoint while preserving the configured client and
    /// request authentication.
    pub fn child(&self, path: impl AsRef<str>) -> Self {
        Self::new(
            self.client.clone(),
            format!("{}/{}", self.base_url, path.as_ref().trim_matches('/')),
        )
    }

    /// Builds a GET operation request.
    pub fn get_request(&self, operation: &str, query: &[(String, String)]) -> ArcGisRequest {
        self.client.request(&self.base_url, operation, query)
    }

    /// Builds a raw GET request without adding `f=json`.
    pub fn binary_request(&self, operation: &str) -> ArcGisRequest {
        self.client.binary_request(&self.base_url, operation)
    }

    /// Builds a POST form operation request.
    pub fn post_form_request(&self, operation: &str, fields: &[(String, String)]) -> ArcGisRequest {
        self.client.form_request(&self.base_url, operation, fields)
    }

    /// Builds an operation request with an already encoded body.
    pub fn body_request(
        &self,
        method: HttpMethod,
        operation: &str,
        query: &[(String, String)],
        body: std::sync::Arc<[u8]>,
        content_type: Option<String>,
    ) -> ArcGisRequest {
        self.client
            .body_request(method, &self.base_url, operation, query, body, content_type)
    }

    /// Builds a multipart POST request for Portal uploads and service attachments.
    pub fn multipart_request(&self, operation: &str, body: MultipartBody) -> ArcGisRequest {
        self.client
            .multipart_request(&self.base_url, operation, body)
    }

    /// Executes a GET operation and returns raw response bytes.
    pub fn get(
        &self,
        operation: &str,
        query: &[(String, String)],
    ) -> Pin<Box<dyn Future<Output = Result<HttpResponse, Error>> + Send>> {
        let request = self.get_request(operation, query);
        self.client.fetch(request)
    }

    /// Executes a binary GET operation.
    pub fn get_binary(
        &self,
        operation: &str,
    ) -> Pin<Box<dyn Future<Output = Result<HttpResponse, Error>> + Send>> {
        let request = self.binary_request(operation);
        self.client.fetch(request)
    }

    /// Executes a POST form operation and returns raw response bytes.
    pub fn post_form(
        &self,
        operation: &str,
        fields: &[(String, String)],
    ) -> Pin<Box<dyn Future<Output = Result<HttpResponse, Error>> + Send>> {
        let request = self.post_form_request(operation, fields);
        self.client.fetch(request)
    }

    /// Executes an operation with an already encoded request body.
    pub fn post_body(
        &self,
        operation: &str,
        body: std::sync::Arc<[u8]>,
        content_type: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<HttpResponse, Error>> + Send>> {
        self.client
            .fetch(self.body_request(HttpMethod::Post, operation, &[], body, content_type))
    }

    /// Executes a multipart POST operation and returns raw response bytes.
    pub fn post_multipart(
        &self,
        operation: &str,
        body: MultipartBody,
    ) -> Pin<Box<dyn Future<Output = Result<HttpResponse, Error>> + Send>> {
        self.client.fetch(self.multipart_request(operation, body))
    }

    /// Executes a multipart POST operation and deserializes its JSON response.
    pub fn post_multipart_json<T: DeserializeOwned>(
        &self,
        operation: &str,
        body: MultipartBody,
    ) -> Pin<Box<dyn Future<Output = Result<T, Error>> + Send>> {
        self.client
            .fetch_json(self.multipart_request(operation, body))
    }

    /// Executes a GET operation and deserializes its JSON response.
    pub fn get_json<T: DeserializeOwned>(
        &self,
        operation: &str,
        query: &[(String, String)],
    ) -> Pin<Box<dyn Future<Output = Result<T, Error>> + Send>> {
        let request = self.get_request(operation, query);
        self.client.fetch_json(request)
    }

    /// Executes a POST form operation and deserializes its JSON response.
    pub fn post_form_json<T: DeserializeOwned>(
        &self,
        operation: &str,
        fields: &[(String, String)],
    ) -> Pin<Box<dyn Future<Output = Result<T, Error>> + Send>> {
        let request = self.post_form_request(operation, fields);
        self.client.fetch_json(request)
    }

    /// Executes a JSON POST operation and deserializes its JSON response.
    ///
    /// Sends the body as `application/json` with `f=json` appended to the
    /// query string, which ArcGIS REST services require to return JSON.
    pub fn post_json<T: DeserializeOwned>(
        &self,
        operation: &str,
        body: &Json,
    ) -> Pin<Box<dyn Future<Output = Result<T, Error>> + Send>> {
        match serde_json::to_vec(body) {
            Ok(bytes) => self.client.fetch_json(self.body_request(
                HttpMethod::Post,
                operation,
                &[("f".to_owned(), "json".to_owned())],
                std::sync::Arc::from(bytes),
                Some("application/json".to_owned()),
            )),
            Err(error) => Box::pin(async move { Err(Error::Json(error)) }),
        }
    }
}
