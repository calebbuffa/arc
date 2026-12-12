//! ArcGIS FeatureService discovery, query, edit, and administration APIs.

use std::future::Future;
use std::marker::PhantomData;

use serde::Deserialize;
use serde_json::{Map, Value};

use super::FeatureSet;
use crate::map::LayerSummary;
use crate::service::{
    Page, Paged, extra_field, opt_setters, opt_string_setters, plain_setters, require_non_empty,
    require_text,
};
use crate::{
    ArcGis, Error, MultipartBody, OperationResult, RestEndpoint, ServiceResource, job::json_fields,
};

use super::admin::{FeatureLayerAnalysis, FeatureServiceAdmin, FeatureServiceReplicas};

/// Client for explicit, paged ArcGIS FeatureService queries.
#[derive(Clone)]
pub struct FeatureService {
    client: ArcGis,
    base_url: String,
}

/// FeatureService layer query parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct QueryRequest {
    pub where_clause: String,
    pub out_fields: Vec<String>,
    pub result_offset: Option<u64>,
    pub result_record_count: Option<u64>,
    /// Whether queried features include geometries. Defaults to `true`.
    pub return_geometry: bool,
    /// Additional documented query parameters, preserved without narrowing
    /// ArcGIS's version-specific query surface.
    pub extra: Map<String, Value>,
}

impl QueryRequest {
    /// Starts a layer query with ArcGIS's usual geometry-returning behavior.
    ///
    /// # Errors
    /// Rejects an empty where clause or an empty field list.
    pub fn new(where_clause: impl Into<String>, out_fields: Vec<String>) -> Result<Self, Error> {
        let where_clause = where_clause.into();
        require_text(&where_clause, "query where clause must not be empty")?;
        require_non_empty(&out_fields, "query out_fields must not be empty")?;
        Ok(Self {
            where_clause,
            out_fields,
            result_offset: None,
            result_record_count: None,
            return_geometry: true,
            extra: Map::new(),
        })
    }

    extra_field!();
}

/// A FeatureService layer and its layer-scoped operations.
#[derive(Clone)]
pub struct FeatureLayer {
    pub(super) endpoint: RestEndpoint,
}

/// A reusable FeatureService query that owns pagination semantics.
///
/// `A` is the per-feature attributes type: `Map<String, Value>` by default,
/// or your own `Deserialize` struct via [`FeatureLayer::query_as`].
#[derive(Clone)]
pub struct FeatureQuery<A = Map<String, Value>> {
    layer: FeatureLayer,
    request: QueryRequest,
    _attributes: PhantomData<fn() -> A>,
}

/// Attachment operations scoped to one FeatureService layer.
#[derive(Clone)]
pub struct AttachmentManager {
    endpoint: RestEndpoint,
}

/// A reusable attachment query that owns pagination behavior.
#[derive(Clone)]
pub struct AttachmentQuery {
    manager: AttachmentManager,
    parameters: Map<String, Value>,
}

/// FeatureService layer and table discovery resources.
#[derive(Clone)]
pub struct FeatureCollections {
    endpoint: RestEndpoint,
}

/// A single FeatureService edit batch.
///
/// Feature and geometry values are native ArcGIS JSON objects. `extra` permits
/// documented service-specific options such as `gdbVersion`, `datumTransformation`,
/// or `async` without making arcrst's model version-dependent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ApplyEditsRequest {
    pub adds: Vec<Value>,
    pub updates: Vec<Value>,
    pub deletes: Vec<String>,
    pub use_global_ids: bool,
    pub rollback_on_failure: Option<bool>,
    pub extra: Map<String, Value>,
}

impl ApplyEditsRequest {
    extra_field!();
}

impl FeatureService {
    pub fn new(client: ArcGis, base_url: impl AsRef<str>) -> Self {
        Self {
            client,
            base_url: ArcGis::service_url(base_url.as_ref()),
        }
    }

    /// Returns a generic handle for FeatureService and layer-specific operations.
    ///
    /// Use this for version- or deployment-specific REST operations that do
    /// not yet have a typed request builder.
    pub fn endpoint(&self) -> RestEndpoint {
        RestEndpoint::new(self.client.clone(), &self.base_url)
    }

    /// Returns the client responsible for this layer's queries, edits, and
    /// attachments.
    pub fn layer(&self, layer_id: u32) -> FeatureLayer {
        FeatureLayer {
            endpoint: RestEndpoint::new(
                self.client.clone(),
                format!("{}/{layer_id}", self.base_url),
            ),
        }
    }

    /// Returns the service's layer and table discovery manager.
    pub fn collections(&self) -> FeatureCollections {
        FeatureCollections {
            endpoint: self.endpoint(),
        }
    }

    /// Returns the service's layer discovery resource.
    pub fn layers(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("layers"))
    }

    /// Returns the service's table discovery resource.
    pub fn tables(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("tables"))
    }

    /// Returns replica discovery and lifecycle operations.
    pub fn replicas(&self) -> FeatureServiceReplicas {
        FeatureServiceReplicas::new(self.endpoint())
    }

    /// Returns service-definition and webhook management operations.
    pub fn admin(&self) -> FeatureServiceAdmin {
        FeatureServiceAdmin::new(self.endpoint())
    }

    /// Creates an offline replica from the FeatureService service root.
    ///
    /// Documented `createReplica` parameters: `layers`, `layerQueries`,
    /// `geometry`, `where`, `replicaName`, `targetSR`, `returnAttachments`,
    /// `async`, `wait`, plus version-specific extras.
    pub fn create_replica<T: serde::de::DeserializeOwned>(
        &self,
        request: &CreateReplicaRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint()
            .post_form_json("createReplica", &json_fields(&request.fields()))
    }

    /// Synchronizes an existing offline FeatureService replica.
    ///
    /// Documented `synchronizeReplica` parameters: `replicaID`,
    /// `replicaServerGen`, `edits`, `returnIds`, `async`, plus
    /// version-specific extras.
    pub fn synchronize_replica<T: serde::de::DeserializeOwned>(
        &self,
        request: &SynchronizeReplicaRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint()
            .post_form_json("synchronizeReplica", &json_fields(&request.fields()))
    }
}

impl FeatureCollections {
    /// Returns the FeatureService endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists service layers.
    pub fn layers(&self) -> impl Future<Output = Result<Vec<LayerSummary>, Error>> + Send {
        self.endpoint.get_json("layers", &[])
    }

    /// Lists service tables.
    pub fn tables(&self) -> impl Future<Output = Result<Vec<LayerSummary>, Error>> + Send {
        self.endpoint.get_json("tables", &[])
    }

    /// Returns one layer resource.
    pub fn layer(&self, id: u32) -> FeatureLayer {
        FeatureLayer {
            endpoint: self.endpoint.child(id.to_string()),
        }
    }

    /// Returns one table resource.
    pub fn table(&self, id: u32) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id.to_string()))
    }
}

impl FeatureLayer {
    /// Retrieves layer metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns an explicit endpoint rooted at this layer.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Creates a query handle with raw attribute maps. Its [`Paged::page`]
    /// and [`Paged::collect`] operations share the same request definition.
    /// For your own attribute struct, use [`FeatureLayer::query_as`].
    pub fn query(&self, request: QueryRequest) -> Paged<FeatureQuery> {
        self.query_as::<Map<String, Value>>(request)
    }

    /// Creates a query handle whose features deserialize attributes into `A`.
    pub fn query_as<A>(&self, request: QueryRequest) -> Paged<FeatureQuery<A>>
    where
        A: serde::de::DeserializeOwned + Clone,
    {
        Paged::new(
            FeatureQuery {
                layer: self.clone(),
                request,
                _attributes: PhantomData,
            },
            1_000,
        )
    }

    /// Returns this layer's attachment manager.
    pub fn attachments(&self) -> AttachmentManager {
        AttachmentManager {
            endpoint: self.endpoint.clone(),
        }
    }

    /// Returns related-record, top-feature, bin, SQL, and renderer operations.
    pub fn analysis(&self) -> FeatureLayerAnalysis {
        FeatureLayerAnalysis::new(self.endpoint.clone())
    }

    /// Retrieves object IDs without transferring full feature records.
    pub fn object_ids(
        &self,
        where_clause: impl Into<String>,
    ) -> impl Future<Output = Result<ObjectIdsResponse, Error>> + Send {
        let fields = vec![
            ("where".to_owned(), where_clause.into()),
            ("returnIdsOnly".to_owned(), "true".to_owned()),
        ];
        self.endpoint.get_json("query", &fields)
    }

    /// Applies additions, updates, and deletions to this layer.
    ///
    /// # Errors
    /// Rejects edit batches with no adds, updates, or deletes.
    pub fn apply_edits(
        &self,
        request: &ApplyEditsRequest,
    ) -> impl Future<Output = Result<ApplyEditsResponse, Error>> + Send {
        let prepared = if request.adds.is_empty()
            && request.updates.is_empty()
            && request.deletes.is_empty()
        {
            Err(Error::InvalidRequest("edit batch contains no edits"))
        } else {
            let mut fields = json_fields(&request.extra);
            if !request.adds.is_empty() {
                fields.push((
                    "adds".to_owned(),
                    Value::Array(request.adds.clone()).to_string(),
                ));
            }
            if !request.updates.is_empty() {
                fields.push((
                    "updates".to_owned(),
                    Value::Array(request.updates.clone()).to_string(),
                ));
            }
            if !request.deletes.is_empty() {
                fields.push(("deletes".to_owned(), request.deletes.join(",")));
            }
            if request.use_global_ids {
                fields.push(("useGlobalIds".to_owned(), "true".to_owned()));
            }
            if let Some(rollback_on_failure) = request.rollback_on_failure {
                fields.push((
                    "rollbackOnFailure".to_owned(),
                    rollback_on_failure.to_string(),
                ));
            }
            Ok(fields)
        };
        let endpoint = self.endpoint.clone();
        async move {
            let fields = prepared?;
            endpoint.post_form_json("applyEdits", &fields).await
        }
    }

    /// Deletes features identified by object or global IDs.
    pub fn delete_features(
        &self,
        ids: &[String],
    ) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_form_json("deleteFeatures", &[("objectIds".to_owned(), ids.join(","))])
    }

    /// Removes every feature in this layer when its service enables truncation.
    pub fn truncate(
        &self,
        attachment_only: bool,
    ) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        let fields = if attachment_only {
            vec![("attachmentOnly".to_owned(), "true".to_owned())]
        } else {
            Vec::new()
        };
        self.endpoint.post_form_json("truncate", &fields)
    }

    /// Starts an append operation for this layer.
    ///
    /// Documented `append` parameters: `itemId`, `uploadId`,
    /// `sourceTableName`, `fieldMappings`, `upsert`, `upsertMatchingField`,
    /// `appendFields`, plus version-specific extras.
    pub fn append<T: serde::de::DeserializeOwned>(
        &self,
        request: &AppendRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        let prepared = if request.item_id.is_none() && request.upload_id.is_none() {
            Err(Error::InvalidRequest(
                "append requires an item_id or upload_id source",
            ))
        } else {
            Ok(request.fields())
        };
        let endpoint = self.endpoint().clone();
        async move {
            let fields = prepared?;
            endpoint
                .post_form_json("append", &json_fields(&fields))
                .await
        }
    }
}

impl<A> crate::service::Pager for FeatureQuery<A>
where
    A: serde::de::DeserializeOwned + Clone,
{
    type Page = FeatureSet<A>;

    async fn fetch_page(&self) -> Result<FeatureSet<A>, Error> {
        let mut fields = vec![
            ("where".to_owned(), self.request.where_clause.clone()),
            ("outFields".to_owned(), self.request.out_fields.join(",")),
            (
                "returnGeometry".to_owned(),
                self.request.return_geometry.to_string(),
            ),
        ];
        if let Some(offset) = self.request.result_offset {
            fields.push(("resultOffset".to_owned(), offset.to_string()));
        }
        if let Some(count) = self.request.result_record_count {
            fields.push(("resultRecordCount".to_owned(), count.to_string()));
        }
        fields.extend(json_fields(&self.request.extra));
        self.layer.endpoint.get_json("query", &fields).await
    }

    fn next_page(&self, page: &FeatureSet<A>) -> Option<Self> {
        if !page.exceeded() {
            return None;
        }
        let feature_count = page.features.len();
        if feature_count == 0 {
            return None;
        }
        let mut request = self.request.clone();
        request.result_offset =
            Some(self.request.result_offset.unwrap_or(0) + feature_count as u64);
        Some(Self {
            layer: self.layer.clone(),
            request,
            _attributes: PhantomData,
        })
    }
}

impl AttachmentManager {
    /// Creates an attachment query handle. The returned handle owns the
    /// service's pagination and transfer-limit conventions.
    pub fn query(&self, filter: AttachmentFilter) -> Paged<AttachmentQuery> {
        let max_pages = filter.result_record_count.map_or(1_000, |_| 1_000);
        Paged::new(
            AttachmentQuery {
                manager: self.clone(),
                parameters: filter.fields(),
            },
            max_pages,
        )
    }

    /// Adds an attachment with ArcGIS's multipart operation.
    pub fn add(
        &self,
        object_id: &str,
        body: MultipartBody,
    ) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_multipart_json(&format!("{object_id}/addAttachment"), body)
    }

    /// Downloads one attachment without copying or interpreting its bytes.
    pub fn get(
        &self,
        object_id: &str,
        attachment_id: u64,
    ) -> impl Future<Output = Result<crate::HttpResponse, Error>> + Send {
        self.endpoint
            .get_binary(&format!("{object_id}/attachments/{attachment_id}"))
    }

    /// Replaces one attachment with ArcGIS's multipart operation.
    pub fn update(
        &self,
        object_id: &str,
        body: MultipartBody,
    ) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_multipart_json(&format!("{object_id}/updateAttachment"), body)
    }

    /// Removes one attachment.
    pub fn delete(
        &self,
        object_id: &str,
        attachment_id: u64,
    ) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint.post_form_json(
            &format!("{object_id}/deleteAttachment"),
            &[("attachmentId".to_owned(), attachment_id.to_string())],
        )
    }
}

impl crate::service::Pager for AttachmentQuery {
    type Page = AttachmentGroups;

    async fn fetch_page(&self) -> Result<AttachmentGroups, Error> {
        self.manager
            .endpoint
            .get_json("queryAttachments", &json_fields(&self.parameters))
            .await
    }

    fn next_page(&self, page: &AttachmentGroups) -> Option<Self> {
        if !page.exceeded() {
            return None;
        }
        if page.groups.is_empty() {
            return None;
        }
        let next_offset = page.next_record_id.unwrap_or_else(|| {
            self.parameters
                .get("resultOffset")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                + page.groups.len() as u64
        });
        let mut parameters = self.parameters.clone();
        parameters.insert("resultOffset".to_owned(), Value::from(next_offset));
        Some(Self {
            manager: self.manager.clone(),
            parameters,
        })
    }
}

/// Typed response for the layer `queryAttachments` operation.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentGroups {
    /// One group of attachments per queried parent feature.
    #[serde(default, rename = "attachmentGroups")]
    pub groups: Vec<AttachmentGroup>,
    /// Whether the service reported more pages.
    pub exceeded_transfer_limit: Option<bool>,
    /// Record ID to resume from on the next page.
    pub next_record_id: Option<u64>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl crate::service::Page for AttachmentGroups {
    fn exceeded(&self) -> bool {
        self.exceeded_transfer_limit.unwrap_or(false)
    }

    fn merge(&mut self, page: Self) {
        self.groups.extend(page.groups);
        self.exceeded_transfer_limit = page.exceeded_transfer_limit;
        self.next_record_id = page.next_record_id;
    }
}

/// The attachments of one parent feature.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentGroup {
    /// The parent feature's object ID.
    pub parent_object_id: Option<u64>,
    /// The parent feature's global ID.
    pub parent_global_id: Option<String>,
    /// The parent's attachment metadata records.
    #[serde(default, rename = "attachmentInfos")]
    pub infos: Vec<AttachmentInfo>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Metadata for one stored attachment.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentInfo {
    pub id: Option<u64>,
    pub name: Option<String>,
    pub content_type: Option<String>,
    pub size: Option<u64>,
    pub hash: Option<String>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Input for the FeatureService `createReplica` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct CreateReplicaRequest {
    /// Layer IDs to include in the replica.
    pub layers: Vec<u32>,
    /// Per-layer query definitions, as ArcGIS layer-queries JSON.
    pub layer_queries: Option<Value>,
    /// Spatial filter, as ArcGIS geometry JSON.
    pub geometry: Option<Value>,
    /// SQL where-clause filter.
    pub where_clause: Option<String>,
    /// Replica name for registration.
    pub replica_name: Option<String>,
    /// WKID for returned geometries.
    pub target_srid: Option<u32>,
    /// Includes attachments in the replica.
    pub return_attachments: bool,
    /// Runs the export asynchronously.
    pub asynchronous: bool,
    /// Waits for completion before responding.
    pub wait: bool,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl CreateReplicaRequest {
    /// Starts a replica covering the given layers.
    pub fn new(layers: Vec<u32>) -> Result<Self, Error> {
        require_non_empty(&layers, "createReplica requires at least one layer ID")?;
        Ok(Self {
            layers,
            layer_queries: None,
            geometry: None,
            where_clause: None,
            replica_name: None,
            target_srid: None,
            return_attachments: false,
            asynchronous: false,
            wait: false,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        if !self.layers.is_empty() {
            fields.insert(
                "layers".to_owned(),
                Value::String(
                    self.layers
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(","),
                ),
            );
        }
        if let Some(queries) = self.layer_queries.clone() {
            fields.insert("layerQueries".to_owned(), queries);
        }
        if let Some(geometry) = self.geometry.clone() {
            fields.insert("geometry".to_owned(), geometry);
        }
        if let Some(where_clause) = self.where_clause.clone() {
            fields.insert("where".to_owned(), Value::String(where_clause));
        }
        if let Some(name) = self.replica_name.clone() {
            fields.insert("replicaName".to_owned(), Value::String(name));
        }
        if let Some(srid) = self.target_srid {
            fields.insert("targetSR".to_owned(), Value::from(srid));
        }
        fields.insert(
            "returnAttachments".to_owned(),
            Value::from(self.return_attachments),
        );
        fields.insert("async".to_owned(), Value::from(self.asynchronous));
        fields.insert("wait".to_owned(), Value::from(self.wait));
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Input for the FeatureService `synchronizeReplica` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct SynchronizeReplicaRequest {
    /// Server-assigned replica ID.
    pub replica_id: String,
    /// Generation number returned by the last sync.
    pub replica_server_gen: Option<u32>,
    /// Client edits to apply, as ArcGIS edits JSON.
    pub edits: Option<Value>,
    /// Returns feature IDs instead of full records.
    pub return_ids: bool,
    /// Runs the sync asynchronously.
    pub asynchronous: bool,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl SynchronizeReplicaRequest {
    /// Starts a synchronization for one replica.
    pub fn new(replica_id: impl Into<String>) -> Result<Self, Error> {
        let replica_id = replica_id.into();
        require_text(&replica_id, "synchronizeReplica requires a replica ID")?;
        Ok(Self {
            replica_id,
            replica_server_gen: None,
            edits: None,
            return_ids: false,
            asynchronous: false,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert(
            "replicaID".to_owned(),
            Value::String(self.replica_id.clone()),
        );
        if let Some(generation) = self.replica_server_gen {
            fields.insert("replicaServerGen".to_owned(), Value::from(generation));
        }
        if let Some(edits) = self.edits.clone() {
            fields.insert("edits".to_owned(), edits);
        }
        fields.insert("returnIds".to_owned(), Value::from(self.return_ids));
        fields.insert("async".to_owned(), Value::from(self.asynchronous));
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Input for the FeatureLayer `append` operation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppendRequest {
    /// Portal item ID of the source file or package.
    pub item_id: Option<String>,
    /// Upload ID of a previously uploaded source.
    pub upload_id: Option<String>,
    /// Source table name within the source dataset.
    pub source_table_name: Option<String>,
    /// Field mappings, as ArcGIS field-mappings JSON.
    pub field_mappings: Option<Value>,
    /// Upserts matching records instead of only appending.
    pub upsert: bool,
    /// Field used to match records during upsert.
    pub upsert_matching_field: Option<String>,
    /// Comma-separated fields included in the append.
    pub append_fields: Option<String>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl AppendRequest {
    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        if let Some(item_id) = self.item_id.clone() {
            fields.insert("itemId".to_owned(), Value::String(item_id));
        }
        if let Some(upload_id) = self.upload_id.clone() {
            fields.insert("uploadId".to_owned(), Value::String(upload_id));
        }
        if let Some(table) = self.source_table_name.clone() {
            fields.insert("sourceTableName".to_owned(), Value::String(table));
        }
        if let Some(mappings) = self.field_mappings.clone() {
            fields.insert("fieldMappings".to_owned(), mappings);
        }
        fields.insert("upsert".to_owned(), Value::from(self.upsert));
        if let Some(matching) = self.upsert_matching_field.clone() {
            fields.insert("upsertMatchingField".to_owned(), Value::String(matching));
        }
        if let Some(append_fields) = self.append_fields.clone() {
            fields.insert("appendFields".to_owned(), Value::String(append_fields));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

impl CreateReplicaRequest {
    opt_string_setters!(where_clause => where_clause, replica_name => replica_name);
    opt_setters!(
        layer_queries => layer_queries : Value,
        geometry => geometry : Value,
        target_srid => target_srid : u32
    );
    plain_setters!(
        return_attachments => return_attachments : bool,
        asynchronous => asynchronous : bool,
        wait => wait : bool
    );
}

impl SynchronizeReplicaRequest {
    opt_setters!(
        replica_server_gen => replica_server_gen : u32,
        edits => edits : Value
    );
    plain_setters!(
        return_ids => return_ids : bool,
        asynchronous => asynchronous : bool
    );
}

impl AppendRequest {
    opt_string_setters!(
        item_id => item_id,
        upload_id => upload_id,
        source_table_name => source_table_name,
        upsert_matching_field => upsert_matching_field,
        append_fields => append_fields
    );
    opt_setters!(field_mappings => field_mappings : Value);
    plain_setters!(upsert => upsert : bool);
}

/// Documented filters for the layer `queryAttachments` operation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AttachmentFilter {
    /// Parent feature object IDs to list attachments for.
    pub object_ids: Vec<u64>,
    /// Parent feature global IDs to list attachments for.
    pub global_ids: Vec<String>,
    /// SQL filter applied to parent features.
    pub definition_expression: Option<String>,
    /// Offset into the attachment result set.
    pub result_offset: Option<u64>,
    /// Maximum attachments per page.
    pub result_record_count: Option<u64>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl AttachmentFilter {
    /// Creates an empty filter (all attachments).
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the parent feature object IDs to list attachments for.
    pub fn object_ids(mut self, ids: Vec<u64>) -> Self {
        self.object_ids = ids;
        self
    }

    /// Sets the parent feature global IDs to list attachments for.
    pub fn global_ids(mut self, ids: Vec<String>) -> Self {
        self.global_ids = ids;
        self
    }

    /// Sets the SQL filter applied to parent features.
    pub fn definition_expression(mut self, expression: impl Into<String>) -> Self {
        self.definition_expression = Some(expression.into());
        self
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        if !self.object_ids.is_empty() {
            fields.insert(
                "objectIds".to_owned(),
                Value::String(
                    self.object_ids
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(","),
                ),
            );
        }
        if !self.global_ids.is_empty() {
            fields.insert(
                "globalIds".to_owned(),
                Value::String(self.global_ids.join(",")),
            );
        }
        if let Some(expression) = self.definition_expression.clone() {
            fields.insert("definitionExpression".to_owned(), Value::String(expression));
        }
        if let Some(offset) = self.result_offset {
            fields.insert("resultOffset".to_owned(), Value::from(offset));
        }
        if let Some(count) = self.result_record_count {
            fields.insert("resultRecordCount".to_owned(), Value::from(count));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Typed `returnIdsOnly=true` layer-query response.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ObjectIdsResponse {
    /// The layer's object-ID field name.
    #[serde(rename = "objectIdFieldName")]
    pub object_id_field: Option<String>,
    /// Matching object IDs.
    #[serde(default)]
    pub object_ids: Vec<u64>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One feature edit outcome from `applyEdits`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct EditResult {
    /// Object ID of the edited feature.
    #[serde(rename = "objectId")]
    pub object_id: Option<f64>,
    /// Whether the edit applied.
    pub success: Option<bool>,
    /// Global ID of the edited feature, when the layer uses global IDs.
    #[serde(rename = "globalId")]
    pub global_id: Option<String>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Typed `applyEdits` response.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ApplyEditsResponse {
    /// Outcomes for each submitted addition.
    #[serde(rename = "addResults", default)]
    pub add_results: Vec<EditResult>,
    /// Outcomes for each submitted update.
    #[serde(rename = "updateResults", default)]
    pub update_results: Vec<EditResult>,
    /// Outcomes for each submitted deletion.
    #[serde(rename = "deleteResults", default)]
    pub delete_results: Vec<EditResult>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[cfg(test)]
mod response_tests {
    use super::*;

    #[test]
    fn object_ids_response_deserializes() {
        let response: ObjectIdsResponse = serde_json::from_value(serde_json::json!({
            "objectIdFieldName": "OBJECTID",
            "objectIds": [1, 2, 3],
        }))
        .unwrap();
        assert_eq!(response.object_id_field.as_deref(), Some("OBJECTID"));
        assert_eq!(response.object_ids, vec![1, 2, 3]);
    }

    #[test]
    fn apply_edits_response_deserializes_all_results() {
        let response: ApplyEditsResponse = serde_json::from_value(serde_json::json!({
            "addResults": [{"objectId": 1, "success": true, "globalId": "{g1}"}],
            "updateResults": [{"objectId": 2, "success": false}],
            "deleteResults": [],
        }))
        .unwrap();
        assert_eq!(response.add_results.len(), 1);
        assert_eq!(response.add_results[0].object_id, Some(1.0));
        assert_eq!(response.add_results[0].success, Some(true));
        assert_eq!(response.add_results[0].global_id.as_deref(), Some("{g1}"));
        assert_eq!(response.update_results.len(), 1);
        assert_eq!(response.update_results[0].success, Some(false));
        assert!(response.delete_results.is_empty());
    }

    #[test]
    fn layer_summaries_deserialize_losslessly() {
        let layers: Vec<LayerSummary> = serde_json::from_value(serde_json::json!([
            {"id": 0, "name": "Streets", "type": "Feature Layer", "parentLayerId": -1},
        ]))
        .unwrap();
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].id, 0);
        assert_eq!(layers[0].name, "Streets");
        // extra field preserved, not dropped
        assert_eq!(layers[0].extra["parentLayerId"], -1);
    }
}
