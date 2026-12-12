//! ArcGIS Raster Analytics resource tree.

use std::future::Future;

use crate::{
    Error, RestEndpoint,
    analysis::GeoprocessingTask,
    service::{ServiceOperation, ServiceResource, endpoint_client},
};

endpoint_client!(
    RasterAnalyticsService,
    "Handle for an ArcGIS raster-analysis service REST endpoint."
);

impl RasterAnalyticsService {
    /// Returns the raster-analysis task collection.
    pub fn tasks(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("tasks"))
    }

    /// Returns a named raster-analysis task.
    pub fn task(&self, name: impl AsRef<str>) -> GeoprocessingTask {
        GeoprocessingTask {
            endpoint: self.endpoint().child(format!("tasks/{}", name.as_ref())),
        }
    }
}

/// Resources owned by one Raster Analytics service.
#[derive(Clone)]
pub struct RasterAnalyticsResources {
    endpoint: RestEndpoint,
}

/// Raster Analytics task resources.
#[derive(Clone)]
pub struct RasterTasks {
    endpoint: RestEndpoint,
}

/// Raster Analytics image-collection resources.
#[derive(Clone)]
pub struct RasterImageCollections {
    endpoint: RestEndpoint,
}

/// Raster Analytics asynchronous job resources.
#[derive(Clone)]
pub struct RasterJobs {
    endpoint: RestEndpoint,
}

impl RasterAnalyticsService {
    /// Returns raster task, image-collection, and job resources.
    pub fn resources(&self) -> RasterAnalyticsResources {
        RasterAnalyticsResources {
            endpoint: self.endpoint().clone(),
        }
    }
}

impl RasterAnalyticsResources {
    /// Returns task discovery resources.
    pub fn tasks(&self) -> RasterTasks {
        RasterTasks {
            endpoint: self.endpoint.child("tasks"),
        }
    }

    /// Returns hosted image-collection resources.
    pub fn image_collections(&self) -> RasterImageCollections {
        RasterImageCollections {
            endpoint: self.endpoint.child("imageCollections"),
        }
    }

    /// Returns asynchronous job resources.
    pub fn jobs(&self) -> RasterJobs {
        RasterJobs {
            endpoint: self.endpoint.child("jobs"),
        }
    }
}

impl RasterTasks {
    /// Returns the tasks endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists Raster Analytics tasks.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one Raster Analytics task resource.
    pub fn task(&self, name: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(name))
    }
}

impl RasterImageCollections {
    /// Returns the image-collections endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists hosted image collections.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one hosted image-collection resource.
    pub fn collection(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }

    /// Returns one documented image-collection operation.
    pub fn operation(&self, name: &str) -> ServiceOperation {
        ServiceOperation::new(self.endpoint.clone(), name)
    }
}

impl RasterJobs {
    /// Returns the jobs endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists jobs.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one job resource.
    pub fn job(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }

    /// Returns one job-collection operation.
    pub fn operation(&self, name: &str) -> ServiceOperation {
        ServiceOperation::new(self.endpoint.clone(), name)
    }
}
