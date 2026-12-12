//! ArcGIS Enterprise versioning, utility-network, validation, and parcel workflows.

use super::{
    ParcelFabricService, UtilityNetworkService, ValidationService, VersionManagementService,
};
use crate::service::ServiceResource;

/// Branch version collections and version-scoped lifecycle operations.
#[derive(Clone)]
pub struct BranchVersions {
    endpoint: crate::RestEndpoint,
}

/// Operations scoped to a single branch version.
#[derive(Clone, Default)]
pub struct BranchVersion {}

impl VersionManagementService {
    /// Returns branch-version lifecycle operations.
    pub fn manager(&self) -> BranchVersions {
        BranchVersions {
            endpoint: self.endpoint().clone(),
        }
    }
}

impl BranchVersions {
    /// Returns one branch version resource.
    pub fn version(&self, _id: impl AsRef<str>) -> BranchVersion {
        BranchVersion {}
    }

    /// Returns the branch version listing resource.
    pub fn list(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint.child("versions"))
    }
}

/// Utility-network topology, association, and subnetwork operations.
#[derive(Clone)]
pub struct UtilityNetworkResources {
    endpoint: crate::RestEndpoint,
}

impl UtilityNetworkService {
    /// Returns utility-network topology, association, and trace configuration resources.
    pub fn resources(&self) -> UtilityNetworkResources {
        UtilityNetworkResources {
            endpoint: self.endpoint().clone(),
        }
    }
}

impl UtilityNetworkResources {
    /// Returns association query and traversal resources.
    pub fn associations(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint.child("associations"))
    }

    /// Returns trace configuration resources.
    pub fn trace_configurations(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint.child("traceConfigurations"))
    }
}

/// Validation Server errors and update operations.
#[derive(Clone)]
pub struct ValidationResources {
    endpoint: crate::RestEndpoint,
}

impl ValidationService {
    /// Returns validation error and update resources.
    pub fn resources(&self) -> ValidationResources {
        ValidationResources {
            endpoint: self.endpoint().clone(),
        }
    }
}

impl ValidationResources {
    /// Returns validation error resources.
    pub fn errors(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint.child("errors"))
    }
}

/// Parcel Fabric record and edit operations.
#[derive(Clone)]
pub struct ParcelFabricResources {
    endpoint: crate::RestEndpoint,
}

impl ParcelFabricService {
    /// Returns parcel record resources and parcel edit operations.
    pub fn resources(&self) -> ParcelFabricResources {
        ParcelFabricResources {
            endpoint: self.endpoint().clone(),
        }
    }
}

impl ParcelFabricResources {
    /// Returns parcel record resources.
    pub fn records(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint.child("records"))
    }
}
