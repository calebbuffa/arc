//! ArcGIS GeoEnrichment service resources.

use std::future::Future;

use serde_json::{Map, Value};

use crate::{
    ArcGis, Error, RestEndpoint,
    job::json_fields,
    service::ServiceOperation,
    service::extra_field,
    service::{require_non_empty, require_text},
};

/// Handle for an ArcGIS GeoEnrichment REST endpoint.
#[derive(Clone)]
pub struct GeoEnrichmentService {
    endpoint: RestEndpoint,
}

/// GeoEnrichment operations scoped to one supported country.
#[derive(Clone)]
pub struct GeoEnrichmentCountry {
    endpoint: RestEndpoint,
}

impl GeoEnrichmentService {
    /// Creates a GeoEnrichment service handle.
    pub fn new(client: ArcGis, base_url: impl AsRef<str>) -> Self {
        Self {
            endpoint: RestEndpoint::new(client, base_url),
        }
    }

    /// Returns the service endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Retrieves root service metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Lists countries supported by this service.
    pub fn countries<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("Countries", &[])
    }

    /// Returns enrichment resources for one country.
    pub fn country(&self, country_id: impl AsRef<str>) -> GeoEnrichmentCountry {
        GeoEnrichmentCountry {
            endpoint: self
                .endpoint
                .child(format!("Countries/{}", country_id.as_ref())),
        }
    }

    /// Retrieves data collections for a country and hierarchy.
    pub fn data_collections<T: serde::de::DeserializeOwned>(
        &self,
        request: &DataCollectionsRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.run("DataCollections", request.fields())
    }

    /// Queries standard geographies.
    pub fn standard_geography<T: serde::de::DeserializeOwned>(
        &self,
        request: &StandardGeographyQueryRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.run("StandardGeographyQuery", request.fields())
    }

    /// Lists standard geography levels.
    pub fn standard_geography_levels<T: serde::de::DeserializeOwned>(
        &self,
        request: &StandardGeographyLevelsRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.run("StandardGeographyLevels", request.fields())
    }

    /// Finds available enrichment variables.
    pub fn variables<T: serde::de::DeserializeOwned>(
        &self,
        request: &GetVariablesRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.run("GetVariables/execute", request.fields())
    }

    /// Enriches study areas.
    pub fn enrich<T: serde::de::DeserializeOwned>(
        &self,
        request: &EnrichRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.run("Enrich", request.fields())
    }

    /// Lists report definitions.
    pub fn reports<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("Reports", &[])
    }

    /// Creates an enrichment report.
    pub fn create_report<T: serde::de::DeserializeOwned>(
        &self,
        request: &CreateReportRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.run("createReport", request.fields())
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

impl GeoEnrichmentCountry {
    /// Retrieves country metadata and available enrichment capabilities.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Retrieves country-scoped data collections.
    pub fn data_collections<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("DataCollections", &[])
    }

    /// Returns the country-scoped enrichment operation.
    pub fn enrich(&self) -> ServiceOperation {
        ServiceOperation::new(self.endpoint.clone(), "Enrich")
    }

    /// Returns the underlying endpoint for country-specific resources.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }
}

/// Input for the GeoEnrichment `DataCollections` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct DataCollectionsRequest {
    /// Country ID, such as `US`. Defaults to the service's world dataset.
    pub country_id: Option<String>,
    /// Data collection name, such as `KeyGlobalFacts`.
    pub data_collection: Option<String>,
    /// Hierarchy IDs to search.
    pub hierarchies: Vec<String>,
    /// Derived variable names to add.
    pub add_derivative_variables: Vec<String>,
    /// Suppresses null-value variables.
    pub suppress_nulls: bool,
    /// WKID for returned geometries.
    pub out_srid: Option<u32>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl DataCollectionsRequest {
    /// Starts a data-collections lookup.
    pub fn new() -> Self {
        Self {
            country_id: None,
            data_collection: None,
            hierarchies: Vec::new(),
            add_derivative_variables: Vec::new(),
            suppress_nulls: false,
            out_srid: None,
            extra: Map::new(),
        }
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        if let Some(country) = self.country_id.clone() {
            fields.insert("countryID".to_owned(), Value::String(country));
        }
        if let Some(collection) = self.data_collection.clone() {
            fields.insert("dataCollection".to_owned(), Value::String(collection));
        }
        if !self.hierarchies.is_empty() {
            fields.insert(
                "hierarchies".to_owned(),
                Value::String(self.hierarchies.join(",")),
            );
        }
        if !self.add_derivative_variables.is_empty() {
            fields.insert(
                "addDerivativeVariables".to_owned(),
                Value::String(self.add_derivative_variables.join(",")),
            );
        }
        if self.suppress_nulls {
            fields.insert("suppressNulls".to_owned(), Value::from(true));
        }
        if let Some(srid) = self.out_srid {
            fields.insert("outSR".to_owned(), Value::from(srid));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

impl Default for DataCollectionsRequest {
    fn default() -> Self {
        Self::new()
    }
}

/// Input for the GeoEnrichment `StandardGeographyQuery` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct StandardGeographyQueryRequest {
    /// Geography IDs to query.
    pub geography_ids: Vec<String>,
    /// Geography layer IDs to query.
    pub geography_layers: Vec<String>,
    /// Includes geography geometry in the response.
    pub return_geometry: bool,
    /// Includes sub-geography listings.
    pub return_sub_geography: bool,
    /// WKID for returned geometries.
    pub out_srid: Option<u32>,
    /// Geometry generalization level, from `0` (finest) upward.
    pub generalization_level: Option<u8>,
    /// Enables fuzzy matching on IDs.
    pub use_fuzzy_search: bool,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl StandardGeographyQueryRequest {
    /// Starts a standard-geography query for one or more geographies.
    pub fn new(geography_ids: Vec<String>) -> Result<Self, Error> {
        require_non_empty(
            &geography_ids,
            "standard geography query requires geography IDs",
        )?;
        Ok(Self {
            geography_ids,
            geography_layers: Vec::new(),
            return_geometry: false,
            return_sub_geography: false,
            out_srid: None,
            generalization_level: None,
            use_fuzzy_search: false,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        if !self.geography_ids.is_empty() {
            fields.insert(
                "geographyIDs".to_owned(),
                Value::String(self.geography_ids.join(",")),
            );
        }
        if !self.geography_layers.is_empty() {
            fields.insert(
                "geographyLayers".to_owned(),
                Value::String(self.geography_layers.join(",")),
            );
        }
        fields.insert(
            "returnGeometry".to_owned(),
            Value::from(self.return_geometry),
        );
        fields.insert(
            "returnSubGeography".to_owned(),
            Value::from(self.return_sub_geography),
        );
        if let Some(srid) = self.out_srid {
            fields.insert("outSR".to_owned(), Value::from(srid));
        }
        if let Some(level) = self.generalization_level {
            fields.insert("generalizationLevel".to_owned(), Value::from(level));
        }
        fields.insert(
            "useFuzzySearch".to_owned(),
            Value::from(self.use_fuzzy_search),
        );
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Input for the GeoEnrichment `StandardGeographyLevels` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct StandardGeographyLevelsRequest {
    /// Country ID, such as `US`.
    pub country_id: Option<String>,
    /// Hierarchy IDs to list levels for.
    pub hierarchies: Vec<String>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl StandardGeographyLevelsRequest {
    /// Starts a geography-levels lookup.
    pub fn new() -> Self {
        Self {
            country_id: None,
            hierarchies: Vec::new(),
            extra: Map::new(),
        }
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        if let Some(country) = self.country_id.clone() {
            fields.insert("countryID".to_owned(), Value::String(country));
        }
        if !self.hierarchies.is_empty() {
            fields.insert(
                "hierarchies".to_owned(),
                Value::String(self.hierarchies.join(",")),
            );
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

impl Default for StandardGeographyLevelsRequest {
    fn default() -> Self {
        Self::new()
    }
}

/// Input for the GeoEnrichment `GetVariables` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct GetVariablesRequest {
    /// Country ID, such as `US`.
    pub country_id: Option<String>,
    /// Data collection name to list variables for.
    pub data_collection: Option<String>,
    /// Keyword filter on variable names and descriptions.
    pub keyword: Option<String>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl GetVariablesRequest {
    /// Starts a variables lookup.
    pub fn new() -> Self {
        Self {
            country_id: None,
            data_collection: None,
            keyword: None,
            extra: Map::new(),
        }
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        if let Some(country) = self.country_id.clone() {
            fields.insert("countryID".to_owned(), Value::String(country));
        }
        if let Some(collection) = self.data_collection.clone() {
            fields.insert("dataCollection".to_owned(), Value::String(collection));
        }
        if let Some(keyword) = self.keyword.clone() {
            fields.insert("keyword".to_owned(), Value::String(keyword));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

impl Default for GetVariablesRequest {
    fn default() -> Self {
        Self::new()
    }
}

/// Input for the GeoEnrichment `Enrich` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct EnrichRequest {
    /// Study areas, as ArcGIS study-areas JSON values.
    pub study_areas: Vec<Value>,
    /// Data collection names to enrich with.
    pub data_collections: Vec<String>,
    /// Explicit variable names to enrich with.
    pub variables: Vec<String>,
    /// WKID for returned geometries.
    pub out_srid: Option<u32>,
    /// Includes study-area geometry in the response.
    pub return_geometry: bool,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl EnrichRequest {
    /// Starts an enrichment for one or more study areas.
    pub fn new(study_areas: Vec<Value>) -> Result<Self, Error> {
        require_non_empty(&study_areas, "enrich requires at least one study area")?;
        Ok(Self {
            study_areas,
            data_collections: Vec::new(),
            variables: Vec::new(),
            out_srid: None,
            return_geometry: false,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert(
            "studyAreas".to_owned(),
            Value::Array(self.study_areas.clone()),
        );
        if !self.data_collections.is_empty() {
            fields.insert(
                "dataCollections".to_owned(),
                Value::String(self.data_collections.join(",")),
            );
        }
        if !self.variables.is_empty() {
            fields.insert(
                "variables".to_owned(),
                Value::String(self.variables.join(",")),
            );
        }
        if let Some(srid) = self.out_srid {
            fields.insert("outSR".to_owned(), Value::from(srid));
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

/// Input for the GeoEnrichment `createReport` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct CreateReportRequest {
    /// Report definition ID, such as a default report name.
    pub report_id: String,
    /// Study areas, as ArcGIS study-areas JSON values.
    pub study_areas: Vec<Value>,
    /// Output format, such as `PDF` or `XLSX`.
    pub report_format: Option<String>,
    /// WKID for returned geometries.
    pub out_srid: Option<u32>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl CreateReportRequest {
    /// Starts a report for one or more study areas.
    pub fn new(report_id: impl Into<String>, study_areas: Vec<Value>) -> Result<Self, Error> {
        let report_id = report_id.into();
        require_text(&report_id, "createReport requires a report ID")?;
        require_non_empty(
            &study_areas,
            "createReport requires at least one study area",
        )?;
        Ok(Self {
            report_id,
            study_areas,
            report_format: None,
            out_srid: None,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("report".to_owned(), Value::String(self.report_id.clone()));
        fields.insert(
            "studyAreas".to_owned(),
            Value::Array(self.study_areas.clone()),
        );
        if let Some(format) = self.report_format.clone() {
            fields.insert("reportFormat".to_owned(), Value::String(format));
        }
        if let Some(srid) = self.out_srid {
            fields.insert("outSR".to_owned(), Value::from(srid));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

use crate::service::{opt_setters, opt_string_setters, plain_setters};

impl DataCollectionsRequest {
    opt_string_setters!(country_id => country_id, data_collection => data_collection);
    opt_setters!(out_srid => out_srid : u32);
    plain_setters!(suppress_nulls => suppress_nulls : bool);

    /// Sets the hierarchy IDs to search.
    pub fn hierarchies(mut self, values: Vec<String>) -> Self {
        self.hierarchies = values;
        self
    }

    /// Sets the derived variable names to add.
    pub fn add_derivative_variables(mut self, values: Vec<String>) -> Self {
        self.add_derivative_variables = values;
        self
    }
}

impl StandardGeographyQueryRequest {
    opt_setters!(out_srid => out_srid : u32);
    plain_setters!(
        return_geometry => return_geometry : bool,
        return_sub_geography => return_sub_geography : bool,
        use_fuzzy_search => use_fuzzy_search : bool
    );

    /// Sets the geography layer IDs to query.
    pub fn geography_layers(mut self, values: Vec<String>) -> Self {
        self.geography_layers = values;
        self
    }

    /// Sets the geometry generalization level.
    pub fn generalization_level(mut self, value: u8) -> Self {
        self.generalization_level = Some(value);
        self
    }
}

impl StandardGeographyLevelsRequest {
    opt_string_setters!(country_id => country_id);

    /// Sets the hierarchy IDs to list levels for.
    pub fn hierarchies(mut self, values: Vec<String>) -> Self {
        self.hierarchies = values;
        self
    }
}

impl GetVariablesRequest {
    opt_string_setters!(country_id => country_id, data_collection => data_collection, keyword => keyword);
}

impl EnrichRequest {
    opt_setters!(out_srid => out_srid : u32);
    plain_setters!(return_geometry => return_geometry : bool);

    /// Sets the data collection names to enrich with.
    pub fn data_collections(mut self, values: Vec<String>) -> Self {
        self.data_collections = values;
        self
    }

    /// Sets the explicit variable names to enrich with.
    pub fn variables(mut self, values: Vec<String>) -> Self {
        self.variables = values;
        self
    }
}

impl CreateReportRequest {
    opt_string_setters!(report_format => report_format);
    opt_setters!(out_srid => out_srid : u32);

    /// Sets the study areas, as ArcGIS study-areas JSON values.
    pub fn study_areas(mut self, values: Vec<Value>) -> Self {
        self.study_areas = values;
        self
    }
}
