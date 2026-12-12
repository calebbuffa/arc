//! Typed ArcGIS Portal and Server administration resource managers.

use std::future::Future;

use crate::{
    Error, RestEndpoint,
    service::{ServiceOperation, ServiceResource, endpoint_client},
};

endpoint_client!(
    OrganizationAdmin,
    "Handle for an ArcGIS Portal or Enterprise administration REST endpoint."
);

macro_rules! manager {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone)]
        pub struct $name {
            endpoint: RestEndpoint,
        }

        impl $name {
            pub(crate) fn new(endpoint: RestEndpoint) -> Self {
                Self { endpoint }
            }

            /// Returns this manager's endpoint.
            pub fn endpoint(&self) -> &RestEndpoint {
                &self.endpoint
            }

            /// Retrieves manager metadata.
            pub fn metadata<T: serde::de::DeserializeOwned>(
                &self,
            ) -> impl Future<Output = Result<T, Error>> + Send {
                self.endpoint.get_json("", &[])
            }

            /// Returns a child resource.
            pub fn resource(&self, path: &str) -> ServiceResource {
                ServiceResource::new(self.endpoint.child(path))
            }

            /// Returns a named operation.
            pub fn operation(&self, name: &str) -> ServiceOperation {
                ServiceOperation::new(self.endpoint.clone(), name)
            }
        }
    };
}

manager!(
    PortalSecurity,
    "Portal security configuration and policy resources."
);
manager!(
    PortalWebhooks,
    "Portal webhook collection and item resources."
);
manager!(
    ServerMachines,
    "ArcGIS Server machine administration resources."
);
manager!(ServerFederation, "Federated server registration resources.");
manager!(ServerLogs, "ArcGIS Server log administration resources.");
manager!(
    ServerServices,
    "ArcGIS Server service administration resources."
);

impl OrganizationAdmin {
    /// Returns typed Portal security resources.
    pub fn security_manager(&self) -> PortalSecurity {
        PortalSecurity::new(self.endpoint().child("portals/self/security"))
    }

    /// Returns typed Portal webhook resources.
    pub fn webhook_manager(&self) -> PortalWebhooks {
        PortalWebhooks::new(self.endpoint().child("portals/self/webhooks"))
    }

    /// Returns typed ArcGIS Server machine resources.
    pub fn machine_manager(&self) -> ServerMachines {
        ServerMachines::new(self.endpoint().child("machines"))
    }

    /// Returns typed federation resources.
    pub fn federation_manager(&self) -> ServerFederation {
        ServerFederation::new(self.endpoint().child("federation"))
    }

    /// Returns typed ArcGIS Server log resources.
    pub fn log_manager(&self) -> ServerLogs {
        ServerLogs::new(self.endpoint().child("logs"))
    }

    /// Returns typed ArcGIS Server service resources.
    pub fn service_manager(&self) -> ServerServices {
        ServerServices::new(self.endpoint().child("services"))
    }
}

impl PortalSecurity {
    /// Returns security configuration properties.
    pub fn properties(&self) -> ServiceResource {
        self.resource("config")
    }
}

impl PortalWebhooks {
    /// Returns one Portal webhook.
    pub fn webhook(&self, id: impl AsRef<str>) -> ServiceResource {
        self.resource(id.as_ref())
    }
}

impl ServerMachines {
    /// Returns one server machine.
    pub fn machine(&self, name: impl AsRef<str>) -> ServiceResource {
        self.resource(name.as_ref())
    }
}

impl ServerFederation {
    /// Returns the federated server collection.
    pub fn servers(&self) -> ServiceResource {
        self.resource("servers")
    }

    /// Returns one federated server.
    pub fn server(&self, id: impl AsRef<str>) -> ServiceResource {
        self.resource(format!("servers/{}", id.as_ref()).as_str())
    }
}

impl ServerLogs {
    /// Returns the log query operation.
    pub fn query(&self) -> ServiceOperation {
        self.operation("query")
    }

    /// Returns the log settings resource.
    pub fn settings(&self) -> ServiceResource {
        self.resource("settings")
    }
}

impl ServerServices {
    /// Returns one administered ArcGIS Server service.
    pub fn service(&self, name: impl AsRef<str>) -> ServiceResource {
        self.resource(name.as_ref())
    }
}
