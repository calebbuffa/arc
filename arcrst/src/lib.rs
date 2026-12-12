//! Transport-injected ArcGIS REST protocol clients.
//!
//! arcrst models ArcGIS REST operations only: portal discovery,
//! authentication, portal, and ArcGIS service operations. It owns no imagery
//! interpretation, source loading, scene integration, cache, renderer, or
//! global session.
//!
//! # Module layout
//!
//! There are **no root re-exports**: every type lives in exactly one module,
//! and each module name matches its ArcGIS REST counterpart:
//!
//! - [`client`] - the [`client::ArcGis`] client, [`client::RestTransport`]
//!   trait (bring your own HTTP stack), HTTP types, and the optional
//!   `ReqwestTransport`
//! - [`endpoint`] - the [`endpoint::RestEndpoint`] request builder
//! - [`auth`] - API keys, tokens, OAuth, request authenticators
//! - `hyper` - optional Hyper transport (feature `hyper`)
//! - [`portal`] - `/sharing/rest`: content, community, helper services
//! - [`feature`] - FeatureService queries, edits, attachments, admin
//! - [`map`], [`imagery`], [`scene`], [`vector_tile`] - other service handles
//! - [`analysis`] - stateless operations: geocoding, geometry, geoprocessing,
//!   network, geoenrichment, raster analytics
//! - [`enterprise`] - Workflow Manager, Knowledge Graph, Notebook Server,
//!   pipelines, real-time, and specialized data services
//! - [`admin`] - Portal and ArcGIS Server administration
//! - [`ai`] - AI utility services
//! - [`directory`] - service-directory discovery
//! - [`job`] - long-running job handles;
//!   [`error`] - the error type; [`service`] - generic operation/resource
//!   handles
//!
//! # Typed responses and the escape hatch
//!
//! Operations with documented response shapes return those typed structs
//! (`FeatureSet`, `PortalSearchResponse`, `CandidatesResponse`, ...), each
//! carrying a `#[serde(flatten)] extra` map so no service field is ever
//! dropped. Every other read operation is generic over
//! `T: serde::de::DeserializeOwned`, so you can bring your own response
//! struct via turbofish. [`client::Json`] is a thin alias over
//! `serde_json::Value` and is the documented lossless default:
//!
//! ```ignore
//! use arcrst::client::Json;
//!
//! // let typed: MyLayerSummary = service.metadata().await?;
//! // let raw: Json = service.metadata().await?;
//! ```

pub mod admin;
pub mod ai;
pub mod analysis;
pub mod auth;
mod auth_driver;
pub mod client;
/// Optional libcurl transport for integrated HTTP authentication.
#[cfg(feature = "curl")]
pub mod curl;
pub mod directory;
pub mod endpoint;
pub mod enterprise;
pub mod error;
pub mod feature;
pub mod geometry;
/// Optional Hyper transport, enabled by the `hyper` Cargo feature.
#[cfg(feature = "hyper")]
pub mod hyper;
pub mod imagery;
pub mod job;
pub mod map;
pub mod portal;
pub mod scene;
pub mod service; // Page, Pager, Paged: the shared pagination abstraction
pub mod vector_tile;

/// Internal aliases so crate modules can refer to plumbing without
/// repeating full paths. Invisible to downstream users.
#[allow(unused_imports)]
pub(crate) use ai::Ai;
#[allow(unused_imports)]
pub(crate) use auth::{
    ApiKey, Authentication, AuthenticationFuture, AuthorizationCodeRequest, BasicCredentials,
    FederatedServerTokenRequest, GenerateTokenProvider, GenerateTokenRequest, GeneratedToken,
    OAuthEndpoints, OAuthGrant, OAuthToken, OAuthTokenProvider, PkceChallenge, PortalTokenProvider,
    RequestAuthenticator, Token, TokenPlacement,
};
#[allow(unused_imports)]
pub(crate) use client::{
    ArcGis, ArcGisRequest, HttpBody, HttpMethod, HttpRequest, HttpResponse, Json, MultipartBody,
    MultipartPart, RestTransport,
};
#[allow(unused_imports)]
pub(crate) use endpoint::RestEndpoint;
#[allow(unused_imports)]
pub(crate) use error::Error;
#[allow(unused_imports)]
pub(crate) use job::{ArcGisJob, JobSleeper, JobWaitOptions, OperationResult};
#[allow(unused_imports)]
pub(crate) use service::ServiceResource;
