# arcrst

arcrst is a Rust library for the ArcGIS REST API.

The workspace uses its local `arcauth` crate during development. Published
`arcrst` packages resolve `arcauth` from crates.io.

## Install

```toml
[dependencies]
arcrst = "0.2"
```

## Entry point

Standard tasks need no transport awareness at all. With the default `reqwest`
feature, `ArcGis::connect` builds a connection with a sensible default HTTP
transport, and the `with_*` chain configures authentication:

```rust
use arcrst::client::ArcGis;

// Anonymous ArcGIS Online connection:
let arcgis = ArcGis::connect("https://www.arcgis.com")?.without_authentication();

// API key:
let arcgis = ArcGis::connect("https://www.arcgis.com")?.with_api_key("key")?;

// Username/password - a renewable generateToken provider is configured
// automatically; the token is fetched on first use and refreshed for you:
let arcgis = ArcGis::connect("https://org.maps.arcgis.com")?
    .with_password("user", "pass")?;

// OAuth 2.0 - refresh tokens returned by the server are adopted and
// rotated automatically:
let arcgis = ArcGis::connect("https://org.maps.arcgis.com")?
    .with_oauth("client-id", "client-secret")?;

let portal = arcgis.portal()?;
// In an async context:
// let services = portal.services().await?;
// let geometry = services.geometry();
# Ok::<(), arcrst::error::Error>(())
```

`ArcGis::default()` creates an unbound connection with the same default
transport for direct, Portal-less service endpoints:

```rust
let arcgis = arcrst::client::ArcGis::default();
```

### Bring your own transport

Advanced applications keep full control. `ArcGis::new(transport)` and
`ArcGis::connect_with(url, transport)` accept any [`RestTransport`]
implementation - a configured `ReqwestTransport`, the optional
`HyperTransport`, a browser adapter, an embedded client, or a test fake:

```rust
# use arcrst::client::{ArcGis, ReqwestTransport};
let client = reqwest::Client::builder()
    .timeout(std::time::Duration::from_secs(30))
    .redirect(reqwest::redirect::Policy::none())
    .build()?;
let arcgis = ArcGis::connect_with(
    "https://org.maps.arcgis.com",
    ReqwestTransport::new_without_redirects(client),
)?;
# Ok::<(), arcrst::error::Error>(())
```

## Design

arcrst models remote REST resources as composable handles. A service handle
selects a resource; the resource owns its operations and ArcGIS conventions:

```text
Portal
  -> content() -> search(...) -> PortalSearch
  -> content() -> item(...)   -> PortalItemResource
  -> users()                  -> PortalUsers
  -> groups()                 -> PortalGroups

FeatureService
  -> layer(...)                -> FeatureLayer
     -> query(...)             -> FeatureQuery
     -> attachments()          -> AttachmentManager
        -> query(...)          -> AttachmentQuery

MapService / ImageService
  -> tile(...)                 -> MapTile / ImageTile
```

This keeps identity, pagination, mutation, and binary download behavior with
the resource responsible for it.

## Authentication

An `arcauth::provider::Authenticator`, `BasicProvider`, or `CredentialChain` can be passed to
`ArcGis::with_authenticator`; arcrst passes the request URL to it for origin validation.
For renewable tokens, provide arcauth a transport that bypasses recursive resource authentication,
verifies TLS, refuses redirects, and completes each request exactly once. Configure the arcrst resource
transport to prevent forwarding credentials across redirects as well. The arcrst convenience
methods and renewable token providers use the shared arcauth implementation.
The default `ReqwestTransport` does not follow redirects; callers supplying their own client
can use `ReqwestTransport::new_without_redirects` only when it verifies TLS and never follows
redirects. Custom `RestTransport` implementations must implement `send_authentication` with
those guarantees; its default rejects token requests.
`connect_with` attempts portal-token discovery and reports failures rather than silently
switching to anonymous access. For a public portal, explicitly call `.without_authentication()`.
Shared providers invalidate rejected tokens on HTTP or ArcGIS 401/498/499 challenges; GET
requests are retried at most once. Mutating requests are not replayed.
`arcauth::digest::DigestAuthenticator` also implements `RequestAuthenticator` and handles
HTTP Digest challenges for trusted origins. Custom transports must preserve the request
method, URL, and serialized body for Digest. Custom transports can use
`client::encode_multipart` to match the built-in multipart encoding.
Use `.and_authenticator(digest)` after a renewable token provider to compose them; Digest
sees the token-modified request and conflicting credential placements are rejected.
For client-certificate authentication, construct an `arcauth::tls::ClientIdentity`
from a PEM certificate chain and private key, then use
`ReqwestTransport::with_client_identity`. It verifies server TLS, disallows redirects,
and only connects to the configured origins. Additional PEM trust roots may be
supplied explicitly when needed.

For NTLM or Negotiate, enable the `curl` feature and construct
`curl::CurlTransport` with an `arcauth::integrated::Identity`. It requires a Tokio
runtime and a libcurl build supporting the selected scheme; default Windows
credentials require SSPI. It validates HTTPS origins, verifies server TLS, and
disables redirects. For non-GET requests it first authenticates a HEAD request and
refuses reconnects or authentication retries on the mutating request. The server
must challenge and accept HEAD on the target URL, keeping the connection open;
otherwise the operation fails before the mutation is sent. Token requests use
integrated authentication only when `with_integrated_token_requests` is enabled.
When the edit endpoint does not support HEAD, `with_integrated_preflight_url`
selects a safe GET endpoint on the same origin that challenges and accepts the
identity. Choose a read-only endpoint; the preflight does not send resource headers.
An optional CA bundle replaces the default trust bundle.
Client certificate identities require a TLS backend supporting PEM blobs.
Negotiate support alone does not establish that Kerberos is available.

For example, with direct dependencies on `arcauth` and `reqwest`:

```rust
use arcauth::{provider::{Authenticator, Configuration, Kind}, TokenPlacement};
use arcrst::client::{ArcGis, ReqwestTransport};

let auth = Authenticator::new(Configuration {
    kind: Kind::ApiKey("key".into()),
    trusted_origins: vec!["https://www.arcgis.com".into()],
    placement: TokenPlacement::EsriBearer,
    issuer_origin: String::new(),
    token_endpoint: String::new(),
    initial_token: None,
    store: None,
}, None)?;
let http = reqwest::Client::builder()
    .redirect(reqwest::redirect::Policy::none())
    .build()?;
let arcgis = ArcGis::connect_with("https://www.arcgis.com", ReqwestTransport::new_without_redirects(http))?
    .with_authenticator(auth);
# Ok::<(), Box<dyn std::error::Error>>(())
```

`Authentication` applies ArcGIS REST tokens (query/form or bearer placement),
API keys, Basic credentials, and explicit chains. `GenerateTokenRequest`
delegates the Portal/Server token service to arcauth. One-shot OAuth and federated
token exchanges also use arcauth. `OAuthTokenProvider` renews
client-credential or refresh-token OAuth sessions automatically via the same
caller-provided transport. `OAuthEndpoints`, `AuthorizationCodeRequest`,
`OAuthGrant`, and `PkceChallenge` cover OAuth client credentials, legacy password,
authorization-code, refresh-token,
and PKCE exchanges while leaving browser launch and redirect receipt with the
application. The shared arcauth provider also supports renewable password grants;
prefer authorization code with PKCE for new applications.
Use `auth::SharedAuthenticator` with an arcauth configuration and the REST
transport to configure `provider().set_interactive_login(...)`: an invalid refresh
grant can then start a host-provided browser flow and complete the PKCE exchange
through that transport. The host supplies the actual redirect URI, state, and code.

ArcGIS-owned mechanisms are supported: static/API-key tokens, standard and
`X-Esri-Authorization` bearer compatibility headers, Basic headers, legacy
username/password `generateToken`, Portal-to-federated-server token exchange,
OAuth client credentials, authorization code with PKCE, refresh token, and
OAuth refresh-token exchange.

Use `GenerateTokenProvider` when a `generateToken` deployment requires
automatic renewal; it rejects non-HTTPS token endpoints and refreshes before
the server-reported expiration. `FederatedServerTokenRequest` models the
distinct Portal-to-federated-server exchange using ArcGIS's documented
`token` and `serverUrl` fields.

Browser-managed SAML/OIDC requires caller integration. Portal SAML/OIDC login
can use the OAuth authorization browser redirect flow,
with browser launch and redirect receipt managed by the host.
For managed HTTP cookies, attach an `arcauth::cookies::CookieSession` using
`with_authenticator` or `and_authenticator`. The session observes response
`Set-Cookie` fields and supplies matching cookies on later requests. It is
in-memory, isolates exact HTTPS origins, and requires a transport that does not
follow redirects. It does not import cookies from a browser or implement browser
SameSite navigation policy.

## Use

- Treat `RestTransport` as the application security boundary. Preserve status,
  headers, body, and media type; configure TLS, proxies, redirects, cookies,
  mTLS, and enterprise HTTP challenge authentication there.
- The default `ReqwestTransport` requires a Tokio 1.x runtime context. Run
  your work under `#[tokio::main]` or an owned `tokio::runtime::Runtime`.
- Implement `RequestAuthenticator` for your own authentication scheme and `ArcGis::with_authenticator(...)` to inject it.
- Set an explicit `.with_max_pages(...)` or `QueryRequest::max_pages` whenever
  your limits differ from the safe default of 1,000 pages.

## Typed responses, bring-your-own structs, and the escape hatch

Operations with documented response shapes return typed structs
(`FeatureSet`, `PortalSearchResponse`, `CandidatesResponse`, ...), each with
a `#[serde(flatten)] extra` map so no service field is ever dropped. Every
other read operation is generic over `T: serde::de::DeserializeOwned`, so
you can bring your own response struct via turbofish.
`arcrst::client::Json` (an alias over `serde_json::Value`) is the documented
lossless default, and `ServiceOperation` plus the raw `RestEndpoint`
builders remain the low-level escape hatch for deployment-specific calls.

## Paged operations

Every paged read returns a generic `service::Paged<S>` handle built on the
`service::Page` + `service::Pager` traits. Each ArcGIS pagination scheme
(feature `resultOffset`, portal `nextStart`, attachment `nextRecordId`)
implements `Pager` once; `Paged::page()` fetches one page and
`Paged::collect()` fetches and merges every page up to `with_max_pages`,
returning the same typed response (`FeatureSet`, `PortalSearchResponse`,
`AttachmentGroups`, etc.).

## API conventions

Every operation follows one pattern:

1. **Construct** the request with `RequestStruct::new(required)?` - only
   required parameters; fail-fast validation.
2. **Build** with fluent setters for documented optional parameters and
   `extra_field(name, value)` for version-specific ones.
3. **Execute** via a service method: `service.operation(&request).await?`.

Paged reads return a `service::Paged<S>` handle: `.page()` for one page,
`.collect()` for all pages up to `.with_max_pages(n)`. Responses are typed
envelopes with `#[serde(flatten)] extra` maps so nothing is ever dropped;
feature queries are generic over your own attributes struct via
`FeatureSet<A>` and `FeatureLayer::query_as::<A>()`.
