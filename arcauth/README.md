# arcauth

`arcauth` is a Rust ArcGIS authentication library independent of GMUX and Cesium. It
provides explicit anonymous access, API keys, OAuth authorization code with PKCE, renewable
OAuth user and client-credentials tokens, legacy portal password tokens, and federated-server
token exchange. It also provides origin-bound Basic credentials and composable credential
providers. OAuth token refresh and token requests are coalesced per authenticator.
HTTP Digest challenge handling is also available for explicitly trusted origins.

The host supplies the HTTP transport, browser, redirect handler, and optional secure storage;
the library does not start threads, open a browser, store secrets on disk, or run an HTTP server.
The crate exposes a native Rust API and a C ABI. The C++23 compatibility bridge preserves
the existing API.

## Integration

Rust consumers depend on the `arcauth` crate and use `arcauth::provider::Authenticator`.
`arcauth::protocol` provides shared request definitions; `provider::exchange_oauth` can
exchange individual grants, including refresh-token exchange, using an injected transport.
For single exchanges retaining the server's response fields, use
`provider::oauth_token_once`, `provider::generate_token_once`, or
`provider::federated_token_once`; arcrst delegates its corresponding requests to these.
`BasicProvider` and `CredentialChain` return all credentials only when every provider succeeds;
conflicting authorization headers or token parameters are rejected. The C ABI exposes equivalent
provider handles and borrowed credential arrays without changing the existing token-only ABI.
The C++ `credential_provider` exposes the same composition, and GMUX's arcauth handler accepts
either a token-only authenticator or a composed provider.
For Digest, use `digest::DigestAuthenticator` in Rust, the `arcauth_digest_*` C
functions, or C++ `digest_authenticator`. GMUX provides
`make_arcauth_digest_handler`; place a token handler outside it to compose Digest
with an Esri header or query token. Digest requires the exact serialized body for
`auth-int`, does not follow redirects, and retries only safe requests in GMUX and
arcrst. Custom transports must preserve the request method, URL, and body bytes.
For client-certificate TLS, `tls::ClientIdentity`, `arcauth_client_identity_*`, and
the C++ `tls_client_identity` store secret PEM material and enforce explicit HTTPS
origins. The HTTP transport must parse the identity, verify the server, validate
every target, and disable redirects. arcrst's Reqwest transport implements this;
GMUX's curl transport accepts an adapter from `make_arcauth_tls_identity`. PEM
client identities require a libcurl TLS backend that supports PEM certificate and
key blobs, such as OpenSSL; unsupported backends report a transport error.
For integrated HTTP authentication, `integrated::Identity`, the
`arcauth_integrated_identity_*` C API, and C++ `integrated_identity` describe NTLM
or Negotiate credentials and trusted HTTPS origins. The transport performs the
connection-bound handshake; arcrst's optional curl transport and GMUX's curl
adapter support it when their libcurl build provides the selected scheme. Current
OS credentials require platform support, such as Windows SSPI. Both transports
disable redirects. Mutating requests require a successful authenticated HEAD
preflight on the same connection; reconnects and authentication retries are
refused for the mutation. arcrst and GMUX can instead use a caller-selected safe
GET endpoint on the same origin when the edit endpoint does not support HEAD.
The endpoint must challenge and accept the identity and keep the connection open.
Their optional
CA bundle replaces the default trust bundle. Negotiate availability does not
guarantee that a Kerberos environment is configured.
For C and C++ consumers, configure, build, and install with CMake, or use `add_subdirectory`.
The build requires Cargo and a compatible Rust toolchain. Cross-compilation requires setting
`ARCAUTH_RUST_TARGET` to the corresponding Cargo target triple.

An installed consumer uses `find_package(arcauth CONFIG REQUIRED)`. C applications include
`<arcauth/arcauth_c.h>` and link `arcauth::rust`; C++ applications may include
`<arcauth/arcauth.h>` and link the compatibility target `arcauth::arcauth`. The C header
documents callback, context ownership, and string lifetime requirements.

For anonymous access, create an authenticator with the default configuration. For an API key,
set `kind` to `authentication_kind::api_key`, set `api_key`, choose `placement`, and provide
`trusted_origins`. For dynamic tokens, also provide an unauthenticated `transport`, an HTTPS
`issuer_origin` and a `token_endpoint` on that origin. The caller must restrict
`client_credentials` and its secret to trusted server environments.

Call `authenticate(target_url, callback)`. The callback receives an
`expected<optional<credential>, error>`: an empty optional means explicit anonymous mode,
never a failed login. Place the returned token according to `credential::placement`. The
caller is responsible for preventing forwarding credentials across redirects and for removing
or replacing existing authorization fields. On a 401, 498 or 499, the caller may call
`invalidate(rejected_value)` and perform a **bounded** retry. Invalidation only removes a
matching cached token; it does not refresh fixed API keys or retry requests itself.

The callback can run inline or on the transport's completion thread. The authenticator keeps
itself alive while its own token request is outstanding; the host must retain the transport's
dependencies and callback captures until completion. Cancellation is not implemented. Callbacks
and injected functions must be thread-safe, must not throw, and must respect their exactly-once
contracts. Submission exceptions release the queued waiters with an error when possible; an
inline completion followed by a transport exception is not delivered twice. C++ allocation
failures while preparing or delivering a completion may still throw. The transport
must submit a POST with the provided URL, headers and body, verify TLS, reject redirects, bypass
recursive resource-authentication middleware, and complete exactly once even on failure.
Explicit transport-level authentication is permitted. Error messages supplied
by transport and storage are not propagated, since they might contain secrets.

## Interactive user login

1. Call `begin_authorization(authorize_endpoint, token_endpoint, client_id, redirect_uri)`.
   Open `authorize_url` with the host's browser integration. Keep the session and its verifier
   private. The endpoints must have the same HTTPS origin.
2. The host receives the redirect, verifies that its URI matches the registered `redirect_uri`,
   extracts `state` and `code`, and calls `exchange_authorization_code`. The session is single
   use, even across copies. Failed exchanges require a new authorization session.
3. Configure an authenticator with `kind = authentication_kind::refresh_token`, `client_id`,
   `issuer_origin`, `token_endpoint`, `trusted_origins`, and `initial_token` set to the
   exchange result. A refresh token is required; if the server does not issue one, creation fails.
   The initial access token is reused until near its actual server-reported expiry, then the
   refresh token is used automatically. Concurrent refresh requests share one exchange.

For persistence, provide a `token_store` backed by the platform's secure storage. It is
synchronous and must be safe to call from an arbitrary completion thread. The initial issued
refresh token and any rotated token are saved before success is reported. When restoring,
leave `refresh_token` empty to load it from the store; an explicitly configured or newly issued
token takes precedence. If saving fails, the operation reports an error and retries persistence
on the next successful refresh. Applications must not log tokens, request bodies, authorization
URLs, or verifier values.

For automatic recovery when an OAuth refresh grant returns `invalid_grant`, configure
`Authenticator::set_interactive_login`, `arcauth_set_interactive_login`, or the C++
`authenticator::set_interactive_login`. The host opens the provided URL and returns
the actual redirect URI (without OAuth response parameters), state, and code. arcauth
checks the URI and state, exchanges the code using PKCE, and persists the new refresh
token before completing waiting requests. The callback must complete exactly once;
browser launch and redirect receipt remain the host's responsibility. Transport errors
and other OAuth errors do not trigger interactive recovery. Without a configured token
store, an access-token-only response starts another interactive login at expiry; a
configured store requires a replacement refresh token.
For a first login without a refresh token, select `Kind::Interactive`,
`ARCAUTH_INTERACTIVE`, or `authentication_kind::interactive`, then configure the same
callback before authenticating. A configured token store is consulted first, so an
existing refresh token avoids an unnecessary browser login.

For HTTP cookie sessions, use `cookies::CookieSession`, `arcauth_cookie_session_*`,
or C++ `cookie_session`. Feed each `Set-Cookie` field and its response URL to the
session; request the `Cookie` header for each outgoing URL. arcrst and GMUX provide
adapters that do this automatically. Cookies are kept in memory, scoped to their
path and exact configured HTTPS origin, and cleared explicitly with `clear`.
Domain cookies are not shared across configured origins. Transports must not follow
redirects automatically. The host owns browser login, redirects, and any transfer
of browser cookies; this is not a browser cookie jar and does not model SameSite
navigation context.

## Portal and federation

For a legacy portal token, choose `portal_password`, set `username`, `password`, and `referer`,
and set `token_endpoint` to the portal's `sharing/rest/generateToken` endpoint. The token is
renewed by repeating this request. `Kind::GenerateToken`, `arcauth_create_generate_token`, and
the C++ `binding` configuration also support IP and request-IP bindings and an optional
expiration. For referer-bound tokens the host must send the configured Referer on resource
requests where required by the portal.

Portal discovery can request a token without username/password via `Kind::PortalDiscovery`,
`ARCAUTH_PORTAL_DISCOVERY`, or `authentication_kind::portal_discovery`. Discovery failures
are errors, not anonymous credentials; explicitly choose anonymous mode if appropriate.

The OAuth resource-owner password grant is available as `Kind::Password` and
`ARCAUTH_OAUTH_PASSWORD`. If the server issues a refresh token, arcauth saves and uses it
for subsequent renewal, including rotations; otherwise it repeats the password grant.
OAuth security best practices prohibit this legacy grant for new applications; prefer
authorization code with PKCE. The optional store must be scoped to the intended account.

For a federated server, choose `federated_server`, set `portal_authenticator`, the portal
`issuer_origin` and its `sharing/rest/generateToken` endpoint, and the explicit `server_url`.
The server origin must be in `trusted_origins`. The portal authenticator must itself trust the
portal issuer origin. Each instance exchanges and caches a token for one server URL and will
only return that token for the server's origin.

All non-anonymous modes require explicit HTTPS resource origins; issuer and resource trust are
independent. Origin matching is exact after host case and default-port normalization, not
subdomain or path matching. IPv6 literals and internationalized hostnames are not supported;
configure ASCII DNS names instead. A separate authenticator is required when different paths on
the same origin have different trust policies. Token responses without a valid server-reported
expiry fail rather than assuming or extending a lifetime. Interactive recovery requires the
host callback described above; refresh-token expiry itself is not predicted. The library does
not provide a built-in HTTP client or secure store.

Browser-managed SAML/OIDC login and browser cookie transfer require host integrations.
