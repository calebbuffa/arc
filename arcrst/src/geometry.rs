//! ArcGIS geometry value types: spatial references, extents, geometries,
//! and measurement units.
//!
//! Types serialize to the Esri wire format. `SpatialReference` omits `null`
//! fields (`skip_serializing_if`); geometry-service responses omit
//! per-geometry `spatialReference` and `geometryType`, so those are `Option`
//! on the response side. `LinearUnit` serializes to numeric Esri codes
//! (9001 = meter); `GeometryType` to wire strings (`esriGeometryPoint`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An ArcGIS spatial reference.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpatialReference {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wkid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_wkid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wkt: Option<String>,
}

/// A rectangular extent in its declared spatial reference.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Extent {
    pub xmin: f64,
    pub ymin: f64,
    pub xmax: f64,
    pub ymax: f64,
    #[serde(rename = "spatialReference", skip_serializing_if = "Option::is_none")]
    pub spatial_reference: Option<SpatialReference>,
}

/// An ArcGIS point geometry.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub z: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub m: Option<f64>,
    #[serde(rename = "spatialReference", skip_serializing_if = "Option::is_none")]
    pub spatial_reference: Option<SpatialReference>,
}

impl Point {
    /// Creates a point without a declared spatial reference.
    pub fn new(x: f64, y: f64) -> Self {
        Self {
            x,
            y,
            z: None,
            m: None,
            spatial_reference: None,
        }
    }

    /// Declares the point's WKID.
    pub fn with_wkid(mut self, wkid: u32) -> Self {
        self.spatial_reference = Some(SpatialReference {
            wkid: Some(wkid),
            latest_wkid: None,
            wkt: None,
        });
        self
    }
}

/// The geometry-type discriminators used by ArcGIS geometry service
/// operations (`buffer`, `project`, etc.), such as `esriGeometryPoint`.
///
/// Serializes to/from the Esri wire values (`esriGeometryPoint`, etc.).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeometryType {
    /// `esriGeometryPoint`
    Point,
    /// `esriGeometryMultipoint`
    Multipoint,
    /// `esriGeometryPolyline`
    Polyline,
    /// `esriGeometryPolygon`
    Polygon,
    /// `esriGeometryEnvelope`
    Envelope,
}

impl Serialize for GeometryType {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for GeometryType {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::try_from_str(&s)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown geometry type: {s}")))
    }
}

impl GeometryType {
    /// The Esri wire value.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Point => "esriGeometryPoint",
            Self::Multipoint => "esriGeometryMultipoint",
            Self::Polyline => "esriGeometryPolyline",
            Self::Polygon => "esriGeometryPolygon",
            Self::Envelope => "esriGeometryEnvelope",
        }
    }

    pub fn try_from_str(s: &str) -> Option<Self> {
        match s {
            "esriGeometryPoint" => Some(Self::Point),
            "esriGeometryMultipoint" => Some(Self::Multipoint),
            "esriGeometryPolyline" => Some(Self::Polyline),
            "esriGeometryPolygon" => Some(Self::Polygon),
            "esriGeometryEnvelope" => Some(Self::Envelope),
            _ => None,
        }
    }
}

/// A typed, serializable ArcGIS geometry.
///
/// Every variant serializes to the exact ArcGIS REST geometry JSON the
/// services expect, so requests are built in code instead of hand-written
/// `json!` blobs. Feature *responses* still carry geometry as
/// geometry JSON, which applications interpret with their own
/// geometry library.
#[derive(Clone, Debug, PartialEq)]
pub enum Geometry {
    /// A single point.
    Point(Point),
    /// A multipoint.
    Multipoint(Multipoint),
    /// A polyline.
    Polyline(Polyline),
    /// A polygon.
    Polygon(Polygon),
    /// A rectangular extent.
    Envelope(Extent),
}

impl Geometry {
    /// The WKID declared by this geometry, if any.
    pub fn spatial_reference(&self) -> Option<u32> {
        match self {
            Geometry::Point(point) => point.spatial_reference.as_ref()?.wkid,
            Geometry::Multipoint(m) => m.spatial_reference.as_ref()?.wkid,
            Geometry::Polyline(p) => p.spatial_reference.as_ref()?.wkid,
            Geometry::Polygon(p) => p.spatial_reference.as_ref()?.wkid,
            Geometry::Envelope(extent) => extent.spatial_reference.as_ref()?.wkid,
        }
    }

    /// The geometry type as a typed enum value.
    pub fn r#type(&self) -> GeometryType {
        match self {
            Geometry::Point(_) => GeometryType::Point,
            Geometry::Multipoint(_) => GeometryType::Multipoint,
            Geometry::Polyline(_) => GeometryType::Polyline,
            Geometry::Polygon(_) => GeometryType::Polygon,
            Geometry::Envelope(_) => GeometryType::Envelope,
        }
    }

    /// Serializes to ArcGIS geometry JSON.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("geometry serializes")
    }
}

impl Serialize for Geometry {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Geometry::Point(point) => point.serialize(serializer),
            Geometry::Multipoint(m) => m.serialize(serializer),
            Geometry::Polyline(p) => p.serialize(serializer),
            Geometry::Polygon(p) => p.serialize(serializer),
            Geometry::Envelope(extent) => extent.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Geometry {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let value = serde_json::Value::deserialize(deserializer)?;
        if value.get("x").is_some() && value.get("y").is_some() {
            return Ok(Geometry::Point(
                serde_json::from_value(value).map_err(D::Error::custom)?,
            ));
        }
        if value.get("points").is_some() {
            return Ok(Geometry::Multipoint(
                serde_json::from_value(value).map_err(D::Error::custom)?,
            ));
        }
        if value.get("paths").is_some() {
            return Ok(Geometry::Polyline(
                serde_json::from_value(value).map_err(D::Error::custom)?,
            ));
        }
        if value.get("rings").is_some() {
            return Ok(Geometry::Polygon(
                serde_json::from_value(value).map_err(D::Error::custom)?,
            ));
        }
        if value.get("xmin").is_some() && value.get("ymax").is_some() {
            return Ok(Geometry::Envelope(
                serde_json::from_value(value).map_err(D::Error::custom)?,
            ));
        }
        Err(D::Error::custom("unrecognized geometry JSON shape"))
    }
}

/// A multipoint geometry.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Multipoint {
    /// The points, `[x, y]` pairs.
    pub points: Vec<[f64; 2]>,
    /// The spatial reference.
    #[serde(rename = "spatialReference", skip_serializing_if = "Option::is_none")]
    pub spatial_reference: Option<SpatialReference>,
}

impl Multipoint {
    /// Creates a multipoint.
    pub fn new(points: Vec<[f64; 2]>, wkid: u32) -> Self {
        Self {
            points,
            spatial_reference: Some(SpatialReference::from_wkid(wkid)),
        }
    }

    /// The spatial-reference WKID.
    pub fn wkid(&self) -> u32 {
        self.spatial_reference
            .as_ref()
            .and_then(|sr| sr.wkid)
            .unwrap_or(0)
    }
}

/// A polyline geometry with one or more paths.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Polyline {
    /// The paths, each a sequence of `[x, y]` pairs.
    pub paths: Vec<Vec<[f64; 2]>>,
    /// The spatial reference.
    #[serde(rename = "spatialReference", skip_serializing_if = "Option::is_none")]
    pub spatial_reference: Option<SpatialReference>,
}

impl Polyline {
    /// Creates a polyline from one or more paths.
    pub fn new(paths: Vec<Vec<[f64; 2]>>, wkid: u32) -> Self {
        Self {
            paths,
            spatial_reference: Some(SpatialReference::from_wkid(wkid)),
        }
    }

    /// The spatial-reference WKID.
    pub fn wkid(&self) -> u32 {
        self.spatial_reference
            .as_ref()
            .and_then(|sr| sr.wkid)
            .unwrap_or(0)
    }
}

/// A polygon geometry with one or more rings.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Polygon {
    /// The rings, each a sequence of `[x, y]` pairs.
    pub rings: Vec<Vec<[f64; 2]>>,
    /// The spatial reference.
    #[serde(rename = "spatialReference", skip_serializing_if = "Option::is_none")]
    pub spatial_reference: Option<SpatialReference>,
}

impl Polygon {
    /// Creates a polygon, automatically closing each ring (ArcGIS requires the
    /// first and last vertex of a ring to coincide).
    pub fn new(rings: Vec<Vec<[f64; 2]>>, wkid: u32) -> Self {
        let rings = rings
            .into_iter()
            .map(|mut ring| {
                if let (Some(first), Some(last)) = (ring.first().copied(), ring.last().copied()) {
                    if first != last {
                        ring.push(first);
                    }
                }
                ring
            })
            .collect();
        Self {
            rings,
            spatial_reference: Some(SpatialReference::from_wkid(wkid)),
        }
    }

    /// The spatial-reference WKID.
    pub fn wkid(&self) -> u32 {
        self.spatial_reference
            .as_ref()
            .and_then(|sr| sr.wkid)
            .unwrap_or(0)
    }
}

/// Linear distance units accepted by geometry and measurement operations.
///
/// Serializes to Esri's numeric unit codes (e.g. `9001` for meters).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinearUnit {
    /// `1025` - esriMillimeters
    Millimeter,
    /// `1033` - esriCentimeters
    Centimeter,
    /// `109005` - esriDecimeters
    Decimeter,
    /// `9001` - esriMeters
    Meter,
    /// `109003` - esriKilometers
    Kilometer,
    /// `109008` - esriInches
    Inch,
    /// `9002` - esriFeet
    Foot,
    /// `109001` - esriYards
    Yard,
    /// `9093` - esriMiles
    Mile,
    /// `109037` - esriNauticalMiles
    NauticalMile,
}

impl LinearUnit {
    /// The Esri numeric unit code.
    pub fn code(&self) -> u32 {
        match self {
            Self::Millimeter => 1025,
            Self::Centimeter => 1033,
            Self::Decimeter => 109005,
            Self::Meter => 9001,
            Self::Kilometer => 109003,
            Self::Inch => 109008,
            Self::Foot => 9002,
            Self::Yard => 109001,
            Self::Mile => 9093,
            Self::NauticalMile => 109037,
        }
    }

    /// The Esri wire string name (e.g. `esriMeters`).
    pub fn name(&self) -> &'static str {
        match self {
            Self::Millimeter => "esriMillimeters",
            Self::Centimeter => "esriCentimeters",
            Self::Decimeter => "esriDecimeters",
            Self::Meter => "esriMeters",
            Self::Kilometer => "esriKilometers",
            Self::Inch => "esriInches",
            Self::Foot => "esriFeet",
            Self::Yard => "esriYards",
            Self::Mile => "esriMiles",
            Self::NauticalMile => "esriNauticalMiles",
        }
    }
}

impl Serialize for LinearUnit {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u32(self.code())
    }
}

impl LinearUnit {
    /// Parses an Esri numeric unit code.
    pub fn try_from_code(code: u32) -> Option<Self> {
        match code {
            1025 => Some(Self::Millimeter),
            1033 => Some(Self::Centimeter),
            109005 => Some(Self::Decimeter),
            9001 => Some(Self::Meter),
            109003 => Some(Self::Kilometer),
            109008 => Some(Self::Inch),
            9002 => Some(Self::Foot),
            109001 => Some(Self::Yard),
            9093 => Some(Self::Mile),
            109037 => Some(Self::NauticalMile),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for LinearUnit {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = u32::deserialize(deserializer)?;
        Self::try_from_code(code)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown linear unit code: {code}")))
    }
}

/// Area units accepted by geometry measurement operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaUnit {
    /// `esriSquareMeters`
    SquareMeters,
    /// `esriSquareKilometers`
    SquareKilometers,
    /// `esriSquareFeet`
    SquareFeet,
    /// `esriSquareYards`
    SquareYards,
    /// `esriSquareMiles`
    SquareMiles,
    /// `esriAcres`
    Acres,
    /// `esriHectares`
    Hectares,
}

impl AreaUnit {
    /// The Esri wire value.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::SquareMeters => "esriSquareMeters",
            Self::SquareKilometers => "esriSquareKilometers",
            Self::SquareFeet => "esriSquareFeet",
            Self::SquareYards => "esriSquareYards",
            Self::SquareMiles => "esriSquareMiles",
            Self::Acres => "esriAcres",
            Self::Hectares => "esriHectares",
        }
    }
}

/// How a geometry operation computes lengths and areas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalculationType {
    /// Planar (`planar`) - in the coordinate system of the geometries.
    Planar,
    /// Geodesic (`geodesic`) - on the ellipsoid.
    Geodesic,
    /// Preserve shape (`preserveShape`).
    PreserveShape,
}

impl CalculationType {
    /// The Esri wire value.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Planar => "planar",
            Self::Geodesic => "geodesic",
            Self::PreserveShape => "preserveShape",
        }
    }
}

/// A time range or instant for time-enabled service queries, in milliseconds
/// since the Unix epoch.
///
/// Serializes to ArcGIS's `time` parameter: a single value for an instant,
/// `start,end` for a range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeExtent {
    /// Range start, in milliseconds since the Unix epoch.
    pub start: Option<i64>,
    /// Range end, in milliseconds since the Unix epoch.
    pub end: Option<i64>,
}

impl TimeExtent {
    /// A single instant.
    pub fn instant(milliseconds: i64) -> Self {
        Self {
            start: Some(milliseconds),
            end: Some(milliseconds),
        }
    }

    /// A range.
    pub fn range(start: i64, end: i64) -> Self {
        Self {
            start: Some(start),
            end: Some(end),
        }
    }

    /// The ArcGIS `time` parameter value.
    pub fn to_query(&self) -> String {
        match (self.start, self.end) {
            (Some(s), Some(e)) if s == e => s.to_string(),
            (Some(s), Some(e)) => format!("{s},{e}"),
            (Some(s), None) => s.to_string(),
            (None, Some(e)) => format!("null,{e}"),
            (None, None) => "null".to_owned(),
        }
    }
}

impl SpatialReference {
    /// Creates a spatial reference from a WKID.
    pub fn from_wkid(wkid: u32) -> Self {
        Self {
            wkid: Some(wkid),
            latest_wkid: None,
            wkt: None,
        }
    }
}

#[cfg(test)]
mod geometry_tests {
    use super::*;

    #[test]
    fn point_round_trips() {
        let point = Point::new(-117.19, 34.05).with_wkid(4326);
        let json = serde_json::to_value(&point).unwrap();
        assert_eq!(json["x"], -117.19);
        assert_eq!(json["spatialReference"]["wkid"], 4326);
        let back: Point = serde_json::from_value(json).unwrap();
        assert_eq!(back, point);
    }

    #[test]
    fn polygon_round_trips_and_closes_rings() {
        let open_ring = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]];
        let polygon = Polygon::new(vec![open_ring], 4326);
        let json = serde_json::to_value(&polygon).unwrap();
        assert_eq!(json["spatialReference"]["wkid"], 4326);
        let back: Polygon = serde_json::from_value(json).unwrap();
        assert_eq!(back, polygon);
        assert_eq!(back.rings[0].first(), back.rings[0].last());
    }

    #[test]
    fn polyline_and_multipoint_round_trip() {
        let polyline = Polyline::new(vec![vec![[0.0, 0.0], [1.0, 1.0]]], 3857);
        let json = serde_json::to_value(&polyline).unwrap();
        let back: Polyline = serde_json::from_value(json).unwrap();
        assert_eq!(back, polyline);

        let multipoint = Multipoint::new(vec![[1.0, 2.0], [3.0, 4.0]], 4326);
        let json = serde_json::to_value(&multipoint).unwrap();
        let back: Multipoint = serde_json::from_value(json).unwrap();
        assert_eq!(back, multipoint);
    }

    #[test]
    fn geometry_sniffs_wire_shape() {
        let point: Geometry = serde_json::from_value(serde_json::json!({
            "x": 1.0, "y": 2.0, "spatialReference": {"wkid": 4326}
        }))
        .unwrap();
        assert!(matches!(point, Geometry::Point(_)));

        let polygon: Geometry = serde_json::from_value(serde_json::json!({
            "rings": [[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 0.0]]],
            "spatialReference": {"wkid": 4326}
        }))
        .unwrap();
        assert!(matches!(polygon, Geometry::Polygon(_)));

        let envelope: Geometry = serde_json::from_value(serde_json::json!({
            "xmin": 0.0, "ymin": 0.0, "xmax": 1.0, "ymax": 1.0,
            "spatialReference": {"wkid": 4326}
        }))
        .unwrap();
        assert!(matches!(envelope, Geometry::Envelope(_)));
    }

    #[test]
    fn geometry_round_trips_through_enum() {
        let polygon = Geometry::Polygon(Polygon::new(
            vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
            4326,
        ));
        let json = serde_json::to_value(&polygon).unwrap();
        let back: Geometry = serde_json::from_value(json).unwrap();
        assert_eq!(back, polygon);
    }

    #[test]
    fn rejects_non_geometry_objects() {
        assert!(
            serde_json::from_value::<Geometry>(serde_json::json!({
                "foo": "bar"
            }))
            .is_err()
        );
        assert!(serde_json::from_value::<Geometry>(serde_json::json!(42)).is_err());
    }

    #[test]
    fn point_to_value_no_null_spatial_reference() {
        let point = Point::new(-117.1956, 34.0572).with_wkid(4326);
        let json = Geometry::Point(point).to_value();
        let sr = &json["spatialReference"];
        // Must NOT contain null fields - ArcGIS rejects them.
        assert_eq!(sr["wkid"], 4326);
        assert!(
            sr.get("latestWkid").is_none(),
            "latestWkid should be absent, not null"
        );
        assert!(sr.get("wkt").is_none(), "wkt should be absent, not null");
        // Verify the string representation (what json_fields sends) also has no nulls.
        let s = serde_json::to_string(&json).unwrap();
        assert!(
            !s.contains("null"),
            "geometry JSON must not contain nulls: {s}"
        );
    }

    #[test]
    fn geometry_type_serializes_to_wire_value() {
        assert_eq!(
            serde_json::to_value(GeometryType::Point).unwrap(),
            "esriGeometryPoint"
        );
        assert_eq!(
            serde_json::to_value(GeometryType::Polygon).unwrap(),
            "esriGeometryPolygon"
        );
        let back: GeometryType =
            serde_json::from_value(serde_json::json!("esriGeometryPolyline")).unwrap();
        assert_eq!(back, GeometryType::Polyline);
    }

    #[test]
    fn linear_unit_serializes_to_numeric_code() {
        assert_eq!(serde_json::to_value(LinearUnit::Meter).unwrap(), 9001);
        assert_eq!(serde_json::to_value(LinearUnit::Foot).unwrap(), 9002);
        let back: LinearUnit = serde_json::from_value(serde_json::json!(9001)).unwrap();
        assert_eq!(back, LinearUnit::Meter);
    }
}
