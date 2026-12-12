use std::future::Future;

use serde::{Deserialize, Serialize};

use crate::{ArcGis, Error, RestEndpoint, ServiceResource};

/// Known ArcGIS Server REST service suffixes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum ServiceKind {
    Feature,
    Map,
    Image,
    Scene,
    VectorTile,
    Geocode,
    Geometry,
    Geoprocessing,
    NetworkAnalysis,
    GeoData,
    Schematics,
    KnowledgeGraph,
    WorkflowManager,
    MissionServer,
    RasterAnalytics,
    Ogc,
    UtilityNetwork,
    Validation,
    ParcelFabric,
    VersionManagement,
    Unknown,
}

impl ServiceKind {
    /// Classifies an ArcGIS service type reported by a service directory.
    pub fn parse(value: &str) -> Self {
        match value {
            "FeatureServer" => Self::Feature,
            "MapServer" => Self::Map,
            "ImageServer" => Self::Image,
            "SceneServer" => Self::Scene,
            "VectorTileServer" => Self::VectorTile,
            "GeocodeServer" => Self::Geocode,
            "GeometryServer" => Self::Geometry,
            "GPServer" => Self::Geoprocessing,
            "NAServer" => Self::NetworkAnalysis,
            "GeoDataServer" => Self::GeoData,
            "SchematicsServer" => Self::Schematics,
            "KnowledgeGraphServer" => Self::KnowledgeGraph,
            "WorkflowManager" => Self::WorkflowManager,
            "MissionServer" => Self::MissionServer,
            "RasterAnalyticsServer" => Self::RasterAnalytics,
            "OGCServer" | "OgcServer" => Self::Ogc,
            "UtilityNetworkServer" => Self::UtilityNetwork,
            "ValidationServer" => Self::Validation,
            "ParcelFabricServer" => Self::ParcelFabric,
            "VersionManagementServer" => Self::VersionManagement,
            _ => Self::Unknown,
        }
    }
}

/// A service entry returned by an ArcGIS Server service directory.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ServiceDirectoryEntry {
    pub name: String,
    #[serde(rename = "type")]
    pub service_type: String,
}

/// Server service-directory metadata.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ServiceDirectoryListing {
    #[serde(default)]
    pub folders: Vec<String>,
    #[serde(default)]
    pub services: Vec<ServiceDirectoryEntry>,
}

/// ArcGIS Server service-directory discovery client.
#[derive(Clone)]
pub struct ServiceDirectory {
    endpoint: RestEndpoint,
}

impl ServiceDirectory {
    /// Creates a client rooted at `{server}/rest/services`.
    pub fn new(client: ArcGis, services_url: impl AsRef<str>) -> Self {
        Self {
            endpoint: RestEndpoint::new(client, services_url),
        }
    }

    /// Gets the root directory or a named folder's directory listing.
    pub fn list(
        &self,
        folder: Option<&str>,
    ) -> impl Future<Output = Result<ServiceDirectoryListing, Error>> + Send {
        self.endpoint.get_json(folder.unwrap_or_default(), &[])
    }

    /// Returns the lossless endpoint for service-directory extensions.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Returns a resource handle for a discovered service.
    pub fn service(&self, entry: &ServiceDirectoryEntry) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(&entry.name))
    }

    /// Returns a resource handle for a service name in this directory.
    pub fn named_service(&self, name: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(name.as_ref()))
    }

    /// Retrieves arbitrary directory metadata without losing unknown fields.
    pub fn raw<T: serde::de::DeserializeOwned>(
        &self,
        folder: Option<&str>,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json(folder.unwrap_or_default(), &[])
    }
}

#[cfg(test)]
mod tests {
    use std::{
        future::Future,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
        task::{Context, Poll, Wake, Waker},
    };

    use super::{ServiceDirectory, ServiceDirectoryEntry, ServiceKind};
    use crate::client::TransportFuture;
    use crate::{ArcGis, HttpRequest, HttpResponse, RestTransport};

    struct Capture(Arc<Mutex<Vec<HttpRequest>>>);

    impl RestTransport for Capture {
        fn send(&self, request: HttpRequest) -> TransportFuture<'_> {
            self.0.lock().unwrap().push(request);
            Box::pin(async {
                Ok(HttpResponse {
                    status: 200,
                    headers: Vec::new(),
                    body: Arc::from(&b"{}"[..]),
                    content_type: Some("application/json".to_owned()),
                })
            })
        }
    }

    fn block_on<F: Future>(future: F) -> F::Output {
        struct Noop(AtomicBool);
        impl Wake for Noop {
            fn wake(self: Arc<Self>) {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        let waker = Waker::from(Arc::new(Noop(AtomicBool::new(false))));
        let mut context = Context::from_waker(&waker);
        let mut future = Box::pin(future);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(value) => return value,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }

    #[test]
    fn classifies_extended_arcgis_service_families() {
        assert_eq!(
            ServiceKind::parse("WorkflowManager"),
            ServiceKind::WorkflowManager
        );
        assert_eq!(
            ServiceKind::parse("MissionServer"),
            ServiceKind::MissionServer
        );
        assert_eq!(
            ServiceKind::parse("RasterAnalyticsServer"),
            ServiceKind::RasterAnalytics
        );
        assert_eq!(ServiceKind::parse("OGCServer"), ServiceKind::Ogc);
        assert_eq!(
            ServiceKind::parse("UtilityNetworkServer"),
            ServiceKind::UtilityNetwork
        );
        assert_eq!(
            ServiceKind::parse("ValidationServer"),
            ServiceKind::Validation
        );
        assert_eq!(
            ServiceKind::parse("ParcelFabricServer"),
            ServiceKind::ParcelFabric
        );
        assert_eq!(
            ServiceKind::parse("VersionManagementServer"),
            ServiceKind::VersionManagement
        );
    }

    #[test]
    fn directory_entries_become_owned_service_resources() {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let directory = ServiceDirectory::new(
            ArcGis::new(Capture(requests.clone())),
            "https://example.test/arcgis/rest/services",
        );
        let entry = ServiceDirectoryEntry {
            name: "Cities".to_owned(),
            service_type: "FeatureServer".to_owned(),
        };

        block_on(directory.service(&entry).metadata::<serde_json::Value>()).unwrap();

        assert_eq!(
            requests.lock().unwrap()[0].uri,
            "https://example.test/arcgis/rest/services/Cities?f=json"
        );
    }
}
