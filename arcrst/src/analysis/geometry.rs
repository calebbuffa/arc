//! ArcGIS GeometryServer operations.

use std::future::Future;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::geometry::{Geometry, LinearUnit};
use crate::service::{extra_field, require_non_empty};
use crate::{ArcGis, Error, RestEndpoint, job::json_fields};

/// The typed response from an ArcGIS geometry service operation (`buffer`,
/// `project`, etc.) that returns a set of geometries.
#[derive(Clone, Debug, Deserialize)]
pub struct GeometrySet {
    /// The returned geometries.
    #[serde(default)]
    pub geometries: Vec<Geometry>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Builds a JSON-stringified geometry set envelope for form-encoded POST:
/// `{"geometryType": "esriGeometryPoint", "geometries": [{...}]}`.
fn geometry_set_string(geometries: &[Geometry]) -> String {
    let geometry_type = geometries
        .first()
        .map(|g| g.r#type().as_str().to_owned())
        .map(Value::String);
    let geoms: Vec<Value> = geometries.iter().map(Geometry::to_value).collect();
    let mut obj = Map::new();
    if let Some(gt) = geometry_type {
        obj.insert("geometryType".to_owned(), gt);
    }
    obj.insert("geometries".to_owned(), Value::Array(geoms));
    serde_json::to_string(&Value::Object(obj)).unwrap()
}

/// Request to simplify geometries.
pub struct SimplifyRequest {
    pub geometries: Vec<Value>,
    pub max_deviation: f64,
    pub out_sr: Option<u32>,
    pub extra: Map<String, Value>,
}
impl SimplifyRequest {
    pub fn new(geometries: Vec<Value>, max_deviation: f64) -> Self {
        Self {
            geometries,
            max_deviation,
            out_sr: None,
            extra: Map::new(),
        }
    }
    pub fn out_sr(mut self, v: u32) -> Self {
        self.out_sr = Some(v);
        self
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("geometries".into(), Value::Array(self.geometries.clone()));
        f.insert("maxDeviation".into(), Value::from(self.max_deviation));
        if let Some(v) = self.out_sr {
            f.insert("outSR".into(), Value::from(v));
        }
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Compute a union of geometries.
pub struct UnionRequest {
    pub geometries: Vec<Value>,
    pub extra: Map<String, Value>,
}
impl UnionRequest {
    pub fn new(geometries: Vec<Value>) -> Self {
        Self {
            geometries,
            extra: Map::new(),
        }
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("geometries".into(), Value::Array(self.geometries.clone()));
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Compute an intersection.
pub struct IntersectRequest {
    pub geometries: Vec<Value>,
    pub geometry: Value,
    pub out_sr: Option<u32>,
    pub extra: Map<String, Value>,
}
impl IntersectRequest {
    pub fn new(geometries: Vec<Value>, geometry: Value) -> Self {
        Self {
            geometries,
            geometry,
            out_sr: None,
            extra: Map::new(),
        }
    }
    pub fn out_sr(mut self, v: u32) -> Self {
        self.out_sr = Some(v);
        self
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("geometries".into(), Value::Array(self.geometries.clone()));
        f.insert("geometry".into(), self.geometry.clone());
        if let Some(v) = self.out_sr {
            f.insert("outSR".into(), Value::from(v));
        }
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Compute a difference.
pub struct DifferenceRequest {
    pub geometries: Vec<Value>,
    pub geometry: Value,
    pub out_sr: Option<u32>,
    pub extra: Map<String, Value>,
}
impl DifferenceRequest {
    pub fn new(geometries: Vec<Value>, geometry: Value) -> Self {
        Self {
            geometries,
            geometry,
            out_sr: None,
            extra: Map::new(),
        }
    }
    pub fn out_sr(mut self, v: u32) -> Self {
        self.out_sr = Some(v);
        self
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("geometries".into(), Value::Array(self.geometries.clone()));
        f.insert("geometry".into(), self.geometry.clone());
        if let Some(v) = self.out_sr {
            f.insert("outSR".into(), Value::from(v));
        }
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Compute a convex hull.
pub struct ConvexHullRequest {
    pub geometries: Vec<Value>,
    pub extra: Map<String, Value>,
}
impl ConvexHullRequest {
    pub fn new(geometries: Vec<Value>) -> Self {
        Self {
            geometries,
            extra: Map::new(),
        }
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("geometries".into(), Value::Array(self.geometries.clone()));
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Compute a distance.
pub struct DistanceRequest {
    pub geometry1: Value,
    pub geometry2: Value,
    pub geodesic: bool,
    pub unit: Option<String>,
    pub extra: Map<String, Value>,
}
impl DistanceRequest {
    pub fn new(geometry1: Value, geometry2: Value) -> Self {
        Self {
            geometry1,
            geometry2,
            geodesic: false,
            unit: None,
            extra: Map::new(),
        }
    }
    pub fn geodesic(mut self, v: bool) -> Self {
        self.geodesic = v;
        self
    }
    pub fn unit(mut self, v: impl Into<String>) -> Self {
        self.unit = Some(v.into());
        self
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("geometry1".into(), self.geometry1.clone());
        f.insert("geometry2".into(), self.geometry2.clone());
        if self.geodesic {
            f.insert("geodesic".into(), Value::from(true));
        }
        if let Some(ref v) = self.unit {
            f.insert("unit".into(), Value::String(v.clone()));
        }
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Compute lengths.
pub struct LengthsRequest {
    pub polylines: Vec<Value>,
    pub length_unit: Option<String>,
    pub calculation_type: Option<String>,
    pub extra: Map<String, Value>,
}
impl LengthsRequest {
    pub fn new(polylines: Vec<Value>) -> Self {
        Self {
            polylines,
            length_unit: None,
            calculation_type: None,
            extra: Map::new(),
        }
    }
    pub fn length_unit(mut self, v: impl Into<String>) -> Self {
        self.length_unit = Some(v.into());
        self
    }
    pub fn calculation_type(mut self, v: impl Into<String>) -> Self {
        self.calculation_type = Some(v.into());
        self
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("polylines".into(), Value::Array(self.polylines.clone()));
        if let Some(ref v) = self.length_unit {
            f.insert("lengthUnit".into(), Value::String(v.clone()));
        }
        if let Some(ref v) = self.calculation_type {
            f.insert("calculationType".into(), Value::String(v.clone()));
        }
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Compute areas and lengths.
pub struct AreasAndLengthsRequest {
    pub polygons: Vec<Value>,
    pub area_unit: Option<String>,
    pub length_unit: Option<String>,
    pub calculation_type: Option<String>,
    pub extra: Map<String, Value>,
}
impl AreasAndLengthsRequest {
    pub fn new(polygons: Vec<Value>) -> Self {
        Self {
            polygons,
            area_unit: None,
            length_unit: None,
            calculation_type: None,
            extra: Map::new(),
        }
    }
    pub fn area_unit(mut self, v: impl Into<String>) -> Self {
        self.area_unit = Some(v.into());
        self
    }
    pub fn length_unit(mut self, v: impl Into<String>) -> Self {
        self.length_unit = Some(v.into());
        self
    }
    pub fn calculation_type(mut self, v: impl Into<String>) -> Self {
        self.calculation_type = Some(v.into());
        self
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("polygons".into(), Value::Array(self.polygons.clone()));
        if let Some(ref v) = self.area_unit {
            f.insert("areaUnit".into(), Value::String(v.clone()));
        }
        if let Some(ref v) = self.length_unit {
            f.insert("lengthUnit".into(), Value::String(v.clone()));
        }
        if let Some(ref v) = self.calculation_type {
            f.insert("calculationType".into(), Value::String(v.clone()));
        }
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Compute label points for polygons.
pub struct LabelPointsRequest {
    pub polygons: Vec<Value>,
    pub extra: Map<String, Value>,
}
impl LabelPointsRequest {
    pub fn new(polygons: Vec<Value>) -> Self {
        Self {
            polygons,
            extra: Map::new(),
        }
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("polygons".into(), Value::Array(self.polygons.clone()));
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Compute a relation between geometry sets.
pub struct RelationRequest {
    pub geometries1: Vec<Value>,
    pub geometries2: Vec<Value>,
    pub relation_type: Option<String>,
    pub spatial_relation: Option<String>,
    pub extra: Map<String, Value>,
}
impl RelationRequest {
    pub fn new(geometries1: Vec<Value>, geometries2: Vec<Value>) -> Self {
        Self {
            geometries1,
            geometries2,
            relation_type: None,
            spatial_relation: None,
            extra: Map::new(),
        }
    }
    pub fn relation_type(mut self, v: impl Into<String>) -> Self {
        self.relation_type = Some(v.into());
        self
    }
    pub fn spatial_relation(mut self, v: impl Into<String>) -> Self {
        self.spatial_relation = Some(v.into());
        self
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("geometries1".into(), Value::Array(self.geometries1.clone()));
        f.insert("geometries2".into(), Value::Array(self.geometries2.clone()));
        if let Some(ref v) = self.relation_type {
            f.insert("relation".into(), Value::String(v.clone()));
        }
        if let Some(ref v) = self.spatial_relation {
            f.insert("spatialRelation".into(), Value::String(v.clone()));
        }
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Auto-complete polygons.
pub struct AutoCompleteRequest {
    pub polygons: Vec<Value>,
    pub polylines: Vec<Value>,
    pub extra: Map<String, Value>,
}
impl AutoCompleteRequest {
    pub fn new(polygons: Vec<Value>, polylines: Vec<Value>) -> Self {
        Self {
            polygons,
            polylines,
            extra: Map::new(),
        }
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("polygons".into(), Value::Array(self.polygons.clone()));
        f.insert("polylines".into(), Value::Array(self.polylines.clone()));
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Cut a target by a cutter.
pub struct CutRequest {
    pub cutter: Value,
    pub target: Value,
    pub extra: Map<String, Value>,
}
impl CutRequest {
    pub fn new(cutter: Value, target: Value) -> Self {
        Self {
            cutter,
            target,
            extra: Map::new(),
        }
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("cutter".into(), self.cutter.clone());
        f.insert("target".into(), self.target.clone());
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Compute a relation between geometry sets.
pub struct GeneralizeRequest {
    pub geometries: Vec<Value>,
    pub max_deviation: f64,
    pub extra: Map<String, Value>,
}
impl GeneralizeRequest {
    pub fn new(geometries: Vec<Value>, max_deviation: f64) -> Self {
        Self {
            geometries,
            max_deviation,
            extra: Map::new(),
        }
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("geometries".into(), Value::Array(self.geometries.clone()));
        f.insert("maxDeviation".into(), Value::from(self.max_deviation));
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Densify geometries.
pub struct DensifyRequest {
    pub geometries: Vec<Value>,
    pub max_segment_length: Option<f64>,
    pub max_deviation: Option<f64>,
    pub unit: Option<String>,
    pub extra: Map<String, Value>,
}
impl DensifyRequest {
    pub fn new(geometries: Vec<Value>) -> Self {
        Self {
            geometries,
            max_segment_length: None,
            max_deviation: None,
            unit: None,
            extra: Map::new(),
        }
    }
    pub fn max_segment_length(mut self, v: f64) -> Self {
        self.max_segment_length = Some(v);
        self
    }
    pub fn max_deviation(mut self, v: f64) -> Self {
        self.max_deviation = Some(v);
        self
    }
    pub fn unit(mut self, v: impl Into<String>) -> Self {
        self.unit = Some(v.into());
        self
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("geometries".into(), Value::Array(self.geometries.clone()));
        if let Some(v) = self.max_segment_length {
            f.insert("maxSegmentLength".into(), Value::from(v));
        }
        if let Some(v) = self.max_deviation {
            f.insert("maxDeviation".into(), Value::from(v));
        }
        if let Some(ref v) = self.unit {
            f.insert("unit".into(), Value::String(v.clone()));
        }
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Offset geometries.
pub struct OffsetRequest {
    pub geometries: Vec<Value>,
    pub offset_distance: f64,
    pub unit: Option<String>,
    pub join_type: Option<String>,
    pub extra: Map<String, Value>,
}
impl OffsetRequest {
    pub fn new(geometries: Vec<Value>, offset_distance: f64) -> Self {
        Self {
            geometries,
            offset_distance,
            unit: None,
            join_type: None,
            extra: Map::new(),
        }
    }
    pub fn unit(mut self, v: impl Into<String>) -> Self {
        self.unit = Some(v.into());
        self
    }
    pub fn join_type(mut self, v: impl Into<String>) -> Self {
        self.join_type = Some(v.into());
        self
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("geometries".into(), Value::Array(self.geometries.clone()));
        f.insert("offsetDistance".into(), Value::from(self.offset_distance));
        if let Some(ref v) = self.unit {
            f.insert("unit".into(), Value::String(v.clone()));
        }
        if let Some(ref v) = self.join_type {
            f.insert("joinType".into(), Value::String(v.clone()));
        }
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Reshape a geometry.
pub struct ReshapeRequest {
    pub geometry: Value,
    pub reshaper: Value,
    pub extra: Map<String, Value>,
}
impl ReshapeRequest {
    pub fn new(geometry: Value, reshaper: Value) -> Self {
        Self {
            geometry,
            reshaper,
            extra: Map::new(),
        }
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("geometry".into(), self.geometry.clone());
        f.insert("reshaper".into(), self.reshaper.clone());
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Trim or extend polylines.
pub struct TrimExtendRequest {
    pub polylines: Vec<Value>,
    pub trim_extend_to: Value,
    pub extend_distance: Option<f64>,
    pub extra: Map<String, Value>,
}
impl TrimExtendRequest {
    pub fn new(polylines: Vec<Value>, trim_extend_to: Value) -> Self {
        Self {
            polylines,
            trim_extend_to,
            extend_distance: None,
            extra: Map::new(),
        }
    }
    pub fn extend_distance(mut self, v: f64) -> Self {
        self.extend_distance = Some(v);
        self
    }
    pub fn validate(&self) -> Result<(), crate::Error> {
        Ok(())
    }
    pub fn fields(&self) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("polylines".into(), Value::Array(self.polylines.clone()));
        f.insert("trimExtendTo".into(), self.trim_extend_to.clone());
        if let Some(v) = self.extend_distance {
            f.insert("extendDistance".into(), Value::from(v));
        }
        f.extend(self.extra.clone());
        f
    }
    extra_field!();
}
/// Documented parameters for the GeometryServer `buffer` operation.
///
/// # Spatial-reference gotcha (fail-fast guarded)
///
/// ArcGIS buffers in `bufferSR`, which **defaults to the input SR**. If the
/// geometries are in a geographic coordinate system (e.g. WGS84 `4326`, whose
/// units are *degrees*) and no `bufferSR` is given, a distance of `10_000`
/// with `unit: Meter` means *10,000 degrees* - a planet-spanning polygon that
/// the service cannot construct. [`BufferRequest::validate`] rejects that
/// combination up front; set [`BufferRequest::geodesic`] for true meter
/// buffers on geographic input, or [`BufferRequest::buffer_srid`] to project
/// first.
#[derive(Clone, Debug, PartialEq)]
pub struct BufferRequest {
    /// The geometries to buffer.
    pub geometries: Vec<Geometry>,
    /// Buffer distances, in the units implied by `unit`/`bufferSR`/`inSR`.
    pub distances: Vec<f64>,
    /// Linear unit for the distances (`esriMeters`, ...).
    pub unit: Option<LinearUnit>,
    /// SR the buffering happens in. Defaults to the input SR.
    pub buffer_srid: Option<u32>,
    /// SR of the returned geometries. Defaults to `bufferSR`.
    pub out_srid: Option<u32>,
    /// Computes geodesic buffers (true meter distances on the ellipsoid).
    pub geodesic: bool,
    /// Unions all resulting polygons into one.
    pub union: bool,
    /// Documented, version-specific parameters.
    pub extra: Map<String, Value>,
}

impl BufferRequest {
    /// Creates a buffer request for the given geometries and distances.
    ///
    /// # Errors
    /// Rejects empty geometry or distance lists.
    pub fn new(geometries: Vec<Geometry>, distances: Vec<f64>) -> Result<Self, Error> {
        require_non_empty(&geometries, "buffer requires at least one geometry")?;
        require_non_empty(&distances, "buffer requires at least one distance")?;
        Ok(Self {
            geometries,
            distances,
            unit: None,
            buffer_srid: None,
            out_srid: None,
            geodesic: false,
            union: false,
            extra: Map::new(),
        })
    }

    /// Sets the linear unit for the distances.
    pub fn unit(mut self, unit: LinearUnit) -> Self {
        self.unit = Some(unit);
        self
    }

    /// Sets the SR the buffering happens in.
    pub fn buffer_srid(mut self, wkid: u32) -> Self {
        self.buffer_srid = Some(wkid);
        self
    }

    /// Sets the SR of the returned geometries.
    pub fn out_srid(mut self, wkid: u32) -> Self {
        self.out_srid = Some(wkid);
        self
    }

    /// Computes geodesic buffers (true meter distances on the ellipsoid).
    pub fn geodesic(mut self, geodesic: bool) -> Self {
        self.geodesic = geodesic;
        self
    }

    /// Unions all resulting polygons into one.
    pub fn union(mut self, union: bool) -> Self {
        self.union = union;
        self
    }

    /// Validates documented invariants.
    pub fn validate(&self) -> Result<(), Error> {
        require_non_empty(&self.geometries, "buffer requires at least one geometry")?;
        require_non_empty(&self.distances, "buffer requires at least one distance")?;
        Ok(())
    }

    /// Serializes the documented form fields.
    ///
    /// The geometry service uses form-encoded POST with nested objects
    /// JSON-stringified in their fields (matching the Python SDK behavior).
    pub fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert(
            "geometries".to_owned(),
            Value::String(geometry_set_string(&self.geometries)),
        );
        fields.insert(
            "distances".to_owned(),
            Value::String(
                self.distances
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            ),
        );
        if let Some(unit) = &self.unit {
            fields.insert("unit".to_owned(), Value::from(unit.code()));
        }
        if let Some(wkid) = self
            .geometries
            .first()
            .and_then(Geometry::spatial_reference)
        {
            fields.insert("inSR".to_owned(), Value::from(wkid));
        }
        if let Some(wkid) = self.buffer_srid {
            fields.insert("bufferSR".to_owned(), Value::from(wkid));
        }
        if let Some(wkid) = self.out_srid {
            fields.insert("outSR".to_owned(), Value::from(wkid));
        }
        if self.geodesic {
            fields.insert("geodesic".to_owned(), Value::from(true));
        }
        if self.union {
            fields.insert("unionResponseGeometries".to_owned(), Value::from(true));
        }
        fields.extend(self.extra.clone());
        fields
    }

    extra_field!();
}

/// Handle for an ArcGIS GeometryServer REST endpoint.
#[derive(Clone)]
pub struct GeometryService {
    endpoint: RestEndpoint,
}

impl GeometryService {
    /// Creates a GeometryServer handle.
    pub fn new(client: ArcGis, base_url: impl AsRef<str>) -> Self {
        Self {
            endpoint: RestEndpoint::new(client, base_url),
        }
    }

    /// Returns the underlying endpoint.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Retrieves service metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Projects typed geometries between spatial references.
    ///
    /// The input spatial reference is taken from the geometries themselves;
    /// `output_wkid` selects the destination coordinate system.
    pub fn project<T: serde::de::DeserializeOwned>(
        &self,
        geometries: &[Geometry],
        output_wkid: u32,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        let input_wkid = geometries.first().and_then(Geometry::spatial_reference);
        let mut fields = Map::new();
        fields.insert(
            "geometries".to_owned(),
            Value::String(geometry_set_string(geometries)),
        );
        fields.insert("outSR".to_owned(), Value::from(output_wkid));
        if let Some(wkid) = input_wkid {
            fields.insert("inSR".to_owned(), Value::from(wkid));
        }
        let fields = json_fields(&fields);
        let endpoint = self.endpoint.clone();
        async move { endpoint.post_form_json("project", &fields).await }
    }

    /// Buffers typed geometries.
    ///
    /// The request is validated fail-fast before any I/O.
    pub fn buffer<T: serde::de::DeserializeOwned>(
        &self,
        request: &BufferRequest,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        let prepared = match request.validate() {
            Ok(()) => Ok(json_fields(&request.fields())),
            Err(error) => Err(error),
        };
        let endpoint = self.endpoint.clone();
        async move {
            let fields = prepared?;
            endpoint.post_form_json("buffer", &fields).await
        }
    }

    pub fn simplify(
        &self,
        req: &SimplifyRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("simplify", &f).await }
    }

    pub fn union(
        &self,
        req: &UnionRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("union", &f).await }
    }

    pub fn intersect(
        &self,
        req: &IntersectRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("intersect", &f).await }
    }

    pub fn difference(
        &self,
        req: &DifferenceRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("difference", &f).await }
    }

    pub fn convex_hull(
        &self,
        req: &ConvexHullRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("convexHull", &f).await }
    }

    pub fn distance(
        &self,
        req: &DistanceRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("distance", &f).await }
    }

    pub fn lengths(
        &self,
        req: &LengthsRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("lengths", &f).await }
    }

    pub fn areas_and_lengths(
        &self,
        req: &AreasAndLengthsRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("areasAndLengths", &f).await }
    }

    pub fn label_points(
        &self,
        req: &LabelPointsRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("labelPoints", &f).await }
    }

    pub fn relation(
        &self,
        req: &RelationRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("relation", &f).await }
    }

    pub fn auto_complete(
        &self,
        req: &AutoCompleteRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("autoComplete", &f).await }
    }

    pub fn cut(
        &self,
        req: &CutRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("cut", &f).await }
    }

    pub fn densify(
        &self,
        req: &DensifyRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("densify", &f).await }
    }

    pub fn generalize(
        &self,
        req: &GeneralizeRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("generalize", &f).await }
    }

    pub fn offset(
        &self,
        req: &OffsetRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("offset", &f).await }
    }

    pub fn reshape(
        &self,
        req: &ReshapeRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("reshape", &f).await }
    }

    pub fn trim_extend(
        &self,
        req: &TrimExtendRequest,
    ) -> impl Future<Output = Result<Value, crate::Error>> + Send {
        let ep = self.endpoint.clone();
        let f = json_fields(&req.fields());
        async move { ep.post_form_json("trimExtend", &f).await }
    }
}
