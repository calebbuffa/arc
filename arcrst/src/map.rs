use crate::geometry::SpatialReference;

use std::future::Future;

use serde::Deserialize;

use serde_json::{Map, Value};

use crate::{
    ArcGis, Error, HttpResponse, RestEndpoint,
    feature::Feature,
    geometry::{Extent, Geometry},
    job::json_fields,
    service::{extra_field, opt_string_setters, plain_setters, require_text, validate_export},
};

/// Client for ArcGIS MapService REST operations.
#[derive(Clone)]
pub struct MapService {
    client: ArcGis,
    base_url: String,
}

/// Parameters accepted by the MapService `export` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct MapExportRequest {
    pub bbox: [f64; 4],
    pub bbox_spatial_reference: Option<u32>,
    pub image_spatial_reference: Option<u32>,
    pub size: [u32; 2],
    pub format: String,
    pub transparent: bool,
}

/// A cached MapService tile resource.
#[derive(Clone)]
pub struct MapTile {
    client: ArcGis,
    base_url: String,
    level: u32,
    row: u32,
    column: u32,
}

/// MapService query, discovery, and cache-export operations.
#[derive(Clone)]
pub struct MapOperations {
    endpoint: RestEndpoint,
}

impl MapService {
    pub fn new(client: ArcGis, base_url: impl AsRef<str>) -> Self {
        Self {
            client,
            base_url: ArcGis::service_url(base_url.as_ref()),
        }
    }

    /// Returns a generic handle for MapService operations.
    pub fn endpoint(&self) -> RestEndpoint {
        RestEndpoint::new(self.client.clone(), &self.base_url)
    }

    pub fn metadata(&self) -> impl Future<Output = Result<MapServiceMetadata, Error>> + Send {
        self.client
            .fetch_json(self.client.request(&self.base_url, "", &[]))
    }

    /// Returns a cached tile resource. ArcGIS uses `level/row/column`.
    pub fn tile(&self, level: u32, row: u32, column: u32) -> MapTile {
        MapTile {
            client: self.client.clone(),
            base_url: self.base_url.clone(),
            level,
            row,
            column,
        }
    }

    /// Returns MapService layer discovery, identify, find, legend, and cache operations.
    pub fn operations(&self) -> MapOperations {
        MapOperations {
            endpoint: self.endpoint(),
        }
    }

    pub fn export(&self, request: &MapExportRequest) -> Result<crate::ArcGisRequest, Error> {
        validate_export(&request.bbox, &request.size, &request.format)?;
        let mut fields = vec![
            ("bbox".to_owned(), join_f64(request.bbox)),
            (
                "size".to_owned(),
                format!("{},{}", request.size[0], request.size[1]),
            ),
            ("format".to_owned(), request.format.clone()),
            ("transparent".to_owned(), request.transparent.to_string()),
            ("f".to_owned(), "image".to_owned()),
        ];
        if let Some(wkid) = request.bbox_spatial_reference {
            fields.push(("bboxSR".to_owned(), wkid.to_string()));
        }
        if let Some(wkid) = request.image_spatial_reference {
            fields.push(("imageSR".to_owned(), wkid.to_string()));
        }
        Ok(self.client.request(&self.base_url, "export", &fields))
    }
}

impl MapOperations {
    /// Lists map layers and tables.
    pub fn layers(&self) -> impl Future<Output = Result<Vec<LayerSummary>, Error>> + Send {
        self.endpoint.get_json("layers", &[])
    }

    /// Retrieves a layer or table resource.
    pub fn layer(&self, id: u32) -> RestEndpoint {
        self.endpoint.child(id.to_string())
    }

    /// Retrieves the map legend.
    pub fn legend(&self) -> impl Future<Output = Result<LegendResponse, Error>> + Send {
        self.endpoint.get_json("legend", &[])
    }

    /// Identifies map content at a location.
    pub fn identify(
        &self,
        request: &MapIdentifyRequest,
    ) -> impl Future<Output = Result<MapIdentifyResponse, Error>> + Send {
        self.run("identify", request.fields())
    }

    /// Finds features across map layers.
    pub fn find(
        &self,
        request: &MapFindRequest,
    ) -> impl Future<Output = Result<MapFindResponse, Error>> + Send {
        self.run("find", request.fields())
    }

    /// Generates KML from map content.
    pub fn generate_kml<T: serde::de::DeserializeOwned>(
        &self,
        request: &GenerateKmlRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.run("generateKml", request.fields())
    }

    /// Estimates the size of an export-tiles job.
    pub fn estimate_export_tiles_size(
        &self,
        request: &ExportTilesSizeRequest,
    ) -> impl Future<Output = Result<ExportTilesSizeResponse, Error>> + Send {
        self.run("estimateExportTilesSize", request.fields())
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

impl MapTile {
    /// Builds this tile's binary request without issuing I/O.
    pub fn request(&self) -> crate::ArcGisRequest {
        self.client.binary_request(
            &self.base_url,
            &format!("tile/{}/{}/{}", self.level, self.row, self.column),
        )
    }

    /// Fetches this tile with the client-selected transport.
    pub fn fetch(&self) -> impl Future<Output = Result<HttpResponse, Error>> + Send {
        self.client.fetch(self.request())
    }
}

fn join_f64(values: [f64; 4]) -> String {
    values.map(|value| value.to_string()).join(",")
}

/// Input for the MapService `identify` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct MapIdentifyRequest {
    /// The geometry to identify.
    pub geometry: Geometry,
    /// Visible map extent, `[xmin, ymin, xmax, ymax]`.
    pub map_extent: [f64; 4],
    /// Screen image size and DPI, `[width, height, dpi]`.
    pub image_display: [u32; 3],
    /// Search tolerance in pixels.
    pub tolerance: u32,
    /// Layer list, such as `top`, `visible`, `all`, or comma-separated IDs.
    pub layers: Option<String>,
    /// Includes feature geometry in the response.
    pub return_geometry: bool,
    /// Map scale denominator.
    pub map_scale: Option<f64>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl MapIdentifyRequest {
    /// Starts an identify request at one geometry with default tolerances.
    pub fn new(geometry: Geometry, map_extent: [f64; 4], image_display: [u32; 3]) -> Self {
        Self {
            geometry,
            map_extent,
            image_display,
            tolerance: 2,
            layers: None,
            return_geometry: true,
            map_scale: None,
            extra: Map::new(),
        }
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("geometry".to_owned(), self.geometry.to_value());
        fields.insert(
            "mapExtent".to_owned(),
            Value::String(join_f64(self.map_extent)),
        );
        fields.insert(
            "imageDisplay".to_owned(),
            Value::String(format!(
                "{},{}",
                self.image_display[0], self.image_display[1]
            )),
        );
        fields.insert("tolerance".to_owned(), Value::from(self.tolerance));
        if let Some(layers) = self.layers.clone() {
            fields.insert("layers".to_owned(), Value::String(layers));
        }
        fields.insert(
            "returnGeometry".to_owned(),
            Value::from(self.return_geometry),
        );
        if let Some(scale) = self.map_scale {
            fields.insert("mapScale".to_owned(), Value::from(scale));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Input for the MapService `find` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct MapFindRequest {
    /// Search text to match against layer fields.
    pub search_text: String,
    /// Layer list, such as `top`, `visible`, `all`, or comma-separated IDs.
    pub layers: Option<String>,
    /// Comma-separated field names to search.
    pub search_fields: Option<String>,
    /// Matches partial text.
    pub contains: bool,
    /// Includes feature geometry in the response.
    pub return_geometry: bool,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl MapFindRequest {
    /// Starts a find request for one search string.
    pub fn new(search_text: impl Into<String>) -> Result<Self, Error> {
        let search_text = search_text.into();
        require_text(&search_text, "find search text must not be empty")?;
        Ok(Self {
            search_text,
            layers: None,
            search_fields: None,
            contains: true,
            return_geometry: true,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert(
            "searchText".to_owned(),
            Value::String(self.search_text.clone()),
        );
        if let Some(layers) = self.layers.clone() {
            fields.insert("layers".to_owned(), Value::String(layers));
        }
        if let Some(search_fields) = self.search_fields.clone() {
            fields.insert("searchFields".to_owned(), Value::String(search_fields));
        }
        fields.insert("contains".to_owned(), Value::from(self.contains));
        fields.insert(
            "returnGeometry".to_owned(),
            Value::from(self.return_geometry),
        );
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Input for the MapService `generateKml` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct GenerateKmlRequest {
    /// Layer list to include, such as comma-separated layer IDs.
    pub layers: String,
    /// KML layer options, such as `composite`, `singleImage`, or `nonComposite`.
    pub layer_options: Option<String>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl GenerateKmlRequest {
    /// Starts KML generation for one layer list.
    pub fn new(layers: impl Into<String>) -> Result<Self, Error> {
        let layers = layers.into();
        require_text(&layers, "generateKml layer list must not be empty")?;
        Ok(Self {
            layers,
            layer_options: None,
            extra: Map::new(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("layers".to_owned(), Value::String(self.layers.clone()));
        if let Some(options) = self.layer_options.clone() {
            fields.insert("layerOptions".to_owned(), Value::String(options));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Input for the MapService `estimateExportTilesSize` operation.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportTilesSizeRequest {
    /// Exports a tile package instead of a tile bundle.
    pub tile_package: bool,
    /// Export extent.
    pub export_extent: Extent,
    /// Optimization target, such as `Speed` or `Quality`.
    pub optimization_for: Option<String>,
    /// Explicit cache level numbers to export.
    pub levels: Option<Vec<u32>>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl ExportTilesSizeRequest {
    /// Starts an export-tiles size estimate for one extent.
    pub fn new(export_extent: Extent) -> Self {
        Self {
            tile_package: false,
            export_extent,
            optimization_for: None,
            levels: None,
            extra: Map::new(),
        }
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("tilePackage".to_owned(), Value::from(self.tile_package));
        fields.insert(
            "exportExtent".to_owned(),
            serde_json::to_value(&self.export_extent).expect("extent serializes"),
        );
        if let Some(target) = self.optimization_for.clone() {
            fields.insert("optimizationFor".to_owned(), Value::String(target));
        }
        if let Some(levels) = self.levels.clone() {
            fields.insert(
                "levels".to_owned(),
                Value::String(
                    levels
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(","),
                ),
            );
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

impl MapIdentifyRequest {
    opt_string_setters!(layers => layers);
    plain_setters!(tolerance => tolerance : u32);
    plain_setters!(return_geometry => return_geometry : bool);
}

impl MapFindRequest {
    opt_string_setters!(layers => layers, search_fields => search_fields);
    plain_setters!(contains => contains : bool, return_geometry => return_geometry : bool);
}

impl GenerateKmlRequest {
    opt_string_setters!(layer_options => layer_options);
}

impl ExportTilesSizeRequest {
    opt_string_setters!(optimization_for => optimization_for);
    plain_setters!(tile_package => tile_package : bool);

    /// Sets the export extent.
    pub fn export_extent(mut self, value: Extent) -> Self {
        self.export_extent = value;
        self
    }

    /// Sets the explicit cache level numbers to export.
    pub fn levels(mut self, values: Vec<u32>) -> Self {
        self.levels = Some(values);
        self
    }
}

/// Typed response for the MapService `identify` operation.
#[derive(Clone, Debug, Deserialize)]
pub struct MapIdentifyResponse {
    /// One result per identified layer.
    #[serde(default)]
    pub results: Vec<MapIdentifyResult>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One layer's identify result.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapIdentifyResult {
    pub layer_id: Option<u32>,
    pub layer_name: Option<String>,
    /// The display field's value for the matched feature.
    pub value: Option<String>,
    pub display_field_name: Option<String>,
    #[serde(default)]
    pub features: Vec<Feature>,
    pub geometry_type: Option<String>,
    pub spatial_reference: Option<crate::geometry::SpatialReference>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Typed response for the MapService `find` operation.
#[derive(Clone, Debug, Deserialize)]
pub struct MapFindResponse {
    /// One result per matched layer.
    #[serde(default)]
    pub results: Vec<MapFindResult>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One layer's find result.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapFindResult {
    pub layer_id: Option<u32>,
    pub layer_name: Option<String>,
    pub display_field_name: Option<String>,
    /// The field whose value matched the search text.
    pub found_field_name: Option<String>,
    /// The matched value.
    pub value: Option<String>,
    #[serde(default)]
    pub features: Vec<Feature>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

// ---- Shared response/value types (from the former `types` module) ----

/// Cached service tile metadata.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TileInfo {
    pub rows: u32,
    pub cols: u32,
    pub format: Option<String>,
    pub spatial_reference: SpatialReference,
    #[serde(default)]
    pub lods: Vec<Lod>,
}

/// One cached tile level.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Lod {
    pub level: u32,
    pub resolution: f64,
    pub scale: f64,
}

/// A service layer summary.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct LayerSummary {
    pub id: u32,
    pub name: String,
    #[serde(rename = "type")]
    pub layer_type: Option<String>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Map service root metadata.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MapServiceMetadata {
    pub tile_info: Option<TileInfo>,
    pub full_extent: Option<Extent>,
    pub copyright_text: Option<String>,
    #[serde(default)]
    pub layers: Vec<LayerSummary>,
}

/// Typed MapService `legend` response.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct LegendResponse {
    /// Per-layer legend information.
    #[serde(default)]
    pub layers: Vec<LegendLayer>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Legend entries for one map layer.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct LegendLayer {
    /// ID of the described layer.
    #[serde(rename = "layerId")]
    pub layer_id: Option<u32>,
    /// Name of the described layer.
    #[serde(rename = "layerName")]
    pub layer_name: Option<String>,
    /// The layer's legend symbols.
    #[serde(default)]
    pub legend: Vec<LegendEntry>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One legend symbol and its label.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct LegendEntry {
    /// Human-readable legend label.
    pub label: Option<String>,
    /// Documented, version-specific response fields (`imageData`,
    /// `contentType`, `legendType`, ...).
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Typed `estimateExportTilesSize` response.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportTilesSizeResponse {
    /// Estimated size of the export in bytes.
    pub export_tiles_size: Option<f64>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
