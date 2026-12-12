//! Shared ArcGIS REST service plumbing: generic endpoint handles, named
//! operations, and resource references.

use std::future::Future;

use serde_json::{Map, Value};

use crate::{ArcGis, ArcGisJob, Error, Json, RestEndpoint, job::json_fields};

/// Declares a service handle rooted at an explicit REST service URL.
macro_rules! endpoint_client {
    ($name:ident, $description:literal) => {
        #[doc = $description]
        #[derive(Clone)]
        pub struct $name {
            endpoint: $crate::RestEndpoint,
        }

        impl $name {
            /// Creates a handle rooted at the service's REST endpoint.
            pub fn new(client: $crate::ArcGis, base_url: impl AsRef<str>) -> Self {
                Self {
                    endpoint: $crate::RestEndpoint::new(client, base_url),
                }
            }

            /// Returns the underlying explicit endpoint for all documented operations.
            pub fn endpoint(&self) -> &$crate::RestEndpoint {
                &self.endpoint
            }

            /// Retrieves root service metadata.
            pub fn metadata(
                &self,
            ) -> impl Future<Output = Result<$crate::Json, $crate::Error>> + Send {
                self.endpoint.get_json("", &[])
            }
        }
    };
}
pub(crate) use endpoint_client;

/// Implements `extra_field` on a typed request struct that owns an
/// `extra: Map<String, Value>` escape hatch.
macro_rules! extra_field {
    () => {
        /// Adds one documented, version-specific service parameter.
        pub fn extra_field(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
            self.extra.insert(name.into(), value.into());
            self
        }
    };
}
pub(crate) use extra_field;

/// Generates fluent setters that assign a plain field value.
macro_rules! plain_setters {
    ($($method:ident => $field:ident : $ty:ty),+ $(,)?) => {
        $(
            /// Sets this documented request parameter.
            pub fn $method(mut self, value: $ty) -> Self {
                self.$field = value;
                self
            }
        )+
    };
}
pub(crate) use plain_setters;

/// Generates fluent setters for `Option<T>` request fields.
macro_rules! opt_setters {
    ($($method:ident => $field:ident : $ty:ty),+ $(,)?) => {
        $(
            /// Sets this documented request parameter.
            pub fn $method(mut self, value: $ty) -> Self {
                self.$field = Some(value);
                self
            }
        )+
    };
}
pub(crate) use opt_setters;

/// Generates fluent setters for `Option<String>` request fields.
macro_rules! opt_string_setters {
    ($($method:ident => $field:ident),+ $(,)?) => {
        $(
            /// Sets this documented request parameter.
            pub fn $method(mut self, value: impl Into<String>) -> Self {
                self.$field = Some(value.into());
                self
            }
        )+
    };
}
pub(crate) use opt_string_setters;

/// Generates fluent setters for `Option<[f64; 2]>` request fields.
macro_rules! pixel_size_setters {
    ($($method:ident => $field:ident),+ $(,)?) => {
        $(
            /// Sets this documented request parameter.
            pub fn $method(mut self, width: f64, height: f64) -> Self {
                self.$field = Some([width, height]);
                self
            }
        )+
    };
}
pub(crate) use pixel_size_setters;

/// Rejects empty or whitespace-only required text parameters.
pub(crate) fn require_text(value: &str, message: &'static str) -> Result<(), Error> {
    if value.trim().is_empty() {
        Err(Error::InvalidRequest(message))
    } else {
        Ok(())
    }
}

/// Rejects JSON values that are not objects where ArcGIS requires a geometry,
/// record-set, or edits object.
pub(crate) fn require_object(value: &Value, message: &'static str) -> Result<(), Error> {
    if value.is_object() {
        Ok(())
    } else {
        Err(Error::InvalidRequest(message))
    }
}

/// Rejects empty required collections.
pub(crate) fn require_non_empty<T>(items: &[T], message: &'static str) -> Result<(), Error> {
    if items.is_empty() {
        Err(Error::InvalidRequest(message))
    } else {
        Ok(())
    }
}

/// Validates a map/imagery export bounding box and pixel size.
pub(crate) fn validate_export(bbox: &[f64; 4], size: &[u32; 2], format: &str) -> Result<(), Error> {
    if !(bbox[0] < bbox[2] && bbox[1] < bbox[3]) {
        return Err(Error::InvalidRequest(
            "export bbox must satisfy xmin < xmax and ymin < ymax",
        ));
    }
    if !bbox.iter().all(|value| value.is_finite()) {
        return Err(Error::InvalidRequest(
            "export bbox coordinates must be finite",
        ));
    }
    if size[0] == 0 || size[1] == 0 {
        return Err(Error::InvalidRequest(
            "export size width and height must be greater than zero",
        ));
    }
    require_text(format, "export format must not be empty")
}

/// A response page that knows whether more pages exist and how to absorb them.
///
/// Implemented by the typed paged responses (`FeatureSet`,
/// `PortalSearchResponse`, `AttachmentGroups`). `merge` keeps this crate's
/// pagination lossless: page fields other than the record list are adopted
/// from the newest page.
pub trait Page: serde::de::DeserializeOwned {
    /// Returns `true` when the service reported more pages.
    fn exceeded(&self) -> bool;

    /// Appends `page`'s records and adopts its paging fields.
    fn merge(&mut self, page: Self);
}

/// A stateful handle that can fetch one page and derive the handle for the
/// next page.
///
/// Each ArcGIS pagination scheme (result offsets, `nextStart`, record IDs)
/// implements this once; [`Paged`] owns the shared fetch-and-collect loop.
pub trait Pager: Clone {
    /// The typed response page this handle yields.
    type Page: Page;

    /// Fetches one page at the handle's current position.
    fn fetch_page(&self) -> impl Future<Output = Result<Self::Page, Error>> + Send;

    /// Derives the handle for the next page, or `None` when the service did
    /// not provide continuation information.
    fn next_page(&self, page: &Self::Page) -> Option<Self>;
}

/// A generic paged operation handle.
///
/// Consolidates the shared paging loop: [`Paged::page`] fetches one page and
/// [`Paged::collect`] fetches every page up to the configured limit, merging
/// them into one response.
///
/// ```
/// use arcrst::service::Paged;
/// # use arcrst::service::{Page, Pager};
/// # #[derive(Clone)]
/// # struct Query;
/// # impl Pager for Query {
/// #     type Page = arcrst::feature::FeatureSet;
/// #     async fn fetch_page(&self) -> Result<Self::Page, arcrst::error::Error> { unimplemented!() }
/// #     fn next_page(&self, page: &Self::Page) -> Option<Self> { unimplemented!() }
/// # }
/// // let features = layer.query(request).with_max_pages(50).collect().await?;
/// let paged: Paged<Query> = Paged::new(Query, 50);
/// ```
#[derive(Clone, Debug)]
pub struct Paged<S: Pager> {
    state: S,
    max_pages: u32,
}

impl<S: Pager> Paged<S> {
    /// Wraps a paging state with a page limit.
    pub fn new(state: S, max_pages: u32) -> Self {
        Self { state, max_pages }
    }

    /// Bounds `collect` to this number of server pages.
    pub fn with_max_pages(mut self, max_pages: u32) -> Self {
        self.max_pages = max_pages;
        self
    }

    /// Fetches one page at the handle's current position.
    pub fn page(&self) -> impl Future<Output = Result<S::Page, Error>> + Send {
        self.state.fetch_page()
    }

    /// Fetches every page, bounded by the configured page limit, merging
    /// them into one response.
    pub async fn collect(self) -> Result<S::Page, Error> {
        let mut result = self.state.fetch_page().await?;
        for _ in 1..self.max_pages {
            if !result.exceeded() {
                return Ok(result);
            }
            match self.state.next_page(&result) {
                Some(next) => result.merge(next.fetch_page().await?),
                None => return Ok(result),
            }
        }
        Ok(result)
    }
}

/// A named ArcGIS REST operation whose parameter surface remains forward-compatible.
///
/// This is the lossless escape hatch for operations whose parameters are
/// defined by the deployment or task itself - geoprocessing tasks, solver
/// jobs, or version-specific enterprise operations. `parameters` keys and
/// values mirror the REST form encoding exactly; the service's own `metadata
/// response defines what each operation accepts. Well-documented operations
/// have typed request structs in their domain modules instead.
///
/// ArcGIS services add parameters between releases. This handle owns the
/// documented operation path while retaining those version-specific parameters.
#[derive(Clone)]
pub struct ServiceOperation {
    endpoint: RestEndpoint,
    path: String,
}

impl ServiceOperation {
    pub(crate) fn new(endpoint: RestEndpoint, path: impl Into<String>) -> Self {
        Self {
            endpoint,
            path: path.into(),
        }
    }

    /// Executes this named operation with documented parameters.
    pub fn run<T: serde::de::DeserializeOwned>(
        &self,
        parameters: &Map<String, Value>,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint
            .post_form_json(&self.path, &json_fields(parameters))
    }

    /// Starts this named operation when its response follows ArcGIS's job protocol.
    pub fn submit(
        self,
        parameters: &Map<String, Value>,
    ) -> impl Future<Output = Result<ArcGisJob, Error>> + Send {
        let endpoint = self.endpoint;
        let path = self.path;
        let fields = json_fields(parameters);
        async move {
            let result: Json = endpoint.post_form_json(&path, &fields).await?;
            let job_id = result
                .get("jobId")
                .and_then(Value::as_str)
                .ok_or(Error::InvalidResponse("ArcGIS job response omitted jobId"))?;
            Ok(ArcGisJob::new(endpoint, job_id))
        }
    }
}
/// A documented ArcGIS REST resource selected from a parent service.
#[derive(Clone)]
pub struct ServiceResource {
    endpoint: RestEndpoint,
}

impl ServiceResource {
    pub(crate) fn new(endpoint: RestEndpoint) -> Self {
        Self { endpoint }
    }

    /// Creates a resource handle from a documented absolute ArcGIS REST URL.
    pub fn from_url(client: ArcGis, url: impl AsRef<str>) -> Self {
        Self::new(RestEndpoint::new(client, url))
    }

    /// Retrieves this resource's metadata.
    pub fn metadata<T: serde::de::DeserializeOwned>(
        &self,
    ) -> impl Future<Output = Result<T, Error>> + Send {
        self.endpoint.get_json("", &[])
    }

    /// Returns the lossless endpoint for deployment-specific child operations.
    pub fn endpoint(&self) -> &RestEndpoint {
        &self.endpoint
    }

    /// Fetches this resource without interpreting its representation.
    pub fn fetch(&self) -> impl Future<Output = Result<crate::HttpResponse, Error>> + Send {
        self.endpoint.get_binary("")
    }
}
