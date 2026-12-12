//! FeatureService management, replica, and advanced layer-operation resources.

use std::future::Future;

use serde::Deserialize;

use serde_json::{Map, Value};

use super::{Feature, FeatureSet, SqlFormat};
use crate::{
    Error, OperationResult, RestEndpoint, ServiceResource,
    job::json_fields,
    service::{
        extra_field, opt_setters, opt_string_setters, plain_setters, require_non_empty,
        require_object, require_text,
    },
};

/// Feature service definition, upload, and webhook management operations.
#[derive(Clone)]
pub struct FeatureServiceAdmin {
    endpoint: RestEndpoint,
}

/// Feature service webhook collection and item operations.
#[derive(Clone)]
pub struct FeatureWebhooks {
    endpoint: RestEndpoint,
}

/// Feature service replica discovery and lifecycle operations.
#[derive(Clone)]
pub struct FeatureServiceReplicas {
    endpoint: RestEndpoint,
}

/// Advanced operations scoped to one FeatureService layer or table.
#[derive(Clone)]
pub struct FeatureLayerAnalysis {
    endpoint: RestEndpoint,
}

impl FeatureServiceAdmin {
    pub(super) fn new(endpoint: RestEndpoint) -> Self {
        Self { endpoint }
    }

    /// Adds fields, indexes, or service definition fragments.
    pub fn add_to_definition(
        &self,
        definition: Value,
    ) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint.post_form_json(
            "addToDefinition",
            &[("addToDefinition".to_owned(), definition.to_string())],
        )
    }

    /// Updates service definition fragments.
    pub fn update_definition(
        &self,
        definition: Value,
    ) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint.post_form_json(
            "updateDefinition",
            &[("updateDefinition".to_owned(), definition.to_string())],
        )
    }

    /// Deletes fields, indexes, or service definition fragments.
    pub fn delete_from_definition(
        &self,
        definition: Value,
    ) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint.post_form_json(
            "deleteFromDefinition",
            &[("deleteFromDefinition".to_owned(), definition.to_string())],
        )
    }

    /// Refreshes service metadata and caches.
    pub fn refresh(&self) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint.post_form_json("refresh", &[])
    }

    /// Returns the service webhook collection.
    pub fn webhooks(&self) -> FeatureWebhooks {
        FeatureWebhooks {
            endpoint: self.endpoint.child("webhooks"),
        }
    }
}

impl FeatureWebhooks {
    /// Returns the webhook collection endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Lists configured webhooks.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Retrieves one webhook.
    pub fn webhook(&self, id: impl AsRef<str>) -> ServiceResource {
        ServiceResource::new(self.endpoint.child(id))
    }
}

impl FeatureServiceReplicas {
    pub(super) fn new(endpoint: RestEndpoint) -> Self {
        Self { endpoint }
    }

    /// Lists service replicas.
    pub fn list<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("replicas", &[])
    }

    /// Retrieves one replica's metadata.
    pub fn get<T: serde::de::DeserializeOwned>(
        &self,
        id: impl AsRef<str>,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint
            .get_json(&format!("replicas/{}", id.as_ref()), &[])
    }

    /// Unregisters an offline replica.
    pub fn unregister(
        &self,
        id: impl Into<String>,
    ) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint
            .post_form_json("unregisterReplica", &[("replicaID".to_owned(), id.into())])
    }
}

impl FeatureLayerAnalysis {
    pub(super) fn new(endpoint: RestEndpoint) -> Self {
        Self { endpoint }
    }

    /// Runs a related-record query.
    ///
    /// `A` is the per-feature attributes type: `Map<String, Value>` by
    /// default, or your own `Deserialize` struct matching the layer schema.
    pub fn related_records<A>(
        &self,
        request: &RelatedRecordsRequest,
    ) -> impl Future<Output = Result<RelatedRecordsResponse<A>, Error>> + Send
    where
        A: serde::de::DeserializeOwned,
    {
        self.run("queryRelatedRecords", request.fields())
    }

    /// Runs a top-features query.
    ///
    /// `A` is the per-feature attributes type: `Map<String, Value>` by
    /// default, or your own `Deserialize` struct matching the layer schema.
    pub fn top_features<A>(
        &self,
        request: &TopFeaturesRequest,
    ) -> impl Future<Output = Result<FeatureSet<A>, Error>> + Send
    where
        A: serde::de::DeserializeOwned,
    {
        self.run("queryTopFeatures", request.fields())
    }

    /// Runs a date-bin or range-bin query.
    ///
    /// `A` is the per-feature attributes type: `Map<String, Value>` by
    /// default, or your own `Deserialize` struct matching the layer schema.
    pub fn bins<A>(
        &self,
        request: &BinsRequest,
    ) -> impl Future<Output = Result<FeatureSet<A>, Error>> + Send
    where
        A: serde::de::DeserializeOwned,
    {
        self.run("queryBins", request.fields())
    }

    /// Validates a SQL expression against the layer.
    pub fn validate_sql(
        &self,
        request: &ValidateSqlRequest,
    ) -> impl Future<Output = Result<ValidateSqlResponse, Error>> + Send {
        self.run("validateSQL", request.fields())
    }

    /// Calculates field values server-side.
    pub fn calculate(
        &self,
        request: &CalculateRequest,
    ) -> impl Future<Output = Result<CalculateResponse, Error>> + Send {
        self.run("calculate", request.fields())
    }

    /// Returns field-group metadata.
    pub fn field_groups<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("fieldGroups", &[])
    }

    /// Returns contingent-value metadata.
    pub fn contingent_values<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("contingentValues", &[])
    }

    fn run<T: serde::de::DeserializeOwned>(
        &self,
        operation: &str,
        fields: Map<String, Value>,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint
            .post_form_json(operation, &json_fields(&fields))
    }
}

/// Input for the layer `queryRelatedRecords` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct RelatedRecordsRequest {
    /// Object IDs of the parent features.
    pub object_ids: Vec<String>,
    /// Relationship ID defined on the layer.
    pub relationship_id: u32,
    /// Comma-separated related-record fields to return.
    pub out_fields: Option<String>,
    /// SQL filter applied to related records.
    pub definition_expression: Option<String>,
    /// Includes related-record geometry.
    pub return_geometry: bool,
    /// Offset into the related-record result set.
    pub result_offset: Option<u64>,
    /// Maximum related records per parent feature.
    pub result_record_count: Option<u64>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl RelatedRecordsRequest {
    /// Starts a related-records query for one relationship.
    pub fn new(object_ids: Vec<String>, relationship_id: u32) -> Result<Self, Error> {
        require_non_empty(
            &object_ids,
            "related-records query requires parent object IDs",
        )?;
        Ok(Self {
            object_ids,
            relationship_id,
            out_fields: None,
            definition_expression: None,
            return_geometry: true,
            result_offset: None,
            result_record_count: None,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert(
            "objectIds".to_owned(),
            Value::String(self.object_ids.join(",")),
        );
        fields.insert(
            "relationshipId".to_owned(),
            Value::from(self.relationship_id),
        );
        if let Some(out_fields) = self.out_fields.clone() {
            fields.insert("outFields".to_owned(), Value::String(out_fields));
        }
        if let Some(expression) = self.definition_expression.clone() {
            fields.insert("definitionExpression".to_owned(), Value::String(expression));
        }
        fields.insert(
            "returnGeometry".to_owned(),
            Value::from(self.return_geometry),
        );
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

/// Input for the layer `queryTopFeatures` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct TopFeaturesRequest {
    /// Number of top features to return.
    pub count: u32,
    /// Fields to group and order by.
    pub top_filter: TopFilter,
    /// Comma-separated fields to return.
    pub out_fields: Option<String>,
    /// SQL filter applied before ranking.
    pub where_clause: Option<String>,
    /// Includes feature geometry.
    pub return_geometry: bool,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl TopFeaturesRequest {
    /// Starts a top-features query with one documented `topFilter` value.
    pub fn new(count: u32, top_filter: TopFilter) -> Result<Self, Error> {
        if count == 0 {
            return Err(Error::InvalidRequest(
                "top-features query count must be greater than zero",
            ));
        }
        Ok(Self {
            count,
            top_filter,
            out_fields: None,
            where_clause: None,
            return_geometry: true,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("topCount".to_owned(), Value::from(self.count));
        fields.insert("topFilter".to_owned(), self.top_filter.to_value());
        if let Some(out_fields) = self.out_fields.clone() {
            fields.insert("outFields".to_owned(), Value::String(out_fields));
        }
        if let Some(where_clause) = self.where_clause.clone() {
            fields.insert("where".to_owned(), Value::String(where_clause));
        }
        fields.insert(
            "returnGeometry".to_owned(),
            Value::from(self.return_geometry),
        );
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Input for the layer `queryBins` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct BinsRequest {
    /// Bin definition, as documented bin-parameters JSON (type, bounds,
    /// fixed or auto interval).
    pub bins: Value,
    /// Comma-separated fields to aggregate.
    pub out_fields: Option<String>,
    /// SQL filter applied before binning.
    pub where_clause: Option<String>,
    /// Includes bin geometry.
    pub return_geometry: bool,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl BinsRequest {
    /// Starts a binned query with one documented bin-parameters value.
    pub fn new(bins: Value) -> Result<Self, Error> {
        require_object(
            &bins,
            "binned query bins must be an ArcGIS bin-parameters object",
        )?;
        Ok(Self {
            bins,
            out_fields: None,
            where_clause: None,
            return_geometry: true,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("bins".to_owned(), self.bins.clone());
        if let Some(out_fields) = self.out_fields.clone() {
            fields.insert("outFields".to_owned(), Value::String(out_fields));
        }
        if let Some(where_clause) = self.where_clause.clone() {
            fields.insert("where".to_owned(), Value::String(where_clause));
        }
        fields.insert(
            "returnGeometry".to_owned(),
            Value::from(self.return_geometry),
        );
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Input for the layer `validateSQL` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct ValidateSqlRequest {
    /// SQL expression to validate.
    pub sql: String,
    /// SQL dialect.
    pub sql_format: Option<SqlFormat>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl ValidateSqlRequest {
    /// Starts a SQL validation for one expression.
    pub fn new(sql: impl Into<String>) -> Result<Self, Error> {
        let sql = sql.into();
        require_text(&sql, "validateSQL requires a SQL expression")?;
        Ok(Self {
            sql,
            sql_format: None,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("sql".to_owned(), Value::String(self.sql.clone()));
        if let Some(format) = self.sql_format {
            fields.insert(
                "sqlFormat".to_owned(),
                Value::String(format.as_str().to_owned()),
            );
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Input for the layer `calculate` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct CalculateRequest {
    /// Field to update.
    pub field: String,
    /// SQL expression producing the new value.
    pub value: String,
    /// SQL filter selecting the features to update.
    pub where_clause: Option<String>,
    /// SQL dialect.
    pub sql_format: Option<SqlFormat>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl CalculateRequest {
    /// Starts a field calculation with one SQL expression.
    pub fn new(field: impl Into<String>, value: impl Into<String>) -> Result<Self, Error> {
        let field = field.into();
        require_text(&field, "calculate requires a field name")?;
        let value = value.into();
        require_text(&value, "calculate requires a field value expression")?;
        Ok(Self {
            field,
            value,
            where_clause: None,
            sql_format: None,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("field".to_owned(), Value::String(self.field.clone()));
        fields.insert("value".to_owned(), Value::String(self.value.clone()));
        if let Some(where_clause) = self.where_clause.clone() {
            fields.insert("where".to_owned(), Value::String(where_clause));
        }
        if let Some(format) = self.sql_format {
            fields.insert(
                "sqlFormat".to_owned(),
                Value::String(format.as_str().to_owned()),
            );
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

impl RelatedRecordsRequest {
    opt_string_setters!(out_fields => out_fields, definition_expression => definition_expression);
    plain_setters!(return_geometry => return_geometry : bool);
    opt_setters!(result_offset => result_offset : u64, result_record_count => result_record_count : u64);
}

impl TopFeaturesRequest {
    opt_string_setters!(out_fields => out_fields, where_clause => where_clause);
    plain_setters!(return_geometry => return_geometry : bool);
    plain_setters!(count => count : u32);
    plain_setters!(top_filter => top_filter : TopFilter);
}

impl BinsRequest {
    opt_string_setters!(out_fields => out_fields, where_clause => where_clause);
    plain_setters!(return_geometry => return_geometry : bool);
    plain_setters!(bins => bins : Value);
}

impl ValidateSqlRequest {}

impl CalculateRequest {
    opt_string_setters!(where_clause => where_clause);
    opt_setters!(sql_format => sql_format : SqlFormat);
}

/// Typed response for the layer `queryRelatedRecords` operation.
///
/// `A` is the per-feature attributes type: `Map<String, Value>` by default,
/// or your own `Deserialize` struct matching the layer schema.
#[derive(Clone, Debug, Deserialize)]
pub struct RelatedRecordsResponse<A = Map<String, Value>> {
    /// One group per queried parent feature.
    #[serde(rename = "relatedRecordGroups")]
    pub groups: Vec<RelatedRecordGroup<A>>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The related records of one parent feature.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelatedRecordGroup<A = Map<String, Value>> {
    /// The parent feature's object ID.
    pub object_id: Option<String>,
    /// The parent feature, when the service returns it.
    pub parent_record: Option<Feature<A>>,
    /// The related records.
    #[serde(rename = "relatedRecords")]
    pub records: Vec<Feature<A>>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The documented `topFilter` for `queryTopFeatures`: how results are grouped
/// and ordered before the top N are taken.
#[derive(Clone, Debug, PartialEq)]
pub struct TopFilter {
    /// Fields the ranking is grouped by.
    pub group_by_fields: Vec<String>,
    /// Fields the ranking is ordered by, with optional `ASC`/`DESC`.
    pub order_by_fields: Vec<String>,
    /// Documented, version-specific fields.
    pub extra: Map<String, Value>,
}

impl TopFilter {
    /// Creates a top filter ranking within each group-by field set.
    pub fn new(group_by_fields: Vec<String>, order_by_fields: Vec<String>) -> Self {
        Self {
            group_by_fields,
            order_by_fields,
            extra: Map::new(),
        }
    }

    fn to_value(&self) -> Value {
        use serde_json::json;
        let mut value = json!({
            "groupByFields": self.group_by_fields.join(","),
            "orderByFields": self.order_by_fields.join(","),
        });
        for (key, field) in self.extra.clone() {
            value[key.as_str()] = field;
        }
        value
    }
}

/// Typed `validateSQL` response.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ValidateSqlResponse {
    /// Whether the submitted SQL is accepted by the backing store.
    #[serde(rename = "isValid")]
    pub is_valid: Option<bool>,
    /// Parse or semantic error details when the SQL is rejected.
    pub error: Option<Value>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Typed `calculate` response.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct CalculateResponse {
    /// Per-feature outcomes of the field calculation.
    #[serde(rename = "updateResults", default)]
    pub update_results: Vec<crate::feature::service::EditResult>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
