use super::{PortalInfo, PortalItem, ServiceReference};

use super::{PortalContent, PortalGroups, PortalServices, PortalUsers};
use crate::{ArcGis, Error, RestEndpoint};

#[derive(Clone, Debug)]
pub struct Portal {
    client: ArcGis,
    base_url: String,
}

impl Portal {
    pub fn new(client: ArcGis, portal_url: impl AsRef<str>) -> Self {
        Self {
            client,
            base_url: format!("{}/sharing/rest", ArcGis::service_url(portal_url.as_ref())),
        }
    }
    pub fn info(&self) -> impl std::future::Future<Output = Result<PortalInfo, Error>> + Send {
        self.client
            .fetch_json(self.client.request(&self.base_url, "portals/self", &[]))
    }
    pub fn services(
        &self,
    ) -> impl std::future::Future<Output = Result<PortalServices, Error>> + Send {
        let c = self.client.clone();
        let i = self.info();
        async move {
            Ok(PortalServices {
                client: c,
                info: i.await?,
            })
        }
    }
    pub fn endpoint(&self) -> RestEndpoint {
        RestEndpoint::new(self.client.clone(), &self.base_url)
    }
    pub fn content(&self) -> PortalContent {
        PortalContent::new(self.client.clone(), &self.base_url)
    }
    pub fn users(&self) -> PortalUsers {
        PortalUsers::new(self.client.clone(), &self.base_url)
    }
    pub fn groups(&self) -> PortalGroups {
        PortalGroups::new(self.client.clone(), &self.base_url)
    }
    pub fn item(&self, id: impl Into<String>) -> super::PortalItemResource {
        self.content().item(id)
    }
    pub fn resolve_service(item: &PortalItem) -> Option<ServiceReference> {
        let url = item.url.clone()?;
        let st = item
            .item_type
            .clone()
            .unwrap_or_else(|| "Unknown".to_owned());
        Some(ServiceReference {
            url,
            service_type: st,
        })
    }
}
