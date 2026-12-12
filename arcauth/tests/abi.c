#include <arcauth/arcauth_c.h>
#undef NDEBUG
#include <assert.h>
#include <string.h>

struct state {
    int calls;
    int failures;
    int posts;
    int releases;
    const char *expected;
    const char *expected_body;
    arcauth_http_completion complete;
    void *completion_context;
    arcauth_login_completion login_complete;
    void *login_context;
    char login_state[128];
    int logins;
};

static void credential(void *ctx, const char *token, int placement, const arcauth_error *error) {
    struct state *state = ctx;
    ++state->calls;
    if (error) {
        ++state->failures;
    } else {
        assert(token && strcmp(token, state->expected) == 0);
        assert(placement == ARCAUTH_ESRI_BEARER);
    }
}

static void post(void *ctx, const arcauth_http_request *request,
                 arcauth_http_completion complete, void *completion_context) {
    struct state *state = ctx;
    ++state->posts;
    assert(strcmp(request->url, "https://issuer.test/token") == 0);
    if (state->expected_body) {
        assert(strstr(request->body, state->expected_body));
    }
    state->complete = complete;
    state->completion_context = completion_context;
}

static void release(void *ctx) {
    ++((struct state *)ctx)->releases;
}

static void login(void *ctx, const char *url, const char *redirect,
                  arcauth_login_completion complete, void *completion_context) {
    struct state *state = ctx;
    const char *begin = strstr(url, "&state=");
    assert(begin && strcmp(redirect, "app://redirect") == 0);
    begin += strlen("&state=");
    const char *end = strchr(begin, '&');
    assert(end && (size_t)(end - begin) < sizeof(state->login_state));
    memcpy(state->login_state, begin, (size_t)(end - begin));
    state->login_state[end - begin] = '\0';
    state->login_complete = complete;
    state->login_context = completion_context;
    ++state->logins;
}

static void oauth_complete(void *ctx, const arcauth_tokens *tokens, const arcauth_error *error) {
    struct state *state = ctx;
    ++state->calls;
    assert(!error && tokens && strcmp(tokens->access_token, state->expected) == 0);
    assert(tokens->expires_at_ms > 0);
}

static void credentials(void *ctx, const arcauth_credential *values, size_t count,
                        const arcauth_error *error) {
    struct state *state = ctx;
    ++state->calls;
    if (error) {
        ++state->failures;
        return;
    }
    assert(count == 2);
    assert(values[0].kind == ARCAUTH_CREDENTIAL_BASIC);
    assert(strcmp(values[0].value, "user") == 0);
    assert(strcmp(values[0].password, "password") == 0);
    assert(values[1].kind == ARCAUTH_CREDENTIAL_TOKEN);
    assert(strcmp(values[1].value, "secret") == 0);
    assert(values[1].placement == ARCAUTH_ESRI_BEARER);
}

static void release_in_callback(void *ctx, const char *token, int placement,
                                const arcauth_error *error) {
    arcauth_authenticator **auth = ctx;
    assert(!error && token && placement == ARCAUTH_ESRI_BEARER);
    arcauth_authenticator_free(*auth);
    *auth = NULL;
}

int main(void) {
    const char *origins[] = {"https://example.test"};
    arcauth_config config = {0};
    config.kind = ARCAUTH_API_KEY;
    config.placement = ARCAUTH_ESRI_BEARER;
    config.api_key = "secret";
    config.trusted_origins = origins;
    config.trusted_origin_count = 1;
    arcauth_authenticator *auth = NULL;
    arcauth_error error = {0};
    assert(arcauth_create(&config, NULL, NULL, &auth, &error));
    struct state state = {0};
    state.expected = "secret";
    arcauth_authenticate(auth, "https://EXAMPLE.test:443/path", credential, &state);
    arcauth_authenticate(auth, "https://example.test.attacker.test", credential, &state);
    assert(state.calls == 2 && state.failures == 1);
    arcauth_authenticate(auth, "https://example.test", release_in_callback, &auth);
    assert(!auth);

    assert(arcauth_create(&config, NULL, NULL, &auth, &error));
    arcauth_credential_provider *basic = NULL, *token = NULL, *chain = NULL;
    assert(arcauth_provider_basic("user", "password", origins, 1, &basic, &error));
    assert(arcauth_provider_from_authenticator(auth, &token, &error));
    const arcauth_credential_provider *members[] = {basic, token};
    assert(arcauth_provider_chain(members, 2, &chain, &error));
    arcauth_provider_free(basic);
    arcauth_provider_free(token);
    arcauth_authenticator_free(auth);
    struct state chain_state = {0};
    arcauth_provider_authenticate(chain, "https://example.test", credentials, &chain_state);
    arcauth_provider_authenticate(chain, "https://example.test.attacker.test", credentials, &chain_state);
    assert(chain_state.calls == 2 && chain_state.failures == 1);
    arcauth_provider_free(chain);

    arcauth_cookie_session *cookies = NULL;
    char *cookie_header = NULL;
    assert(arcauth_cookie_session_create(origins, 1, &cookies, &error));
    assert(arcauth_cookie_session_store(cookies, "https://example.test/a",
                                        "sid=secret; Path=/a; Secure", &error));
    assert(arcauth_cookie_session_header(cookies, "https://example.test/a", &cookie_header, &error));
    assert(cookie_header && strcmp(cookie_header, "sid=secret") == 0);
    arcauth_string_free(cookie_header);
    assert(!arcauth_cookie_session_header(cookies, "https://other.test/", &cookie_header, &error));
    arcauth_error_clear(&error);
    arcauth_cookie_session_clear(cookies);
    assert(arcauth_cookie_session_header(cookies, "https://example.test/a", &cookie_header, &error));
    assert(!cookie_header);
    arcauth_cookie_session_free(cookies);

    arcauth_digest *digest = NULL;
    assert(arcauth_digest_create("user", "password", origins, 1, &digest, &error));
    char *header = NULL;
    assert(arcauth_digest_authorization(digest, "GET", "https://example.test/a",
                                        NULL, 0, 1, &header, &error));
    assert(!header);
    assert(arcauth_digest_challenge(digest, "https://example.test/a",
                                    "Digest realm=\"realm\", nonce=\"nonce\", qop=\"auth\"",
                                    &error));
    assert(arcauth_digest_authorization(digest, "GET", "https://example.test/a",
                                        NULL, 0, 1, &header, &error));
    assert(header && strstr(header, "Digest ") == header && strstr(header, "response="));
    arcauth_string_free(header);
    assert(!arcauth_digest_authorization(digest, "GET", "https://other.test/a",
                                         NULL, 0, 1, &header, &error));
    arcauth_error_clear(&error);
    arcauth_digest_free(digest);

    const unsigned char identity_pem[] = "secret identity";
    const unsigned char *borrowed_pem = NULL;
    size_t borrowed_size = 0;
    arcauth_client_identity *identity = NULL;
    assert(arcauth_client_identity_create(identity_pem, sizeof(identity_pem), origins, 1,
                                          &identity, &error));
    assert(arcauth_client_identity_pem(identity, &borrowed_pem, &borrowed_size));
    assert(borrowed_size == sizeof(identity_pem) &&
           memcmp(identity_pem, borrowed_pem, borrowed_size) == 0);
    assert(arcauth_client_identity_validate_target(identity, "https://example.test/a", &error));
    assert(!arcauth_client_identity_validate_target(identity, "https://other.test/a", &error));
    arcauth_error_clear(&error);
    arcauth_client_identity_free(identity);

    arcauth_integrated_identity *integrated = NULL;
    int scheme = -1;
    const char *username = NULL, *password_text = NULL;
    assert(arcauth_integrated_identity_create(ARCAUTH_NTLM, "DOMAIN\\user", "password",
                                               origins, 1, &integrated, &error));
    assert(arcauth_integrated_identity_info(integrated, &scheme, &username, &password_text));
    assert(scheme == ARCAUTH_NTLM && strcmp(username, "DOMAIN\\user") == 0 &&
           strcmp(password_text, "password") == 0);
    assert(arcauth_integrated_identity_validate_target(integrated, "https://example.test/a", &error));
    assert(!arcauth_integrated_identity_validate_target(integrated, "https://other.test/a", &error));
    arcauth_error_clear(&error);
    arcauth_integrated_identity_free(integrated);

    struct state async = {0};
    async.expected = "issued";
    config.kind = ARCAUTH_CLIENT_CREDENTIALS;
    config.issuer_origin = "https://issuer.test";
    config.token_endpoint = "https://issuer.test/token";
    config.client_id = "client";
    config.client_secret = "secret";
    arcauth_transport transport = {&async, post, release};
    assert(arcauth_create(&config, &transport, NULL, &auth, &error));
    arcauth_authenticate(auth, "https://example.test/a", credential, &async);
    arcauth_authenticate(auth, "https://example.test/b", credential, &async);
    assert(async.posts == 1 && async.calls == 0);
    arcauth_authenticator_free(auth);
    assert(async.releases == 0);
    const char body[] = "{\"access_token\":\"issued\",\"expires_in\":120}";
    async.complete(async.completion_context, 1, 200, body, strlen(body));
    assert(async.calls == 2 && async.failures == 0 && async.releases == 1);

    struct state exchange = {0};
    exchange.expected = "issued";
    arcauth_transport oauth_transport = {&exchange, post, release};
    arcauth_oauth_grant grant = {0};
    grant.kind = ARCAUTH_GRANT_EXCHANGE_REFRESH_TOKEN;
    grant.client_id = "client";
    grant.refresh_token = "refresh";
    grant.redirect_uri = "app://redirect";
    arcauth_oauth_exchange(&oauth_transport, "https://issuer.test",
                           "https://issuer.test/token", &grant, oauth_complete, &exchange);
    assert(exchange.posts == 1 && exchange.releases == 0);
    exchange.complete(exchange.completion_context, 1, 200, body, strlen(body));
    assert(exchange.calls == 1 && exchange.releases == 1);

    struct state legacy = {0};
    legacy.expected = "issued";
    legacy.expected_body = "client=requestip";
    arcauth_transport legacy_transport = {&legacy, post, release};
    config.kind = ARCAUTH_PORTAL_PASSWORD;
    config.username = "user";
    config.password = "password";
    assert(arcauth_create_generate_token(&config, ARCAUTH_BIND_REQUEST_IP, NULL, 60,
                                         &legacy_transport, &auth, &error));
    arcauth_authenticate(auth, "https://example.test", credential, &legacy);
    const char legacy_body[] = "{\"token\":\"issued\",\"expires\":4102444800000}";
    legacy.complete(legacy.completion_context, 1, 200, legacy_body, strlen(legacy_body));
    assert(legacy.calls == 1 && legacy.failures == 0);
    arcauth_authenticator_free(auth);
    assert(legacy.releases == 1);

    struct state password = {0};
    password.expected = "issued";
    password.expected_body = "scope=portal";
    arcauth_transport password_transport = {&password, post, release};
    config.kind = ARCAUTH_OAUTH_PASSWORD;
    assert(arcauth_create_oauth_password(&config, "portal", &password_transport, NULL,
                                          &auth, &error));
    arcauth_authenticate(auth, "https://example.test", credential, &password);
    password.complete(password.completion_context, 1, 200, body, strlen(body));
    assert(password.calls == 1 && password.failures == 0);
    arcauth_authenticator_free(auth);
    assert(password.releases == 1);

    struct state interactive = {0};
    interactive.expected = "issued";
    config.kind = ARCAUTH_REFRESH_TOKEN;
    config.refresh_token = "old";
    arcauth_transport interactive_transport = {&interactive, post, release};
    arcauth_interactive_login browser = {&interactive, login, release};
    assert(arcauth_create(&config, &interactive_transport, NULL, &auth, &error));
    assert(arcauth_set_interactive_login(auth, "https://issuer.test/authorize", "app://redirect",
                                        &browser, &error));
    arcauth_authenticate(auth, "https://example.test", credential, &interactive);
    const char rejected[] = "{\"error\":\"invalid_grant\"}";
    interactive.complete(interactive.completion_context, 1, 400, rejected, strlen(rejected));
    assert(interactive.logins == 1 && interactive.calls == 0);
    interactive.expected_body = "grant_type=authorization_code";
    interactive.login_complete(interactive.login_context, 1, "app://redirect",
                               interactive.login_state, "code");
    const char renewed[] = "{\"access_token\":\"issued\",\"expires_in\":120,\"refresh_token\":\"new\"}";
    interactive.complete(interactive.completion_context, 1, 200, renewed, strlen(renewed));
    assert(interactive.calls == 1 && interactive.failures == 0 && interactive.posts == 2);
    arcauth_authenticator_free(auth);
    assert(interactive.releases == 2);

    struct state first_login = {0};
    first_login.expected = "issued";
    first_login.expected_body = "grant_type=authorization_code";
    config.kind = ARCAUTH_INTERACTIVE;
    config.client_secret = NULL;
    arcauth_transport first_transport = {&first_login, post, release};
    arcauth_interactive_login first_browser = {&first_login, login, release};
    assert(arcauth_create(&config, &first_transport, NULL, &auth, &error));
    assert(arcauth_set_interactive_login(auth, "https://issuer.test/authorize", "app://redirect",
                                        &first_browser, &error));
    arcauth_authenticate(auth, "https://example.test", credential, &first_login);
    assert(first_login.logins == 1 && first_login.posts == 0);
    first_login.login_complete(first_login.login_context, 1, "app://redirect",
                               first_login.login_state, "code");
    first_login.complete(first_login.completion_context, 1, 200, renewed, strlen(renewed));
    assert(first_login.calls == 1 && first_login.failures == 0);
    arcauth_authenticator_free(auth);
    assert(first_login.releases == 2);
    return 0;
}
