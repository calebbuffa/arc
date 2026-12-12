//! ArcGIS FeatureService discovery, query, edit, and administration APIs.

mod admin;
mod service;

pub use admin::{
    BinsRequest, CalculateRequest, CalculateResponse, FeatureLayerAnalysis, FeatureServiceAdmin,
    FeatureServiceReplicas, FeatureWebhooks, RelatedRecordGroup, RelatedRecordsRequest,
    RelatedRecordsResponse, TopFeaturesRequest, TopFilter, ValidateSqlRequest, ValidateSqlResponse,
};
pub use service::{
    ApplyEditsRequest, ApplyEditsResponse, AttachmentFilter, AttachmentGroup, AttachmentGroups,
    AttachmentInfo, AttachmentManager, AttachmentQuery, CreateReplicaRequest, EditResult,
    FeatureCollections, FeatureLayer, FeatureQuery, FeatureService, ObjectIdsResponse,
    QueryRequest, SynchronizeReplicaRequest,
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::geometry::{Geometry, GeometryType, SpatialReference};

#[derive(Clone, Debug, PartialEq)]
pub enum FieldType {
    Blob,
    Date,
    Double,
    Geometry,
    GlobalID,
    GUID,
    Integer,
    OID,
    Raster,
    Single,
    SmallInteger,
    String,
    XML,
}

impl FieldType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Blob => "esriFieldTypeBlob",
            Self::Date => "esriFieldTypeDate",
            Self::Double => "esriFieldTypeDouble",
            Self::Geometry => "esriFieldTypeGeometry",
            Self::GlobalID => "esriFieldTypeGlobalID",
            Self::GUID => "esriFieldTypeGUID",
            Self::Integer => "esriFieldTypeInteger",
            Self::OID => "esriFieldTypeOID",
            Self::Raster => "esriFieldTypeRaster",
            Self::Single => "esriFieldTypeSingle",
            Self::SmallInteger => "esriFieldTypeSmallInteger",
            Self::String => "esriFieldTypeString",
            Self::XML => "esriFieldTypeXML",
        }
    }

    pub fn try_from_str(s: &str) -> Option<Self> {
        match s {
            "esriFieldTypeBlob" => Some(Self::Blob),
            "esriFieldTypeDate" => Some(Self::Date),
            "esriFieldTypeDouble" => Some(Self::Double),
            "esriFieldTypeGeometry" => Some(Self::Geometry),
            "esriFieldTypeGlobalID" => Some(Self::GlobalID),
            "esriFieldTypeGUID" => Some(Self::GUID),
            "esriFieldTypeInteger" => Some(Self::Integer),
            "esriFieldTypeOID" => Some(Self::OID),
            "esriFieldTypeRaster" => Some(Self::Raster),
            "esriFieldTypeSingle" => Some(Self::Single),
            "esriFieldTypeSmallInteger" => Some(Self::SmallInteger),
            "esriFieldTypeString" => Some(Self::String),
            "esriFieldTypeXML" => Some(Self::XML),
            _ => None,
        }
    }
}

impl Serialize for FieldType {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Blob => serializer.serialize_str("esriFieldTypeBlob"),
            Self::Date => serializer.serialize_str("esriFieldTypeDate"),
            Self::Double => serializer.serialize_str("esriFieldTypeDouble"),
            Self::Geometry => serializer.serialize_str("esriFieldTypeGeometry"),
            Self::GlobalID => serializer.serialize_str("esriFieldTypeGlobalID"),
            Self::GUID => serializer.serialize_str("esriFieldTypeGUID"),
            Self::Integer => serializer.serialize_str("esriFieldTypeInteger"),
            Self::OID => serializer.serialize_str("esriFieldTypeOID"),
            Self::Raster => serializer.serialize_str("esriFieldTypeRaster"),
            Self::Single => serializer.serialize_str("esriFieldTypeSingle"),
            Self::SmallInteger => serializer.serialize_str("esriFieldTypeSmallInteger"),
            Self::String => serializer.serialize_str("esriFieldTypeString"),
            Self::XML => serializer.serialize_str("esriFieldTypeXML"),
        }
    }
}

impl<'de> Deserialize<'de> for FieldType {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let s = String::deserialize(deserializer)?;
        if let Some(ft) = Self::try_from_str(&s) {
            Ok(ft)
        } else {
            Err(D::Error::custom("unrecognized esri field type"))
        }
    }
}

/// One feature: attributes plus optional geometry.
///
/// `A` is the attributes type - use the default `Map<String, Value>` for raw,
/// lossless access, or supply your own `Deserialize` struct matching the
/// layer's schema (the layer defines its own attribute fields; arcrst cannot
/// know them).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Feature<A = Map<String, Value>> {
    pub attributes: A,
    pub geometry: Option<Geometry>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One field description in a feature set.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct FieldSummary {
    pub name: String,
    #[serde(rename = "type")]
    pub field_type: Option<FieldType>,
    pub alias: Option<String>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Typed, lossless ArcGIS feature-set JSON.
///
/// `A` is the per-feature attributes type: the default `Map<String, Value>`
/// keeps attributes raw, or supply your own `Deserialize` struct matching the
/// layer schema. Known envelope fields are typed; every field the service
/// adds is retained in [`FeatureSet::extra`], so deserializing never drops
/// data.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FeatureSet<A = Map<String, Value>> {
    pub object_id_field_name: Option<String>,
    pub geometry_type: Option<GeometryType>,
    pub spatial_reference: Option<SpatialReference>,
    pub features: Vec<Feature<A>>,
    #[serde(default)]
    pub fields: Vec<FieldSummary>,
    pub exceeded_transfer_limit: Option<bool>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl<A: serde::de::DeserializeOwned> crate::service::Page for FeatureSet<A> {
    fn exceeded(&self) -> bool {
        self.exceeded_transfer_limit.unwrap_or(false)
    }

    fn merge(&mut self, page: Self) {
        self.features.extend(page.features);
        self.exceeded_transfer_limit = page.exceeded_transfer_limit;
    }
}

/// SQL dialects accepted by `validateSQL` and `calculate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SqlFormat {
    /// Portable ArcGIS SQL (`standard`).
    Standard,
    /// The backing store's native SQL (`native`).
    Native,
}

impl SqlFormat {
    /// The Esri wire value.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Native => "native",
        }
    }

    pub fn try_from_str(s: &str) -> Option<Self> {
        match s {
            "standard" => Some(Self::Standard),
            "native" => Some(Self::Native),
            _ => None,
        }
    }
}

/// Portal search result sort direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortOrder {
    /// Ascending.
    Asc,
    /// Descending.
    Desc,
}

impl SortOrder {
    /// The Esri wire value.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Asc => "asc",
            Self::Desc => "desc",
        }
    }

    pub fn try_from_str(s: &str) -> Option<Self> {
        match s {
            "asc" => Some(Self::Asc),
            "desc" => Some(Self::Desc),
            _ => None,
        }
    }
}
