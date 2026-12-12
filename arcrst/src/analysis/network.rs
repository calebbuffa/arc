//! ArcGIS Network Analyst service and solver handles.

use std::future::Future;

use serde_json::{Map, Value};

use crate::{ArcGis, ArcGisJob, Error, RestEndpoint, ServiceResource, job::json_fields};

/// Handle for an ArcGIS Network Analyst REST endpoint.
#[derive(Clone)]
pub struct NetworkAnalysis {
    endpoint: RestEndpoint,
}

/// A Network Analyst solver rooted at one documented solver resource.
#[derive(Clone)]
pub struct NetworkSolver {
    endpoint: RestEndpoint,
}

impl NetworkAnalysis {
    /// Creates a handle rooted at the service's REST endpoint.
    pub fn new(client: ArcGis, base_url: impl AsRef<str>) -> Self {
        Self {
            endpoint: RestEndpoint::new(client, base_url),
        }
    }

    /// Returns the underlying explicit endpoint for all documented operations.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Retrieves root service metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns the Route solver.
    pub fn route(&self) -> NetworkSolver {
        NetworkSolver {
            endpoint: self.endpoint.child("Route"),
        }
    }

    /// Returns the Service Area solver.
    pub fn service_area(&self) -> NetworkSolver {
        NetworkSolver {
            endpoint: self.endpoint.child("ServiceArea"),
        }
    }

    /// Returns the Closest Facility solver.
    pub fn closest_facility(&self) -> NetworkSolver {
        NetworkSolver {
            endpoint: self.endpoint.child("ClosestFacility"),
        }
    }

    /// Returns the origin-destination cost-matrix solver.
    pub fn od_cost_matrix(&self) -> NetworkSolver {
        NetworkSolver {
            endpoint: self.endpoint.child("ODCostMatrix"),
        }
    }

    /// Returns the Location Allocation solver.
    pub fn location_allocation(&self) -> NetworkSolver {
        NetworkSolver {
            endpoint: self.endpoint.child("LocationAllocation"),
        }
    }

    /// Returns the travel-mode metadata resource.
    pub fn travel_modes(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint.child("travelModes"))
    }
}

impl NetworkSolver {
    /// Runs this solver synchronously when supported by the service.
    pub fn solve<T: serde::de::DeserializeOwned>(
        &self,
        parameters: &Map<String, Value>,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint
            .post_form_json("solve", &json_fields(parameters))
    }

    /// Starts this solver asynchronously when supported by the service.
    pub fn submit(
        &self,
        parameters: &Map<String, Value>,
    ) -> impl Future<Output = Result<ArcGisJob, Error>> + Send {
        let ep = self.endpoint.clone();
        let fields = json_fields(parameters);
        async move {
            let json: Value = ep.post_form_json("submitJob", &fields).await?;
            let job_id = json
                .get("jobId")
                .and_then(Value::as_str)
                .ok_or(Error::InvalidResponse("ArcGIS job response omitted jobId"))?;
            Ok(ArcGisJob::new(ep, job_id))
        }
    }
}
