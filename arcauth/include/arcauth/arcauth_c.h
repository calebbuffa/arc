#ifndef ARCAUTH_C_H
#define ARCAUTH_C_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct arcauth_authenticator arcauth_authenticator;
typedef struct arcauth_authorization arcauth_authorization;
typedef struct arcauth_credential_provider arcauth_credential_provider;
typedef struct arcauth_digest arcauth_digest;
typedef struct arcauth_cookie_session arcauth_cookie_session;
typedef struct arcauth_client_identity arcauth_client_identity;
typedef struct arcauth_integrated_identity arcauth_integrated_identity;

typedef struct arcauth_error {
    const char * message;
    uint16_t http_status;
} arcauth_error;

typedef struct arcauth_header {
    const char * name;
    const char * value;
} arcauth_header;

typedef struct arcauth_http_request {
    const char * url;
    const char * body;
    const arcauth_header * headers;
    size_t header_count;
} arcauth_http_request;

typedef void (*arcauth_http_completion)(void * completion_context, int success, uint16_t status,
                                        const char * body, size_t body_size);
typedef void (*arcauth_post)(void * context, const arcauth_http_request * request,
                             arcauth_http_completion completion, void * completion_context);
typedef void (*arcauth_release_context)(void * context);

typedef struct arcauth_transport {
    void * context;
    arcauth_post post;
    arcauth_release_context release;
} arcauth_transport;

/* load's returned string remains valid until the next store callback or
 * release. */
typedef struct arcauth_store {
    void * context;
    int (*load)(void * context, const char ** refresh_token, uint16_t * http_status);
    int (*save)(void * context, const char * refresh_token, uint16_t * http_status);
    arcauth_release_context release;
} arcauth_store;

typedef void (*arcauth_login_completion)(void * completion_context, int success,
                                         const char * redirect_uri, const char * state,
                                         const char * code);
typedef struct arcauth_interactive_login {
    void * context;
    void (*authorize)(void * context, const char * authorize_url, const char * redirect_uri,
                      arcauth_login_completion completion, void * completion_context);
    arcauth_release_context release;
} arcauth_interactive_login;

enum arcauth_kind {
    ARCAUTH_ANONYMOUS = 0,
    ARCAUTH_API_KEY = 1,
    ARCAUTH_CLIENT_CREDENTIALS = 2,
    ARCAUTH_REFRESH_TOKEN = 3,
    ARCAUTH_PORTAL_PASSWORD = 4,
    ARCAUTH_FEDERATED_SERVER = 5,
    ARCAUTH_OAUTH_PASSWORD = 6,
    ARCAUTH_PORTAL_DISCOVERY = 7,
    ARCAUTH_INTERACTIVE = 8
};

enum arcauth_token_binding {
    ARCAUTH_BIND_REFERER = 0,
    ARCAUTH_BIND_IP = 1,
    ARCAUTH_BIND_REQUEST_IP = 2
};

enum arcauth_integrated_scheme { ARCAUTH_NTLM = 0, ARCAUTH_NEGOTIATE = 1 };

enum arcauth_placement { ARCAUTH_PARAMETER = 0, ARCAUTH_BEARER = 1, ARCAUTH_ESRI_BEARER = 2 };

enum arcauth_oauth_grant_kind {
    ARCAUTH_GRANT_CLIENT_CREDENTIALS = 0,
    ARCAUTH_GRANT_REFRESH_TOKEN = 1,
    ARCAUTH_GRANT_AUTHORIZATION_CODE = 2,
    ARCAUTH_GRANT_EXCHANGE_REFRESH_TOKEN = 3
};

typedef struct arcauth_oauth_grant {
    int kind;
    const char * client_id;
    const char * client_secret;
    const char * refresh_token;
    const char * redirect_uri;
    const char * code;
    const char * code_verifier;
} arcauth_oauth_grant;

typedef struct arcauth_tokens {
    const char * access_token;
    const char * refresh_token;
    uint64_t expires_at_ms;
} arcauth_tokens;

typedef struct arcauth_config {
    int kind;
    int placement;
    const char * const * trusted_origins;
    size_t trusted_origin_count;
    const char * issuer_origin;
    const char * token_endpoint;
    const char * client_id;
    const char * client_secret;
    const char * refresh_token;
    const char * api_key;
    const char * username;
    const char * password;
    const char * referer;
    const char * server_url;
    const arcauth_authenticator * portal;
    const arcauth_tokens * initial_token;
} arcauth_config;

typedef void (*arcauth_credential_completion)(void * context, const char * token, int placement,
                                              const arcauth_error * error);
typedef void (*arcauth_token_completion)(void * context, const arcauth_tokens * tokens,
                                         const arcauth_error * error);

enum arcauth_credential_kind { ARCAUTH_CREDENTIAL_TOKEN = 1, ARCAUTH_CREDENTIAL_BASIC = 2 };

typedef struct arcauth_credential {
    int kind;
    /* Token value, or username for Basic. */
    const char * value;
    /* Set only for Basic. */
    const char * password;
    int placement;
} arcauth_credential;

typedef void (*arcauth_credentials_completion)(void * context,
                                               const arcauth_credential * credentials, size_t count,
                                               const arcauth_error * error);

/* Inputs must be valid UTF-8 NUL-terminated strings. Completion callbacks must
   be non-null. Callback results and requests are borrowed until the callback
   returns. Copy a request before returning from post. Complete each post
   exactly once; its response body is a byte buffer of body_size bytes and may
   be null only when body_size is zero. Callbacks and contexts must be
   thread-safe and must not unwind across the C boundary. A supplied transport
   or store transfers its context ownership to this function, even on failure;
   release is called once when it is no longer needed. Initialize output errors
   to zero and clear them after failures before reusing them. */
int arcauth_create(const arcauth_config * config, const arcauth_transport * transport,
                   const arcauth_store * store, arcauth_authenticator ** out,
                   arcauth_error * error);
/* Uses ARCAUTH_PORTAL_PASSWORD configuration. IP is required only for
   ARCAUTH_BIND_IP. Zero expiration requests the server default. Context
   ownership matches arcauth_create. */
int arcauth_create_generate_token(const arcauth_config * config, int binding, const char * ip,
                                  uint32_t expiration_minutes, const arcauth_transport * transport,
                                  arcauth_authenticator ** out, arcauth_error * error);
/* Uses ARCAUTH_OAUTH_PASSWORD configuration; scope may be NULL. Context
   ownership matches arcauth_create. OAuth password grants are deprecated;
   prefer PKCE. */
int arcauth_create_oauth_password(const arcauth_config * config, const char * scope,
                                  const arcauth_transport * transport, const arcauth_store * store,
                                  arcauth_authenticator ** out, arcauth_error * error);
void arcauth_authenticator_free(arcauth_authenticator * authenticator);
/* Transfers login context ownership even on failure. The authorize callback
   must copy borrowed strings before returning, and complete exactly once with
   the actual redirect URI excluding OAuth response parameters. Callbacks and
   context must be thread-safe and not unwind. */
int arcauth_set_interactive_login(const arcauth_authenticator * authenticator,
                                  const char * authorize_endpoint, const char * redirect_uri,
                                  const arcauth_interactive_login * login, arcauth_error * error);
void arcauth_authenticate(const arcauth_authenticator * authenticator, const char * target_url,
                          arcauth_credential_completion completion, void * context);
void arcauth_invalidate(const arcauth_authenticator * authenticator, const char * rejected_value);

/* Providers retain their components independently of the handles passed to
   them. Results are borrowed until completion returns. A chain fails if any
   member fails or if two credentials occupy the same header or token parameter.
 */
int arcauth_provider_from_authenticator(const arcauth_authenticator * authenticator,
                                        arcauth_credential_provider ** out, arcauth_error * error);
int arcauth_provider_basic(const char * username, const char * password,
                           const char * const * trusted_origins, size_t origin_count,
                           arcauth_credential_provider ** out, arcauth_error * error);
int arcauth_provider_chain(const arcauth_credential_provider * const * providers, size_t count,
                           arcauth_credential_provider ** out, arcauth_error * error);
void arcauth_provider_free(arcauth_credential_provider * provider);
void arcauth_provider_authenticate(const arcauth_credential_provider * provider,
                                   const char * target_url,
                                   arcauth_credentials_completion completion, void * context);
void arcauth_provider_invalidate(const arcauth_credential_provider * provider,
                                 const char * rejected_value);
/* The returned Basic Authorization header is owned by the caller. */
int arcauth_basic_authorization(const char * username, const char * password, char ** out,
                                arcauth_error * error);
void arcauth_string_free(char * value);

/* Stores each Set-Cookie response field independently. Cookies are isolated by
   exact trusted HTTPS origin. A returned header is owned by the caller and must
   be released with arcauth_string_free; NULL denotes an empty session. */
int arcauth_cookie_session_create(const char * const * trusted_origins, size_t count,
                                  arcauth_cookie_session ** out, arcauth_error * error);
void arcauth_cookie_session_free(arcauth_cookie_session * session);
int arcauth_cookie_session_store(const arcauth_cookie_session * session, const char * target_url,
                                 const char * set_cookie, arcauth_error * error);
int arcauth_cookie_session_header(const arcauth_cookie_session * session, const char * target_url,
                                  char ** out, arcauth_error * error);
void arcauth_cookie_session_clear(const arcauth_cookie_session * session);

/* NULL username/password selects the current platform identity. A transport
   must keep the entire challenge handshake on one connection, verify TLS,
   disable redirects, and validate every target. Returned credentials are
   borrowed secret strings valid until integrated_identity_free. */
int arcauth_integrated_identity_create(int scheme, const char * username, const char * password,
                                       const char * const * trusted_origins, size_t count,
                                       arcauth_integrated_identity ** out, arcauth_error * error);
void arcauth_integrated_identity_free(arcauth_integrated_identity * identity);
int arcauth_integrated_identity_info(const arcauth_integrated_identity * identity, int * scheme,
                                     const char ** username, const char ** password);
int arcauth_integrated_identity_validate_target(const arcauth_integrated_identity * identity,
                                                const char * target_url, arcauth_error * error);

/* The transport must parse the PEM, verify server TLS, disable redirects, and
   validate every target before presenting this identity. The returned PEM is
   borrowed, contains secret key material, and is valid until identity_free. */
int arcauth_client_identity_create(const unsigned char * pem, size_t pem_size,
                                   const char * const * trusted_origins, size_t count,
                                   arcauth_client_identity ** out, arcauth_error * error);
void arcauth_client_identity_free(arcauth_client_identity * identity);
int arcauth_client_identity_pem(const arcauth_client_identity * identity,
                                const unsigned char ** pem, size_t * pem_size);
int arcauth_client_identity_validate_target(const arcauth_client_identity * identity,
                                            const char * target_url, arcauth_error * error);

int arcauth_digest_create(const char * username, const char * password,
                          const char * const * trusted_origins, size_t count, arcauth_digest ** out,
                          arcauth_error * error);
void arcauth_digest_free(arcauth_digest * digest);
int arcauth_digest_challenge(const arcauth_digest * digest, const char * target_url,
                             const char * www_authenticate, arcauth_error * error);
/* Sets found when a Digest challenge is present, including in combined fields.
 */
int arcauth_digest_find_challenge(const char * www_authenticate, int * found,
                                  arcauth_error * error);
/* A successful call may return a NULL header until a challenge is accepted. Set
   body_available only when body is the exact serialized request body. Free
   headers using arcauth_string_free. */
int arcauth_digest_authorization(const arcauth_digest * digest, const char * method,
                                 const char * target_url, const unsigned char * body,
                                 size_t body_size, int body_available, char ** out,
                                 arcauth_error * error);

int arcauth_authorization_begin(const char * authorize_endpoint, const char * token_endpoint,
                                const char * client_id, const char * redirect_uri,
                                arcauth_authorization ** out, arcauth_error * error);
const char * arcauth_authorization_url(const arcauth_authorization * session);
const char * arcauth_authorization_state(const arcauth_authorization * session);
const char * arcauth_authorization_verifier(const arcauth_authorization * session);
void arcauth_authorization_free(arcauth_authorization * session);
/* exchange transfers transport context ownership, even on failure. */
void arcauth_authorization_exchange(const arcauth_authorization * session,
                                    const arcauth_transport * transport, const char * state,
                                    const char * code, arcauth_token_completion completion,
                                    void * context);
/* Raw authorization-code grants require the caller to validate redirect URI and
   state. The transport context is transferred even when the exchange fails
   validation. */
void arcauth_oauth_exchange(const arcauth_transport * transport, const char * issuer_origin,
                            const char * token_endpoint, const arcauth_oauth_grant * grant,
                            arcauth_token_completion completion, void * context);
/* Only errors returned through an output parameter require clearing. */
void arcauth_error_clear(arcauth_error * error);

#ifdef __cplusplus
}
#endif
#endif
