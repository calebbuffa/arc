//! Portal connection, content, community, and helper-service APIs.

mod connection;
mod domains;
mod services;

pub use connection::Portal;
pub use domains::{
    ItemSharing, PortalContent, PortalGroup, PortalGroups, PortalItemResource, PortalQuery,
    PortalSearch, PortalSearchRequest, PortalUser, PortalUsers,
};
pub use services::PortalServices;

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value};

// ---- Shared response/value types (from the former `types` module) ----

/// Portal identity and endpoint metadata.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PortalInfo {
    pub id: Option<String>,
    pub name: Option<String>,
    pub portal_name: Option<String>,
    pub portal_hostname: Option<String>,
    pub helper_services: Option<PortalHelperServices>,
}

impl PortalInfo {
    /// Returns the Portal-advertised GeometryServer URL, if configured.
    pub fn geometry_service_url(&self) -> Option<&str> {
        self.helper_services
            .as_ref()?
            .geometry
            .as_ref()?
            .url
            .as_deref()
    }

    /// Returns the first Portal-advertised GeocodeServer URL, if configured.
    pub fn geocode_service_url(&self) -> Option<&str> {
        self.helper_services
            .as_ref()?
            .geocode
            .first()?
            .url
            .as_deref()
    }

    /// Returns the Portal-advertised routing service URL, if configured.
    pub fn routing_service_url(&self) -> Option<&str> {
        self.helper_services
            .as_ref()?
            .routing
            .as_ref()?
            .url
            .as_deref()
    }
}

/// Helper-service endpoints advertised by a Portal installation.
///
/// Fields are optional because Portal administrators choose which services to
/// configure. `extra` retains new helper-service definitions introduced by
/// newer Portal releases.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PortalHelperServices {
    pub geometry: Option<HelperService>,
    #[serde(default)]
    pub geocode: Vec<HelperService>,
    pub routing: Option<HelperService>,
    pub routing_utilities: Option<HelperService>,
    pub async_geocode: Option<HelperService>,
    pub analysis: Option<HelperService>,
    pub geoenrichment: Option<HelperService>,
    pub print_task: Option<HelperService>,
    pub elevation: Option<HelperService>,
    pub elevation_sync: Option<HelperService>,
    pub ai_utility_services: Option<AiUtilityServices>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Organization-configured ArcGIS AI utility-service endpoints.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct AiUtilityServices {
    pub url: Option<String>,
    #[serde(default)]
    pub api: BTreeMap<String, String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A Portal helper-service definition.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct HelperService {
    pub url: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Portal item metadata sufficient to discover its REST service.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PortalItem {
    pub id: String,
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub item_type: Option<String>,
    pub owner: Option<String>,
    pub snippet: Option<String>,
    pub url: Option<String>,
    /// Item creation time, in milliseconds since the Unix epoch.
    pub created: Option<i64>,
    /// Item modification time, in milliseconds since the Unix epoch.
    pub modified: Option<i64>,
    /// Documented, version-specific response fields.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ServiceReference {
    pub url: String,
    pub service_type: String,
}
