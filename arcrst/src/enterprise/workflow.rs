//! ArcGIS Workflow Manager resource tree.

use std::future::Future;

use super::WorkflowManager;
use crate::{Error, RestEndpoint};

use crate::service::{ServiceOperation, ServiceResource};

/// Resources owned by one Workflow Manager service.
#[derive(Clone)]
pub struct WorkflowResources {
    endpoint: RestEndpoint,
}

/// Workflow diagram resources.
#[derive(Clone)]
pub struct WorkflowDiagrams {
    endpoint: RestEndpoint,
}

/// Workflow group resources.
#[derive(Clone)]
pub struct WorkflowGroups {
    endpoint: RestEndpoint,
}

/// Workflow role resources.
#[derive(Clone)]
pub struct WorkflowRoles {
    endpoint: RestEndpoint,
}

/// Workflow lookup resources.
#[derive(Clone)]
pub struct WorkflowLookups {
    endpoint: RestEndpoint,
}

impl WorkflowManager {
    /// Returns Workflow Manager schema and lookup resources.
    pub fn resources(&self) -> WorkflowResources {
        WorkflowResources {
            endpoint: self.endpoint().clone(),
        }
    }
}

impl WorkflowResources {
    /// Returns workflow diagram resources.
    pub fn diagrams(&self) -> WorkflowDiagrams {
        WorkflowDiagrams {
            endpoint: self.endpoint.child("diagrams"),
        }
    }

    /// Returns workflow group resources.
    pub fn groups(&self) -> WorkflowGroups {
        WorkflowGroups {
            endpoint: self.endpoint.child("groups"),
        }
    }

    /// Returns workflow role resources.
    pub fn roles(&self) -> WorkflowRoles {
        WorkflowRoles {
            endpoint: self.endpoint.child("roles"),
        }
    }

    /// Returns workflow lookup resources.
    pub fn lookups(&self) -> WorkflowLookups {
        WorkflowLookups {
            endpoint: self.endpoint.child("lookups"),
        }
    }
}

impl WorkflowDiagrams {
    /// Returns the diagrams endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists diagrams.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one diagram resource.
    pub fn diagram(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }
}

impl WorkflowGroups {
    /// Returns the groups endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists workflow groups.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one group resource.
    pub fn group(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }

    /// Returns one group-scoped operation.
    pub fn operation(&self, name: &str) -> ServiceOperation {
        ServiceOperation::new(self.endpoint.clone(), name)
    }
}

impl WorkflowRoles {
    /// Returns the roles endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists workflow roles.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one role resource.
    pub fn role(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }
}

impl WorkflowLookups {
    /// Returns the lookups endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists workflow lookups.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one lookup resource.
    pub fn lookup(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }

    /// Returns one lookup-scoped operation.
    pub fn operation(&self, name: &str) -> ServiceOperation {
        ServiceOperation::new(self.endpoint.clone(), name)
    }
}
