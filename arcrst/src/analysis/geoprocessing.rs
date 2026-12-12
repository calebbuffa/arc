//! ArcGIS GeoprocessingServer tasks, uploads, and task results.

use std::future::Future;

use serde_json::{Map, Value};

use crate::{
    ArcGis, ArcGisJob, Error, MultipartBody, OperationResult, RestEndpoint, job::json_fields,
};

// ServiceOperation removed — submit now inlined

/// Handle for an ArcGIS GeoprocessingServer REST endpoint.
#[derive(Clone)]
pub struct GeoprocessingService {
    endpoint: RestEndpoint,
}

/// A GeoprocessingServer task.
#[derive(Clone)]
pub struct GeoprocessingTask {
    pub(super) endpoint: RestEndpoint,
}

/// Geoprocessing upload collection.
#[derive(Clone)]
pub struct GeoprocessingUploads {
    endpoint: RestEndpoint,
}

/// One uploaded Geoprocessing file.
#[derive(Clone)]
pub struct UploadedFile {
    endpoint: RestEndpoint,
}

impl GeoprocessingService {
    pub(crate) fn from_endpoint(endpoint: RestEndpoint) -> Self {
        Self { endpoint }
    }

    /// Creates a handle rooted at the service's REST endpoint.
    pub fn new(client: ArcGis, base_url: impl AsRef<str>) -> Self {
        Self {
            endpoint: RestEndpoint::new(client, base_url),
        }
    }

    /// Retrieves service metadata and task listings.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Retrieves service item information.
    pub fn item_info<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("info/iteminfo", &[])
    }

    /// Retrieves the service metadata document without interpreting it.
    pub fn metadata_document(
        &self,
    ) -> impl Future<Output = Result<crate::HttpResponse, Error>> + Send {
        self.endpoint.get_binary("info/metadata")
    }

    /// Returns a task resource that owns metadata, execution, and job conventions.
    pub fn task(&self, name: impl AsRef<str>) -> GeoprocessingTask {
        GeoprocessingTask {
            endpoint: self.endpoint.child(name),
        }
    }

    /// Returns the service upload collection.
    pub fn uploads(&self) -> GeoprocessingUploads {
        GeoprocessingUploads {
            endpoint: self.endpoint.child("uploads"),
        }
    }
}

impl GeoprocessingTask {
    pub(crate) fn from_endpoint(endpoint: RestEndpoint) -> Self {
        Self { endpoint }
    }

    /// Retrieves task metadata and parameter definitions.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Executes this task synchronously.
    pub fn run<T: serde::de::DeserializeOwned>(
        &self,
        parameters: &Map<String, Value>,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint
            .post_form_json("execute", &json_fields(parameters))
    }

    /// Submits this task asynchronously.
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

impl GeoprocessingUploads {
    /// Uploads a multipart file without copying the caller's file buffer.
    pub fn upload<T: serde::de::DeserializeOwned>(
        &self,
        body: MultipartBody,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.post_multipart_json("upload", body)
    }

    /// Returns an uploaded-file resource.
    pub fn item(&self, id: impl AsRef<str>) -> UploadedFile {
        UploadedFile {
            endpoint: self.endpoint.child(id),
        }
    }
}

impl UploadedFile {
    /// Retrieves uploaded-file metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Deletes the uploaded file.
    pub fn delete(&self) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint.post_form_json("delete", &[])
    }
}
