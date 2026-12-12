//! ArcGIS Notebook Server resource tree.

use std::future::Future;

use super::NotebookServer;
use crate::{Error, RestEndpoint};

use crate::service::{ServiceOperation, ServiceResource};

/// Resources owned by one Notebook Server.
#[derive(Clone)]
pub struct NotebookResources {
    endpoint: RestEndpoint,
}

/// Notebook runtime resources.
#[derive(Clone)]
pub struct NotebookRuntimes {
    endpoint: RestEndpoint,
}

/// Notebook item resources.
#[derive(Clone)]
pub struct Notebooks {
    endpoint: RestEndpoint,
}

/// Notebook snapshot resources.
#[derive(Clone)]
pub struct NotebookSnapshots {
    endpoint: RestEndpoint,
}

/// Notebook file resources.
#[derive(Clone)]
pub struct NotebookFiles {
    endpoint: RestEndpoint,
}

/// Notebook secret resources.
#[derive(Clone)]
pub struct NotebookSecrets {
    endpoint: RestEndpoint,
}

impl NotebookServer {
    /// Returns notebook runtime, file, snapshot, and secret resources.
    pub fn resources(&self) -> NotebookResources {
        NotebookResources {
            endpoint: self.endpoint().clone(),
        }
    }
}

impl NotebookResources {
    /// Returns notebook runtime resources.
    pub fn runtimes(&self) -> NotebookRuntimes {
        NotebookRuntimes {
            endpoint: self.endpoint.child("runtimes"),
        }
    }

    /// Returns notebook resources.
    pub fn notebooks(&self) -> Notebooks {
        Notebooks {
            endpoint: self.endpoint.child("notebooks"),
        }
    }

    /// Returns notebook snapshot resources.
    pub fn snapshots(&self) -> NotebookSnapshots {
        NotebookSnapshots {
            endpoint: self.endpoint.child("snapshots"),
        }
    }

    /// Returns Notebook Server file resources.
    pub fn files(&self) -> NotebookFiles {
        NotebookFiles {
            endpoint: self.endpoint.child("files"),
        }
    }

    /// Returns Notebook Server secret resources.
    pub fn secrets(&self) -> NotebookSecrets {
        NotebookSecrets {
            endpoint: self.endpoint.child("secrets"),
        }
    }
}

impl NotebookRuntimes {
    /// Returns the notebook runtimes endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists configured notebook runtimes.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one runtime resource.
    pub fn runtime(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }
}

impl Notebooks {
    /// Returns the notebooks endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists notebooks.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one notebook resource.
    pub fn notebook(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }

    /// Returns one documented notebook operation.
    pub fn operation(&self, name: &str) -> ServiceOperation {
        ServiceOperation::new(self.endpoint.clone(), name)
    }
}

impl NotebookSnapshots {
    /// Returns the snapshots endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists notebook snapshots.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one snapshot resource.
    pub fn snapshot(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }
}

impl NotebookFiles {
    /// Returns the files endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists notebook files.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one file resource.
    pub fn file(&self, path: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(path))
    }
}

impl NotebookSecrets {
    /// Returns the secrets endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists notebook secrets metadata.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one secret resource.
    pub fn secret(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }
}
