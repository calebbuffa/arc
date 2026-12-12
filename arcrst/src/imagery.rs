use crate::geometry::{Extent, SpatialReference};
use crate::map::TileInfo;

use std::future::Future;

use serde::Deserialize;

use serde_json::{Map, Value};

use crate::{
    ArcGis, Error, HttpResponse, RestEndpoint,
    feature::FeatureSet,
    geometry::{Geometry, Point, TimeExtent},
    job::json_fields,
    service::validate_export,
};

/// Client for ArcGIS ImageService REST operations.
#[derive(Clone)]
pub struct ImageService {
    client: ArcGis,
    base_url: String,
}

/// Parameters accepted by ImageService `exportImage`.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageExportRequest {
    pub bbox: [f64; 4],
    pub bbox_spatial_reference: Option<u32>,
    pub image_spatial_reference: Option<u32>,
    pub size: [u32; 2],
    pub format: ImageFormat,
}

/// A cached ImageService tile resource.
#[derive(Clone)]
pub struct ImageTile {
    client: ArcGis,
    base_url: String,
    level: u32,
    row: u32,
    column: u32,
}

/// ImageService pixel, catalog, statistics, and download operations.
#[derive(Clone)]
pub struct ImageOperations {
    endpoint: RestEndpoint,
}

impl ImageService {
    pub fn new(client: ArcGis, base_url: impl AsRef<str>) -> Self {
        Self {
            client,
            base_url: ArcGis::service_url(base_url.as_ref()),
        }
    }

    /// Returns a generic handle for ImageService operations.
    pub fn endpoint(&self) -> RestEndpoint {
        RestEndpoint::new(self.client.clone(), &self.base_url)
    }

    pub fn metadata(&self) -> impl Future<Output = Result<ImageServiceMetadata, Error>> + Send {
        self.client
            .fetch_json(self.client.request(&self.base_url, "", &[]))
    }

    /// Returns a cached tile resource. ArcGIS uses `level/row/column`.
    pub fn tile(&self, level: u32, row: u32, column: u32) -> ImageTile {
        ImageTile {
            client: self.client.clone(),
            base_url: self.base_url.clone(),
            level,
            row,
            column,
        }
    }

    /// Returns ImageService identify, query, sample, and statistics operations.
    pub fn operations(&self) -> ImageOperations {
        ImageOperations {
            endpoint: self.endpoint(),
        }
    }

    pub fn export_image(
        &self,
        request: &ImageExportRequest,
    ) -> Result<crate::ArcGisRequest, Error> {
        validate_export(&request.bbox, &request.size, request.format.as_str())?;
        let mut fields = vec![
            (
                "bbox".to_owned(),
                request.bbox.map(|value| value.to_string()).join(","),
            ),
            (
                "size".to_owned(),
                format!("{},{}", request.size[0], request.size[1]),
            ),
            ("format".to_owned(), request.format.as_str().to_owned()),
            ("f".to_owned(), "image".to_owned()),
        ];
        if let Some(wkid) = request.bbox_spatial_reference {
            fields.push(("bboxSR".to_owned(), wkid.to_string()));
        }

        if let Some(wkid) = request.image_spatial_reference {
            fields.push(("imageSR".to_owned(), wkid.to_string()));
        }
        Ok(self.client.request(&self.base_url, "exportImage", &fields))
    }
}

impl ImageOperations {
    /// Identifies pixel values at a geometry.
    pub fn identify(
        &self,
        request: &ImageIdentifyRequest,
    ) -> impl Future<Output = Result<ImageIdentifyResponse, Error>> + Send {
        self.run("identify", request.fields())
    }

    /// Queries image catalog records.
    pub fn query(
        &self,
        request: &ImageQueryRequest,
    ) -> impl Future<Output = Result<FeatureSet, Error>> + Send {
        self.run("query", request.fields())
    }

    /// Retrieves pixel samples.
    pub fn samples(
        &self,
        request: &GetSamplesRequest,
    ) -> impl Future<Output = Result<GetSamplesResponse, Error>> + Send {
        self.run("getSamples", request.fields())
    }

    /// Computes statistics and histograms.
    pub fn statistics(
        &self,
        request: &StatisticsRequest,
    ) -> impl Future<Output = Result<StatisticsHistogramsResponse, Error>> + Send {
        self.run("computeStatisticsHistograms", request.fields())
    }

    /// Computes histograms.
    pub fn histograms(
        &self,
        request: &StatisticsRequest,
    ) -> impl Future<Output = Result<ComputeHistogramsResponse, Error>> + Send {
        self.run("computeHistograms", request.fields())
    }

    /// Performs mensuration.
    pub fn mensuration<T: serde::de::DeserializeOwned>(
        &self,
        request: &MensurationRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.run("mensuration", request.fields())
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

impl ImageTile {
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

/// Adds one documented, version-specific service parameter to a request.
macro_rules! extra_field {
    () => {
        /// Adds one documented, version-specific service parameter.
        pub fn extra_field(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
            self.extra.insert(name.into(), value.into());
            self
        }
    };
}

/// Input for ImageService `identify`.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageIdentifyRequest {
    /// Geometry to identify, as ArcGIS geometry JSON.
    pub geometry: Geometry,
    /// WKID of the input geometry.
    pub geometry_spatial_reference: Option<u32>,
    /// Mosaic rule JSON selecting source rasters.
    pub mosaic_rule: Option<MosaicRule>,
    /// Pixel size in service units, `[width, height]`.
    pub pixel_size: Option<[f64; 2]>,
    /// Processes multidimensional rasters.
    pub process_as_multidimensional: bool,
    /// Includes the geometry in the response.
    pub return_geometry: bool,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl ImageIdentifyRequest {
    /// Starts an identify request for one typed geometry.
    pub fn new(geometry: Geometry) -> Self {
        Self {
            geometry,
            geometry_spatial_reference: None,
            mosaic_rule: None,
            pixel_size: None,
            process_as_multidimensional: false,
            return_geometry: true,
            extra: Map::new(),
        }
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("geometry".to_owned(), self.geometry.to_value());
        if let Some(wkid) = self.geometry_spatial_reference {
            fields.insert("geometrySR".to_owned(), Value::from(wkid));
        }
        if let Some(rule) = &self.mosaic_rule {
            fields.insert("mosaicRule".to_owned(), rule.to_value());
        }
        if let Some(size) = self.pixel_size {
            fields.insert(
                "pixelSize".to_owned(),
                Value::String(format!("{},{}", size[0], size[1])),
            );
        }
        if self.process_as_multidimensional {
            fields.insert("processAsMultidimensional".to_owned(), Value::from(true));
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

/// Input for ImageService `query`.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageQueryRequest {
    /// SQL where clause selecting catalog records.
    pub where_clause: Option<String>,
    /// Geometry filter, as ArcGIS geometry JSON.
    pub geometry: Option<Geometry>,
    /// WKID of the filter geometry.
    pub geometry_spatial_reference: Option<u32>,
    /// Time extent filter, as ArcGIS time JSON.
    pub time: Option<TimeExtent>,
    /// Comma-separated fields to return.
    pub out_fields: Option<String>,
    /// Mosaic rule JSON selecting source rasters.
    pub mosaic_rule: Option<MosaicRule>,
    /// Pixel size in service units, `[width, height]`.
    pub pixel_size: Option<[f64; 2]>,
    /// Includes feature geometry in the response.
    pub return_geometry: bool,
    /// Maximum geometry simplification distance.
    pub max_allowable_offset: Option<f64>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl ImageQueryRequest {
    /// Starts a catalog query, optionally filtered by a where clause.
    pub fn new(where_clause: impl Into<String>) -> Self {
        Self {
            where_clause: Some(where_clause.into()),
            geometry: None,
            geometry_spatial_reference: None,
            time: None,
            out_fields: None,
            mosaic_rule: None,
            pixel_size: None,
            return_geometry: true,
            max_allowable_offset: None,
            extra: Map::new(),
        }
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        if let Some(where_clause) = self.where_clause.clone() {
            fields.insert("where".to_owned(), Value::String(where_clause));
        }
        if let Some(geometry) = &self.geometry {
            fields.insert("geometry".to_owned(), geometry.to_value());
        }
        if let Some(wkid) = self.geometry_spatial_reference {
            fields.insert("geometrySR".to_owned(), Value::from(wkid));
        }
        if let Some(time) = &self.time {
            fields.insert("time".to_owned(), Value::String(time.to_query()));
        }
        if let Some(out_fields) = self.out_fields.clone() {
            fields.insert("outFields".to_owned(), Value::String(out_fields));
        }
        if let Some(rule) = &self.mosaic_rule {
            fields.insert("mosaicRule".to_owned(), rule.to_value());
        }
        if let Some(size) = self.pixel_size {
            fields.insert(
                "pixelSize".to_owned(),
                Value::String(format!("{},{}", size[0], size[1])),
            );
        }
        fields.insert(
            "returnGeometry".to_owned(),
            Value::from(self.return_geometry),
        );
        if let Some(offset) = self.max_allowable_offset {
            fields.insert("maxAllowableOffset".to_owned(), Value::from(offset));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Input for ImageService `getSamples`.
#[derive(Clone, Debug, PartialEq)]
pub struct GetSamplesRequest {
    /// Geometry to sample, as ArcGIS geometry JSON.
    pub geometry: Geometry,
    /// WKID of the input geometry.
    pub geometry_spatial_reference: Option<u32>,
    /// Mosaic rule JSON selecting source rasters.
    pub mosaic_rule: Option<MosaicRule>,
    /// Pixel size in service units, `[width, height]`.
    pub pixel_size: Option<[f64; 2]>,
    /// Returns only the first pixel value.
    pub return_first_value_only: Option<bool>,
    /// Resampling method.
    pub interpolation: Option<Interpolation>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl GetSamplesRequest {
    /// Starts a sampling request for one typed geometry.
    pub fn new(geometry: Geometry) -> Self {
        Self {
            geometry,
            geometry_spatial_reference: None,
            mosaic_rule: None,
            pixel_size: None,
            return_first_value_only: None,
            interpolation: None,
            extra: Map::new(),
        }
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("geometry".to_owned(), self.geometry.to_value());
        if let Some(wkid) = self.geometry_spatial_reference {
            fields.insert("geometrySR".to_owned(), Value::from(wkid));
        }
        if let Some(rule) = &self.mosaic_rule {
            fields.insert("mosaicRule".to_owned(), rule.to_value());
        }
        if let Some(size) = self.pixel_size {
            fields.insert(
                "pixelSize".to_owned(),
                Value::String(format!("{},{}", size[0], size[1])),
            );
        }
        if let Some(first) = self.return_first_value_only {
            fields.insert("returnFirstValueOnly".to_owned(), Value::from(first));
        }
        if let Some(method) = &self.interpolation {
            fields.insert(
                "interpolation".to_owned(),
                Value::String(method.as_str().to_owned()),
            );
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Input for ImageService `computeStatisticsHistograms` and `computeHistograms`.
#[derive(Clone, Debug, PartialEq)]
pub struct StatisticsRequest {
    /// The geometry to summarize, as ArcGIS geometry JSON.
    pub geometry: Geometry,
    /// WKID of the input geometry.
    pub geometry_spatial_reference: Option<u32>,
    /// Mosaic rule JSON selecting source rasters.
    pub mosaic_rule: Option<MosaicRule>,
    /// Pixel size in service units, `[width, height]`.
    pub pixel_size: Option<[f64; 2]>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl StatisticsRequest {
    /// Starts a statistics or histogram computation for one geometry.
    /// Starts a statistics or histogram computation for one typed geometry.
    pub fn new(geometry: Geometry) -> Self {
        Self {
            geometry,
            geometry_spatial_reference: None,
            mosaic_rule: None,
            pixel_size: None,
            extra: Map::new(),
        }
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("geometry".to_owned(), self.geometry.to_value());
        if let Some(wkid) = self.geometry_spatial_reference {
            fields.insert("geometrySR".to_owned(), Value::from(wkid));
        }
        if let Some(rule) = &self.mosaic_rule {
            fields.insert("mosaicRule".to_owned(), rule.to_value());
        }
        if let Some(size) = self.pixel_size {
            fields.insert(
                "pixelSize".to_owned(),
                Value::String(format!("{},{}", size[0], size[1])),
            );
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Input for ImageService `mensuration`.
#[derive(Clone, Debug, PartialEq)]
pub struct MensurationRequest {
    /// From-geometry, as ArcGIS geometry JSON.
    /// From-geometry, as ArcGIS geometry JSON.
    pub from_geometry: Geometry,
    /// To-geometry for two-point measurements.
    pub to_geometry: Option<Geometry>,
    /// Mosaic rule JSON selecting source rasters.
    pub mosaic_rule: Option<MosaicRule>,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl MensurationRequest {
    /// Starts a mensuration measurement from one geometry.
    pub fn new(from_geometry: Geometry) -> Self {
        Self {
            from_geometry,
            to_geometry: None,
            mosaic_rule: None,
            extra: Map::new(),
        }
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("fromGeometry".to_owned(), self.from_geometry.to_value());
        if let Some(to) = &self.to_geometry {
            fields.insert("toGeometry".to_owned(), to.to_value());
        }
        if let Some(rule) = &self.mosaic_rule {
            fields.insert("mosaicRule".to_owned(), rule.to_value());
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

use crate::service::{opt_setters, opt_string_setters, pixel_size_setters, plain_setters};

impl ImageIdentifyRequest {
    opt_setters!(geometry_spatial_reference => geometry_spatial_reference : u32);
    opt_setters!(mosaic_rule => mosaic_rule : MosaicRule);
    pixel_size_setters!(pixel_size => pixel_size);
    plain_setters!(
        process_as_multidimensional => process_as_multidimensional : bool,
        return_geometry => return_geometry : bool
    );
}

impl ImageQueryRequest {
    opt_setters!(geometry_spatial_reference => geometry_spatial_reference : u32);
    opt_setters!(geometry => geometry : Geometry);
    opt_setters!(time => time : TimeExtent);
    opt_setters!(mosaic_rule => mosaic_rule : MosaicRule);
    opt_string_setters!(out_fields => out_fields);
    pixel_size_setters!(pixel_size => pixel_size);
    plain_setters!(return_geometry => return_geometry : bool);
    opt_setters!(max_allowable_offset => max_allowable_offset : f64);
}

impl GetSamplesRequest {
    opt_setters!(geometry_spatial_reference => geometry_spatial_reference : u32);
    opt_setters!(mosaic_rule => mosaic_rule : MosaicRule);
    pixel_size_setters!(pixel_size => pixel_size);
    opt_setters!(return_first_value_only => return_first_value_only : bool);
    opt_setters!(interpolation => interpolation : Interpolation);
}

impl StatisticsRequest {
    opt_setters!(geometry_spatial_reference => geometry_spatial_reference : u32);
    opt_setters!(mosaic_rule => mosaic_rule : MosaicRule);
    pixel_size_setters!(pixel_size => pixel_size);
}

impl MensurationRequest {
    opt_setters!(to_geometry => to_geometry : Geometry);
    opt_setters!(mosaic_rule => mosaic_rule : MosaicRule);
}

/// Typed response for the ImageService `identify` operation.
#[derive(Clone, Debug, Deserialize)]
pub struct ImageIdentifyResponse {
    /// The identified value, such as a pixel value or catalog field value.
    pub value: Option<Value>,
    /// The identified property set, as documented `properties` JSON.
    pub properties: Option<Map<String, Value>>,
    /// The identified location.
    pub location: Option<Point>,
    /// Catalog record name, when the service identifies a catalog item.
    pub name: Option<String>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Typed response for the ImageService `getSamples` operation.
#[derive(Clone, Debug, Deserialize)]
pub struct GetSamplesResponse {
    /// One sample per requested location.
    #[serde(default)]
    pub samples: Vec<ImageSample>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One pixel sample.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageSample {
    /// The sampled pixel value.
    pub value: Option<Value>,
    /// The sample location.
    pub location: Option<Point>,
    /// Raster ID the sample came from.
    pub raster_id: Option<u32>,
    /// Cell-size resolution of the sample.
    pub resolution: Option<f64>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

// ---- Shared response/value types (from the former `types` module) ----

/// Image service root metadata.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImageServiceMetadata {
    pub tile_info: Option<TileInfo>,
    pub extent: Option<Extent>,
    pub spatial_reference: Option<SpatialReference>,
    pub copyright_text: Option<String>,
}

/// Raster resampling methods accepted by ImageService sampling operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    /// `RSP_NearestNeighbor`
    NearestNeighbor,
    /// `RSP_BilinearInterpolation`
    Bilinear,
    /// `RSP_CubicConvolution`
    Cubic,
    /// `RSP_Majority`
    Majority,
}

impl Interpolation {
    /// The Esri wire value.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NearestNeighbor => "RSP_NearestNeighbor",
            Self::Bilinear => "RSP_BilinearInterpolation",
            Self::Cubic => "RSP_CubicConvolution",
            Self::Majority => "RSP_Majority",
        }
    }
}

/// Image export formats accepted by ImageService `exportImage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    /// `png`
    Png,
    /// `png24`
    Png24,
    /// `png32`
    Png32,
    /// `jpg`
    Jpeg,
    /// `gif`
    Gif,
    /// `bmp`
    Bmp,
    /// `tiff`
    Tiff,
}

impl ImageFormat {
    /// The Esri wire value.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Png24 => "png24",
            Self::Png32 => "png32",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
        }
    }
}

/// How an ImageService combines overlapping rasters for a request.
#[derive(Clone, Debug, PartialEq)]
pub enum MosaicRule {
    /// Rasters are combined where they overlap around the request center
    /// (`esriMosaicCenter`).
    Center,
    /// The north-west-most raster wins (`esriMosaicNorthwest`).
    NorthWest,
    /// Only the listed raster IDs participate (`esriMosaicLockRaster`).
    LockRaster { raster_ids: Vec<u32> },
    /// Rasters are ordered by an attribute field (`esriMosaicAttribute`).
    ByAttribute { attribute: String },
}

impl MosaicRule {
    /// Serializes to ArcGIS mosaic-rule JSON.
    pub fn to_value(&self) -> Value {
        use serde_json::json;
        match self {
            Self::Center => json!({"mosaicMethod": "esriMosaicCenter"}),
            Self::NorthWest => json!({"mosaicMethod": "esriMosaicNorthwest"}),
            Self::LockRaster { raster_ids } => json!({
                "mosaicMethod": "esriMosaicLockRaster",
                "lockRasterIds": raster_ids,
            }),
            Self::ByAttribute { attribute } => json!({
                "mosaicMethod": "esriMosaicAttribute",
                "where": format!("Name = '{attribute}'"),
            }),
        }
    }
}

/// Per-band histogram returned by `computeHistograms`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct RasterHistogram {
    /// Number of bins in the histogram.
    pub size: Option<u64>,
    /// Minimum pixel value covered by the histogram.
    pub min: Option<f64>,
    /// Maximum pixel value covered by the histogram.
    pub max: Option<f64>,
    /// Pixel counts per bin.
    #[serde(default)]
    pub counts: Option<Vec<u64>>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Per-band statistics returned by `computeStatisticsHistograms`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct RasterStatistics {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub mean: Option<f64>,
    /// Pixel count contributing to the statistics.
    pub count: Option<u64>,
    pub stddev: Option<f64>,
    pub mode: Option<f64>,
    pub median: Option<f64>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Typed `computeStatisticsHistograms` response.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StatisticsHistogramsResponse {
    #[serde(default)]
    pub statistics: Vec<RasterStatistics>,
    #[serde(default)]
    pub histograms: Vec<RasterHistogram>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Typed `computeHistograms` response.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ComputeHistogramsResponse {
    /// One histogram per band.
    #[serde(default)]
    pub histograms: Vec<RasterHistogram>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
