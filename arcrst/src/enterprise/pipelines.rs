//! ArcGIS Data Pipelines run lifecycle resources.

use std::future::Future;

use serde_json::{Map, Value};

use crate::service::{extra_field, opt_setters, opt_string_setters};
use crate::{ArcGis, Error, OperationResult, RestEndpoint, ServiceResource, job::json_fields};

/// Documented list and continuation parameters shared by Data Pipelines
/// definition and run listings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PipelineListRequest {
    /// Continuation token from a previous page.
    pub continuation_token: Option<String>,
    /// Maximum number of records per page.
    pub page_size: Option<u32>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl PipelineListRequest {
    /// Starts an unfiltered listing.
    pub fn new() -> Self {
        Self::default()
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        if let Some(token) = self.continuation_token.clone() {
            fields.insert("continuationToken".to_owned(), Value::String(token));
        }
        if let Some(size) = self.page_size {
            fields.insert("pageSize".to_owned(), Value::from(size));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Handle for an ArcGIS Data Pipelines REST endpoint.
#[derive(Clone)]
pub struct DataPipeline {
    pub(super) endpoint: RestEndpoint,
}

/// Data Pipeline run collection.
#[derive(Clone)]
pub struct PipelineRuns {
    endpoint: RestEndpoint,
}

/// One submitted Data Pipeline run.
#[derive(Clone)]
pub struct PipelineRun {
    endpoint: RestEndpoint,
}

/// Pipeline definition and upload resources.
#[derive(Clone)]
pub struct DataPipelineResources {
    endpoint: RestEndpoint,
}

/// Data Pipeline definition resources.
#[derive(Clone)]
pub struct PipelineDefinitions {
    endpoint: RestEndpoint,
}

/// Data Pipeline upload resources.
#[derive(Clone)]
pub struct PipelineUploads {
    endpoint: RestEndpoint,
}

impl DataPipeline {
    /// Creates a handle rooted at the Data Pipelines REST endpoint.
    pub fn new(client: ArcGis, base_url: impl AsRef<str>) -> Self {
        Self {
            endpoint: RestEndpoint::new(client, base_url),
        }
    }

    /// Retrieves Data Pipelines service metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns the run collection.
    pub fn runs(&self) -> PipelineRuns {
        PipelineRuns {
            endpoint: self.endpoint.child("runs"),
        }
    }

    /// Returns the service's pipeline collection.
    pub fn pipelines(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint.child("pipelines"))
    }

    /// Returns a named pipeline definition.
    pub fn pipeline(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(format!("pipelines/{}", id.as_ref())))
    }

    /// Returns pipeline definitions, runs, and uploads.
    pub fn resources(&self) -> DataPipelineResources {
        DataPipelineResources {
            endpoint: self.endpoint.clone(),
        }
    }
}

impl DataPipelineResources {
    /// Returns pipeline definition resources.
    pub fn pipelines(&self) -> PipelineDefinitions {
        PipelineDefinitions {
            endpoint: self.endpoint.child("pipelines"),
        }
    }

    /// Returns pipeline run resources.
    pub fn runs(&self) -> PipelineRuns {
        PipelineRuns {
            endpoint: self.endpoint.child("runs"),
        }
    }

    /// Returns pipeline upload resources.
    pub fn uploads(&self) -> PipelineUploads {
        PipelineUploads {
            endpoint: self.endpoint.child("uploads"),
        }
    }
}

impl PipelineDefinitions {
    /// Returns the pipeline definition endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists pipeline definitions.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
        request: &PipelineListRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &json_fields(&request.fields()))
    }

    /// Returns one pipeline definition resource.
    pub fn pipeline(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }
}

impl PipelineUploads {
    /// Returns the pipeline uploads endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists uploads.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns one uploaded asset resource.
    pub fn item(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }
}

impl PipelineRuns {
    /// Starts a run for an input Portal item.
    pub fn create<T: serde::de::DeserializeOwned>(
        &self,
        item_id: impl Into<String>,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint
            .post_form_json("", &[("itemId".to_owned(), item_id.into())])
    }

    /// Lists runs using documented filters and continuation parameters.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
        request: &PipelineListRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &json_fields(&request.fields()))
    }

    /// Returns one run and its result/cancellation resources.
    pub fn run(&self, id: impl AsRef<str>) -> PipelineRun {
        PipelineRun {
            endpoint: self.endpoint.child(id),
        }
    }
}

impl PipelineRun {
    /// Retrieves the current run metadata and status.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Retrieves output Portal items and run result metadata.
    pub fn result<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("result", &[])
    }

    /// Cancels an active run.
    pub fn cancel(&self) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint.post_form_json("cancel", &[])
    }
}

impl PipelineListRequest {
    opt_string_setters!(continuation_token => continuation_token);
    opt_setters!(page_size => page_size : u32);
}
