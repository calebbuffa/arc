//! ArcGIS real-time and streaming resource handles.
//!
//! The HTTP transport remains the application's I/O boundary. These handles
//! model the REST-discoverable stream and Velocity resources and expose the
//! exact subscription URL/configuration needed by an application's websocket
//! adapter without selecting a websocket runtime.

use std::future::Future;

use serde_json::{Map, Value};

use crate::service::ServiceResource;
use crate::{ArcGis, Error, RestEndpoint, job::json_fields};

/// Handle for an ArcGIS real-time or streaming service.
#[derive(Clone)]
pub struct RealtimeService {
    endpoint: RestEndpoint,
}

/// Stream collection and subscription resources.
#[derive(Clone)]
pub struct Streams {
    endpoint: RestEndpoint,
}

/// One named stream and its lifecycle operations.
#[derive(Clone)]
pub struct Stream {
    endpoint: RestEndpoint,
}

/// ArcGIS Velocity resource manager.
#[derive(Clone)]
pub struct Velocity {
    endpoint: RestEndpoint,
}

/// A websocket subscription descriptor for an application-owned adapter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Subscription {
    url: String,
    parameters: Vec<(String, String)>,
}

impl RealtimeService {
    /// Creates a real-time service handle.
    pub fn new(client: ArcGis, base_url: impl AsRef<str>) -> Self {
        Self {
            endpoint: RestEndpoint::new(client, base_url),
        }
    }

    /// Returns the service endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Retrieves service metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns stream resources.
    pub fn streams(&self) -> Streams {
        Streams {
            endpoint: self.endpoint.child("streams"),
        }
    }

    /// Returns Velocity resources.
    pub fn velocity(&self) -> Velocity {
        Velocity {
            endpoint: self.endpoint.child("velocity"),
        }
    }
}

impl Streams {
    /// Returns the stream collection endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists available streams.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one stream.
    pub fn stream(&self, id: impl AsRef<str>) -> Stream {
        Stream {
            endpoint: self.endpoint.child(id),
        }
    }

    /// Returns a collection-level operation.
    pub fn operation(
        &self,
        name: &str,
        parameters: &Map<String, Value>,
    ) -> impl Future<Output = Result<Value, Error>> + Send {
        let ep = self.endpoint.clone();
        let op = name.to_owned();
        let fields = json_fields(parameters);
        async move { ep.post_form_json(&op, &fields).await }
    }
}

impl Stream {
    /// Returns the stream endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Retrieves stream metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns a stream-scoped operation.
    pub fn operation(
        &self,
        name: &str,
        parameters: &Map<String, Value>,
    ) -> impl Future<Output = Result<Value, Error>> + Send {
        let ep = self.endpoint.clone();
        let op = name.to_owned();
        let fields = json_fields(parameters);
        async move { ep.post_form_json(&op, &fields).await }
    }

    /// Builds the websocket subscription descriptor for this stream.
    pub fn subscription(&self, parameters: Map<String, Value>) -> Subscription {
        Subscription::new(
            self.endpoint
                .base_url()
                .replace("https://", "wss://")
                .replace("http://", "ws://"),
            parameters,
        )
    }

    /// Returns a raw child resource owned by this stream.
    pub fn resource(&self, path: &str) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(path))
    }
}

impl Velocity {
    /// Returns the Velocity endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Retrieves Velocity metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns feeds, analytics, or output resources.
    pub fn resource(&self, path: &str) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(path))
    }

    /// Returns a Velocity operation.
    pub fn operation(
        &self,
        name: &str,
        parameters: &Map<String, Value>,
    ) -> impl Future<Output = Result<Value, Error>> + Send {
        let ep = self.endpoint.clone();
        let op = name.to_owned();
        let fields = json_fields(parameters);
        async move { ep.post_form_json(&op, &fields).await }
    }
}

impl Subscription {
    fn new(url: String, parameters: Map<String, Value>) -> Self {
        let mut parameters: Vec<(String, String)> = parameters
            .iter()
            .map(|(key, value)| {
                (
                    key.clone(),
                    value
                        .as_str()
                        .map_or_else(|| value.to_string(), str::to_owned),
                )
            })
            .collect::<Vec<_>>();
        parameters.sort_by(|left, right| left.0.cmp(&right.0));
        Self { url, parameters }
    }

    /// Returns the websocket URL to pass to an application-owned adapter.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Returns encoded subscription parameters.
    pub fn parameters(&self) -> &[(String, String)] {
        &self.parameters
    }
}
