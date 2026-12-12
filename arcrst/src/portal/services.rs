use super::{HelperService, PortalHelperServices, PortalInfo};

use crate::{
    Ai, ArcGis,
    analysis::{
        GeoEnrichmentService, GeocodeService, GeometryService, GeoprocessingService,
        GeoprocessingTask, NetworkAnalysis,
    },
    enterprise::UtilityService,
};

#[derive(Clone)]
pub struct PortalServices {
    pub(crate) client: ArcGis,
    pub(crate) info: PortalInfo,
}
impl PortalServices {
    pub fn geometry(&self) -> Option<GeometryService> {
        self.info
            .geometry_service_url()
            .map(|url| GeometryService::new(self.client.clone(), url))
    }
    pub fn geocode(&self) -> Option<GeocodeService> {
        self.info
            .geocode_service_url()
            .map(|url| GeocodeService::new(self.client.clone(), url))
    }
    pub fn routing(&self) -> Option<NetworkAnalysis> {
        self.info
            .routing_service_url()
            .map(|url| NetworkAnalysis::new(self.client.clone(), url))
    }
    pub fn geoenrichment(&self) -> Option<GeoEnrichmentService> {
        self.info
            .helper_services
            .as_ref()?
            .geoenrichment
            .as_ref()?
            .url
            .as_deref()
            .map(|url| GeoEnrichmentService::new(self.client.clone(), url))
    }
    pub fn analysis(&self) -> Option<GeoprocessingService> {
        self.he(|s| s.analysis.as_ref())
            .map(GeoprocessingService::from_endpoint)
    }
    pub fn print_task(&self) -> Option<GeoprocessingTask> {
        self.he(|s| s.print_task.as_ref())
            .map(GeoprocessingTask::from_endpoint)
    }
    pub fn elevation(&self) -> Option<UtilityService> {
        self.he(|s| s.elevation.as_ref())
            .map(UtilityService::from_endpoint)
    }
    pub fn elevation_sync(&self) -> Option<UtilityService> {
        self.he(|s| s.elevation_sync.as_ref())
            .map(UtilityService::from_endpoint)
    }
    pub fn async_geocode(&self) -> Option<GeoprocessingTask> {
        self.he(|s| s.async_geocode.as_ref())
            .map(GeoprocessingTask::from_endpoint)
    }
    pub fn ai(&self) -> Option<Ai> {
        let s = self
            .info
            .helper_services
            .as_ref()?
            .ai_utility_services
            .as_ref()?;
        Some(Ai::new(self.client.clone(), s.url.clone()?, s.api.clone()))
    }
    pub fn routing_utilities(&self) -> Option<GeoprocessingService> {
        self.he(|s| s.routing_utilities.as_ref())
            .map(GeoprocessingService::from_endpoint)
    }
    pub fn info(&self) -> &PortalInfo {
        &self.info
    }
    fn he(
        &self,
        sel: impl FnOnce(&PortalHelperServices) -> Option<&HelperService>,
    ) -> Option<crate::RestEndpoint> {
        sel(self.info.helper_services.as_ref()?)?
            .url
            .as_deref()
            .map(|url| crate::RestEndpoint::new(self.client.clone(), url))
    }
}
