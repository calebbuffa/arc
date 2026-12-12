//! ArcGIS VectorTileService read/export/cache operations.

use std::future::Future;

use serde_json::{Map, Value};

use crate::{
    Error, OperationResult,
    job::json_fields,
    service::{ServiceOperation, ServiceResource, endpoint_client, extra_field},
};

endpoint_client!(
    VectorTileService,
    "Handle for an ArcGIS VectorTileService REST endpoint."
);

impl VectorTileService {
    /// Fetches a vector tile, style resource, glyph, or sprite without altering representation.
    pub fn fetch_binary(
        &self,
        operation: &str,
    ) -> impl Future<Output = Result<crate::HttpResponse, Error>> + Send {
        self.endpoint().get_binary(operation)
    }

    /// Returns the vector tile style resource.
    pub fn style(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("resources/styles/root.json"))
    }

    /// Returns the vector tile glyph resource for a font stack and range.
    pub fn glyphs(&self, font_stack: &str, range: &str) -> ServiceResource {
        ServiceResource::new(
            self.endpoint()
                .child(format!("resources/fonts/{font_stack}/{range}.pbf")),
        )
    }

    /// Returns the vector tile sprite resource.
    pub fn sprite(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("resources/sprites/sprite"))
    }

    /// Returns vector-tile map availability by level and row range.
    pub fn tilemap(&self, level: u32, row: u32, column: u32) -> ServiceResource {
        ServiceResource::new(
            self.endpoint()
                .child(format!("tilemap/{level}/{row}/{column}")),
        )
    }

    /// Returns the export-tiles operation.
    pub fn export_tiles(&self) -> ServiceOperation {
        ServiceOperation::new(self.endpoint().clone(), "exportTiles")
    }

    /// Returns the estimate-export-tiles-size operation.
    pub fn estimate_export_tiles_size(&self) -> ServiceOperation {
        ServiceOperation::new(self.endpoint().clone(), "estimateExportTilesSize")
    }

    /// Returns tile-cache job resources.
    pub fn jobs(&self) -> ServiceResource {
        ServiceResource::new(self.endpoint().child("jobs"))
    }

    /// Refreshes vector tiles from source data.
    pub fn refresh(&self) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint().post_form_json("refresh", &[])
    }

    /// Rebuilds vector-tile cache.
    pub fn rebuild_cache(
        &self,
        request: &RebuildCacheRequest,
    ) -> impl Future<Output = Result<OperationResult, Error>> + Send {
        self.endpoint()
            .post_form_json("rebuildCache", &json_fields(&request.fields()))
    }
}

/// Input for the VectorTileService `rebuildCache` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct RebuildCacheRequest {
    /// Portal item IDs of the source vector-tile packages.
    pub source_item_ids: Option<Vec<String>>,
    /// URL of the source feature or tile service.
    pub source_service_url: Option<String>,
    /// Builds the initial cache after updating the source.
    pub build_initial_cache: Option<bool>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl RebuildCacheRequest {
    /// Starts a cache rebuild with no explicit source override.
    pub fn new() -> Self {
        Self::default()
    }

    /// Validates the documented cross-field requirement: at least one of
    /// `sourceItemIds` or `sourceServiceUrl` must be provided.
    pub fn validate(&self) -> Result<(), Error> {
        if self.source_item_ids.is_none() && self.source_service_url.is_none() {
            return Err(Error::InvalidRequest(
                "rebuildCache requires source_item_ids or source_service_url",
            ));
        }
        Ok(())
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        if let Some(items) = self.source_item_ids.clone() {
            fields.insert("sourceItemIds".to_owned(), Value::String(items.join(",")));
        }
        if let Some(url) = self.source_service_url.clone() {
            fields.insert("sourceServiceUrl".to_owned(), Value::String(url));
        }
        if let Some(build) = self.build_initial_cache {
            fields.insert("buildInitialCache".to_owned(), Value::from(build));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

impl Default for RebuildCacheRequest {
    fn default() -> Self {
        Self {
            source_item_ids: None,
            source_service_url: None,
            build_initial_cache: None,
            extra: Map::new(),
        }
    }
}

use crate::service::{opt_setters, opt_string_setters};

impl RebuildCacheRequest {
    opt_string_setters!(source_service_url => source_service_url);
    opt_setters!(build_initial_cache => build_initial_cache : bool);

    /// Sets the source vector-tile package item IDs.
    pub fn source_item_ids(mut self, ids: Vec<String>) -> Self {
        self.source_item_ids = Some(ids);
        self
    }
}
