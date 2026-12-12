//! ArcGIS Knowledge Graph data-model, transfer, and replica resources.

use std::future::Future;
use std::sync::Arc;

use super::KnowledgeGraphService;
use crate::{Error, HttpResponse, RestEndpoint};

use crate::service::{ServiceOperation, ServiceResource};

/// Resources owned by one Knowledge Graph service.
#[derive(Clone)]
pub struct KnowledgeGraphResources {
    endpoint: RestEndpoint,
}

/// Knowledge Graph data-model resources and operations.
#[derive(Clone)]
pub struct KnowledgeGraphDataModel {
    endpoint: RestEndpoint,
}

/// Knowledge Graph data-transfer resources and operations.
#[derive(Clone)]
pub struct KnowledgeGraphDataTransfer {
    endpoint: RestEndpoint,
}

/// Knowledge Graph replica collection resources and operations.
#[derive(Clone)]
pub struct KnowledgeGraphReplicas {
    endpoint: RestEndpoint,
}

/// One Knowledge Graph replica and its replica-scoped operations.
#[derive(Clone)]
pub struct KnowledgeGraphReplica {
    endpoint: RestEndpoint,
}

impl KnowledgeGraphService {
    /// Returns graph data-model, transfer, and replica resources.
    pub fn resources(&self) -> KnowledgeGraphResources {
        KnowledgeGraphResources {
            endpoint: self.endpoint().clone(),
        }
    }
}

impl KnowledgeGraphResources {
    /// Returns the data-model resource manager.
    pub fn data_model(&self) -> KnowledgeGraphDataModel {
        KnowledgeGraphDataModel {
            endpoint: self.endpoint.child("dataModel"),
        }
    }

    /// Returns the binary data-transfer resource manager.
    pub fn data_transfer(&self) -> KnowledgeGraphDataTransfer {
        KnowledgeGraphDataTransfer {
            endpoint: self.endpoint.child("dataTransfer"),
        }
    }

    /// Returns the replica lifecycle resource manager.
    pub fn replicas(&self) -> KnowledgeGraphReplicas {
        KnowledgeGraphReplicas {
            endpoint: self.endpoint.child("replicas"),
        }
    }
}

impl KnowledgeGraphDataModel {
    /// Returns the data-model endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Retrieves Knowledge Graph data-model metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one documented data-model child resource.
    pub fn resource(&self, path: &str) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(path))
    }

    /// Returns one documented data-model operation.
    pub fn operation(&self, name: &str) -> ServiceOperation {
        ServiceOperation::new(self.endpoint.clone(), name)
    }
}

impl KnowledgeGraphDataTransfer {
    /// Returns the data-transfer endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Retrieves data-transfer metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Executes a binary data-transfer request without JSON or form encoding.
    ///
    /// Knowledge Graph deployments commonly use PBF/octet-stream payloads;
    /// the caller owns decoding the returned bytes.
    pub fn execute(
        &self,
        body: Arc<[u8]>,
        content_type: Option<String>,
    ) -> impl Future<Output = Result<HttpResponse, Error>> + Send {
        self.endpoint.post_body("", body, content_type)
    }

    /// Returns one documented data-transfer child resource.
    pub fn resource(&self, path: &str) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(path))
    }

    /// Returns one documented data-transfer operation.
    pub fn operation(&self, name: &str) -> ServiceOperation {
        ServiceOperation::new(self.endpoint.clone(), name)
    }
}

impl KnowledgeGraphReplicas {
    /// Returns the replicas endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists replica metadata.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one replica resource.
    pub fn replica(&self, id: impl AsRef<str>) -> KnowledgeGraphReplica {
        KnowledgeGraphReplica {
            endpoint: self.endpoint.child(id),
        }
    }

    /// Returns one documented replicas operation.
    pub fn operation(&self, name: &str) -> ServiceOperation {
        ServiceOperation::new(self.endpoint.clone(), name)
    }
}

impl KnowledgeGraphReplica {
    /// Returns the replica endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Retrieves replica metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one replica-scoped child resource.
    pub fn resource(&self, path: &str) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(path))
    }

    /// Returns one replica-scoped operation.
    pub fn operation(&self, name: &str) -> ServiceOperation {
        ServiceOperation::new(self.endpoint.clone(), name)
    }
}
