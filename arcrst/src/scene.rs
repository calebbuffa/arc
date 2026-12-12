use serde::Deserialize;

use crate::geometry::Extent;

use std::future::Future;

use serde_json::{Map, Value};

use crate::{
    ArcGis, Error, OperationResult, RestEndpoint,
    job::json_fields,
    service::{extra_field, require_object},
};

/// Client for SceneService discovery operations.
#[derive(Clone)]
pub struct SceneService {
    client: ArcGis,
    base_url: String,
}

/// Scene layer operation and cache-job resources.
#[derive(Clone)]
pub struct SceneOperations {
    endpoint: RestEndpoint,
}

/// One scene cache job resource.
#[derive(Clone)]
pub struct SceneJob {
    endpoint: RestEndpoint,
}

impl SceneService {
    pub fn new(client: ArcGis, base_url: impl AsRef<str>) -> Self {
        Self {
            client,
            base_url: ArcGis::service_url(base_url.as_ref()),
        }
    }

    /// Returns a generic handle for SceneService operations.
    pub fn endpoint(&self) -> RestEndpoint {
        RestEndpoint::new(self.client.clone(), &self.base_url)
    }

    pub fn metadata(&self) -> impl Future<Output = Result<SceneServiceMetadata, Error>> + Send {
        self.client
            .fetch_json(self.client.request(&self.base_url, "", &[]))
    }

    /// Returns scene refresh, edit, cache, and job resources.
    pub fn operations(&self) -> SceneOperations {
        SceneOperations {
            endpoint: self.endpoint(),
        }
    }
}

impl SceneOperations {
    /// Lists scene cache jobs.
    pub fn jobs<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("jobs", &[])
    }

    /// Returns one scene cache job.
    pub fn job(&self, id: impl AsRef<str>) -> SceneJob {
        SceneJob {
            endpoint: self.endpoint.child(format!("jobs/{}", id.as_ref())),
        }
    }

    /// Refreshes the hosted scene layer from its source.
    pub fn refresh(&self) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint.post_form_json("refresh", &[])
    }

    /// Applies scene item property edits.
    pub fn edit(
        &self,
        request: &SceneEditRequest,
    ) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_form_json("edit", &json_fields(&request.fields()))
    }

    /// Returns a version-specific cache or attribute operation, such as
    /// `rebuildCache`, `updateCache`, or `updateAttribute`.
    ///
    /// Hosted-scene cache operations are defined per deployment and release;
    /// the service's `metadata` response documents what each accepts.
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

/// Input for the hosted-scene `edit` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneEditRequest {
    /// Scene item edits, as ArcGIS edits JSON.
    pub edits: Value,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl SceneEditRequest {
    /// Starts an edit batch with one edits document.
    pub fn new(edits: Value) -> Result<Self, Error> {
        require_object(&edits, "scene edits must be an ArcGIS edits object")?;
        Ok(Self {
            edits,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("edits".to_owned(), self.edits.clone());
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

impl SceneJob {
    /// Retrieves this scene job status.
    pub fn status<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Cancels this scene job.
    pub fn cancel(&self) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint.post_form_json("cancel", &[])
    }

    /// Reruns this scene job.
    pub fn rerun<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.post_form_json("rerun", &[])
    }
}

use crate::service::plain_setters;

impl SceneEditRequest {
    plain_setters!(edits => edits : Value);
}

// ---- Shared response/value types (from the former `types` module) ----

/// Scene service root metadata.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SceneServiceMetadata {
    #[serde(default)]
    pub layers: Vec<SceneLayerEntry>,
}

/// Scene layer endpoint discovery information.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SceneLayerEntry {
    pub id: u32,
    #[serde(rename = "layerType")]
    pub layer_type: Option<String>,
    pub href: Option<String>,
    pub full_extent: Option<Extent>,
}
