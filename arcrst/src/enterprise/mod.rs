//! Enterprise ArcGIS product services: Workflow Manager, Knowledge Graph,
//! Notebook Server, data pipelines, real-time streams, and specialized
//! versioned-data services.

mod knowledge;
mod notebook;
mod pipelines;
mod realtime;
mod specialized;
mod workflow;

use crate::service::{ServiceOperation, opt_setters, plain_setters, require_text};
use crate::{Error, HttpResponse};
use serde_json::{Map, Value};

use std::future::Future;

use crate::service::{endpoint_client, extra_field};

endpoint_client!(
    UtilityService,
    "Handle for an ArcGIS utility-service REST endpoint."
);
endpoint_client!(
    WorkflowManager,
    "Handle for an ArcGIS Workflow Manager service REST endpoint."
);
endpoint_client!(
    KnowledgeGraphService,
    "Handle for an ArcGIS Knowledge Graph service REST endpoint."
);
endpoint_client!(
    NotebookServer,
    "Handle for an ArcGIS Notebook Server site REST endpoint."
);
endpoint_client!(OgcService, "Handle for an ArcGIS OGC service endpoint.");
endpoint_client!(
    GeoDataService,
    "Handle for an ArcGIS GeoData service REST endpoint."
);
endpoint_client!(
    SchematicsService,
    "Handle for an ArcGIS Schematics service REST endpoint."
);
endpoint_client!(
    MissionService,
    "Handle for an ArcGIS Mission service REST endpoint."
);
endpoint_client!(
    VersionManagementService,
    "Handle for an ArcGIS branch-version management service REST endpoint."
);
endpoint_client!(
    UtilityNetworkService,
    "Handle for an ArcGIS utility-network service REST endpoint."
);
endpoint_client!(
    ValidationService,
    "Handle for an ArcGIS validation service REST endpoint."
);
endpoint_client!(
    ParcelFabricService,
    "Handle for an ArcGIS parcel fabric service REST endpoint."
);

pub use knowledge::{
    KnowledgeGraphDataModel, KnowledgeGraphDataTransfer, KnowledgeGraphReplica,
    KnowledgeGraphReplicas, KnowledgeGraphResources,
};
pub use notebook::{
    NotebookFiles, NotebookResources, NotebookRuntimes, NotebookSecrets, NotebookSnapshots,
    Notebooks,
};
pub use pipelines::{
    DataPipeline, DataPipelineResources, PipelineDefinitions, PipelineRun, PipelineRuns,
    PipelineUploads,
};
pub use realtime::{RealtimeService, Stream, Streams, Subscription, Velocity};
pub use specialized::{
    BranchVersion, BranchVersions, ParcelFabricResources, UtilityNetworkResources,
    ValidationResources,
};
pub use workflow::{
    WorkflowDiagrams, WorkflowGroups, WorkflowLookups, WorkflowResources, WorkflowRoles,
};

use crate::service::ServiceResource;

impl UtilityService {
    pub(crate) fn from_endpoint(endpoint: crate::endpoint::RestEndpoint) -> Self {
        Self { endpoint }
    }
}

impl WorkflowManager {
    /// Returns Workflow Manager jobs.
    pub fn jobs(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("jobs"))
    }

    /// Returns one Workflow Manager job.
    pub fn job(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint().child(format!("jobs/{}", id.as_ref())))
    }

    /// Returns Workflow Manager job templates.
    pub fn job_templates(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("jobTemplates"))
    }

    /// Returns Workflow Manager users and groups.
    pub fn users(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("users"))
    }
}

impl KnowledgeGraphService {
    /// Returns the graph's entities resource.
    pub fn entities(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("entities"))
    }

    /// Returns the graph's relationships resource.
    pub fn relationships(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("relationships"))
    }

    /// Executes an openCypher query against the graph.
    ///
    /// The service responds
    /// with a PBF payload that the application owns decoding.
    pub fn query(
        &self,
        request: &GraphQueryRequest,
    ) -> impl Future<Output = Result<HttpResponse, Error>> + Send {
        let body = request.body();
        self.endpoint().post_body(
            "query",
            std::sync::Arc::from(body),
            Some("application/json".to_owned()),
        )
    }

    /// Runs a graph search across entities and relationships.
    ///
    /// Runs a graph search across entities and relationships; responds with PBF.
    pub fn search(
        &self,
        request: &GraphSearchRequest,
    ) -> impl Future<Output = Result<HttpResponse, Error>> + Send {
        let body = request.body();
        self.endpoint().post_body(
            "search",
            std::sync::Arc::from(body),
            Some("application/json".to_owned()),
        )
    }
}

/// Input for the Knowledge Graph `query` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphQueryRequest {
    /// openCypher query text.
    pub query: String,
    /// Query bindings, as documented bindings JSON.
    pub bindings: Option<Value>,
    /// Includes provenance records in the response.
    pub include_provenance: bool,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl GraphQueryRequest {
    /// Starts a graph query for one openCypher string.
    ///
    /// # Errors
    /// Rejects an empty query.
    pub fn new(query: impl Into<String>) -> Result<Self, Error> {
        let query = query.into();
        require_text(&query, "graph query must not be empty")?;
        Ok(Self {
            query,
            bindings: None,
            include_provenance: false,
            extra: Map::new(),
        })
    }

    fn body(&self) -> Vec<u8> {
        let mut body = serde_json::json!({
            "openCypherQuery": self.query,
            "includeProvenance": self.include_provenance,
        });
        if let Some(bindings) = self.bindings.clone() {
            body["bindings"] = bindings;
        }
        for (key, value) in self.extra.clone() {
            body[key.as_str()] = value;
        }
        serde_json::to_vec(&body).expect("graph query body serializes")
    }

    extra_field!();
}

/// Input for the Knowledge Graph `search` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphSearchRequest {
    /// Search text.
    pub search_query: String,
    /// Which record types to search.
    pub category: GraphSearchCategory,
    /// Includes provenance records in the response.
    pub include_provenance: bool,
    /// Maximum results to return.
    pub max_results: Option<u32>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

/// Record-type filter for [`GraphSearchRequest`], matching the Python API's
/// `esriNamedTypeCategory` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphSearchCategory {
    /// Entities and relationships.
    Both,
    /// Entities only.
    Entities,
    /// Relationships only.
    Relationships,
}

impl GraphSearchCategory {
    /// The wire value sent to the service.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Both => "both",
            Self::Entities => "entities",
            Self::Relationships => "relationships",
        }
    }
}

impl GraphSearchRequest {
    /// Starts a graph search for one search string.
    ///
    /// # Errors
    /// Rejects an empty search string.
    pub fn new(search_query: impl Into<String>) -> Result<Self, Error> {
        let search_query = search_query.into();
        require_text(&search_query, "graph search query must not be empty")?;
        Ok(Self {
            search_query,
            category: GraphSearchCategory::Both,
            include_provenance: false,
            max_results: None,
            extra: Map::new(),
        })
    }

    fn body(&self) -> Vec<u8> {
        let mut body = serde_json::json!({
            "searchQuery": self.search_query,
            "category": self.category.as_str(),
            "includeProvenance": self.include_provenance,
        });
        if let Some(max) = self.max_results {
            body["num"] = Value::from(max);
        }
        for (key, value) in self.extra.clone() {
            body[key.as_str()] = value;
        }
        serde_json::to_vec(&body).expect("graph search body serializes")
    }

    extra_field!();
}

impl GeoDataService {
    /// Returns the replica management resource.
    pub fn replicas(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("replicas"))
    }

    /// Returns the GeoData service query operation.
    pub fn query(&self) -> ServiceOperation {
        ServiceOperation::new(self.endpoint().clone(), "query")
    }
}

impl SchematicsService {
    /// Returns schematic diagrams.
    pub fn diagrams(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("diagrams"))
    }

    /// Returns schematic templates.
    pub fn templates(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("templates"))
    }
}

impl MissionService {
    /// Returns Mission service missions.
    pub fn missions(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("missions"))
    }
}

impl VersionManagementService {
    /// Returns the versions collection.
    pub fn versions(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("versions"))
    }

    /// Returns a named version resource.
    pub fn version(&self, name: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint().child(format!("versions/{}", name.as_ref())))
    }
}

impl UtilityNetworkService {
    /// Returns the utility network trace operation.
    pub fn trace(&self) -> ServiceOperation {
        ServiceOperation::new(self.endpoint().clone(), "trace")
    }

    /// Returns utility-network topology operations.
    pub fn topology(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("topology"))
    }
}

impl ValidationService {
    /// Returns the validation evaluate operation.
    pub fn evaluate(&self) -> ServiceOperation {
        ServiceOperation::new(self.endpoint().clone(), "evaluate")
    }

    /// Returns the validation error resource.
    pub fn errors(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("errors"))
    }
}

impl ParcelFabricService {
    /// Returns parcel fabric records.
    pub fn records(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("records"))
    }

    /// Returns parcel fabric build operations.
    pub fn build(&self) -> ServiceOperation {
        ServiceOperation::new(self.endpoint().clone(), "build")
    }
}

impl GraphQueryRequest {
    opt_setters!(bindings => bindings : Value);
    plain_setters!(include_provenance => include_provenance : bool);
}

impl GraphSearchRequest {
    opt_setters!(max_results => max_results : u32);
    plain_setters!(
        search_query => search_query : String,
        category => category : GraphSearchCategory,
        include_provenance => include_provenance : bool
    );
}
