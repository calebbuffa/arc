#include <arcauth/arcauth.hpp>
#include <arcauth/arcauth.h>

#include <limits>

namespace arcauth {
namespace {

bool has_nul(const std::string & value) {
    return value.find('\0') != std::string::npos;
}

error copy_error(const arcauth_error * value) {
    return {value && value->message ? value->message : "authentication failed",
            value ? value->http_status : 0};
}

int placement_to_c(token_placement value) {
    switch (value) {
    case token_placement::query: return ARCAUTH_PARAMETER;
    case token_placement::bearer: return ARCAUTH_BEARER;
    case token_placement::esri_bearer: return ARCAUTH_ESRI_BEARER;
    }
    return -1;
}

token_placement placement_from_c(int value) {
    switch (value) {
    case ARCAUTH_PARAMETER: return token_placement::query;
    case ARCAUTH_ESRI_BEARER: return token_placement::esri_bearer;
    default: return token_placement::bearer;
    }
}

struct transport_context {
    transport submit;
};

struct pending_http {
    arcauth_http_completion complete;
    void * context;
    std::atomic_bool delivered = false;
};

void post(void * context, const arcauth_http_request * input,
          arcauth_http_completion complete, void * completion_context) noexcept {
    std::shared_ptr<pending_http> pending;
    try {
        pending = std::make_shared<pending_http>();
    } catch (...) {
        complete(completion_context, 0, 0, nullptr, 0);
        return;
    }
    pending->complete = complete;
    pending->context = completion_context;
    auto fail = [pending](int status) {
        if (!pending->delivered.exchange(true)) {
            pending->complete(pending->context, 0,
                status >= 0 && status <= std::numeric_limits<std::uint16_t>::max()
                    ? static_cast<std::uint16_t>(status) : 0,
                nullptr, 0);
        }
    };
    try {
        http_request request;
        request.url = input->url;
        request.body = input->body;
        for (std::size_t i = 0; i < input->header_count; ++i) {
            request.headers.emplace_back(input->headers[i].name, input->headers[i].value);
        }
        static_cast<transport_context *>(context)->submit(
            std::move(request), [pending](result<http_response> response) {
                if (pending->delivered.exchange(true)) {
                    return;
                }
                if (!response) {
                    auto status = response.error().http_status;
                    pending->complete(pending->context, 0,
                        status >= 0 && status <= std::numeric_limits<std::uint16_t>::max()
                            ? static_cast<std::uint16_t>(status) : 0,
                        nullptr, 0);
                } else {
                    auto status = response->status;
                    pending->complete(pending->context, 1,
                        status >= 0 && status <= std::numeric_limits<std::uint16_t>::max()
                            ? static_cast<std::uint16_t>(status) : 0,
                        response->body.data(), response->body.size());
                }
            });
    } catch (...) {
        fail(0);
    }
}

void release_transport(void * context) noexcept {
    delete static_cast<transport_context *>(context);
}

struct login_context {
    interactive_login login;
};

struct pending_login {
    arcauth_login_completion complete;
    void * context;
    std::atomic_bool delivered = false;
};

void authorize(void * context, const char * url, const char * redirect,
               arcauth_login_completion complete, void * completion_context) noexcept {
    std::shared_ptr<pending_login> pending;
    try {
        pending = std::make_shared<pending_login>();
        pending->complete = complete;
        pending->context = completion_context;
        static_cast<login_context *>(context)->login(
            url, redirect, [pending](result<authorization_response> response) {
                if (pending->delivered.exchange(true)) return;
                if (!response || has_nul(response->redirect_uri) ||
                    has_nul(response->state) || has_nul(response->code)) {
                    pending->complete(pending->context, 0, nullptr, nullptr, nullptr);
                } else {
                    pending->complete(pending->context, 1, response->redirect_uri.c_str(),
                                      response->state.c_str(),
                                      response->code.c_str());
                }
            });
    } catch (...) {
        if (!pending || !pending->delivered.exchange(true)) {
            complete(completion_context, 0, nullptr, nullptr, nullptr);
        }
    }
}

void release_login(void * context) noexcept {
    delete static_cast<login_context *>(context);
}

struct store_context {
    token_store store;
    std::string loaded;
};

int load(void * context, const char ** value, std::uint16_t * status) noexcept {
    try {
        auto & store = *static_cast<store_context *>(context);
        auto loaded = store.store.load();
        if (!loaded) {
            if (loaded.error().http_status >= 0 &&
                loaded.error().http_status <= std::numeric_limits<std::uint16_t>::max()) {
                *status = static_cast<std::uint16_t>(loaded.error().http_status);
            }
            return 0;
        }
        if (*loaded) {
            if (has_nul(**loaded)) return 0;
            store.loaded = std::move(**loaded);
            *value = store.loaded.c_str();
        } else {
            *value = nullptr;
        }
        return 1;
    } catch (...) {
        return 0;
    }
}

int save(void * context, const char * value, std::uint16_t * status) noexcept {
    try {
        auto saved = static_cast<store_context *>(context)->store.save(value);
        if (saved) return 1;
        if (saved.error().http_status >= 0 &&
            saved.error().http_status <= std::numeric_limits<std::uint16_t>::max()) {
            *status = static_cast<std::uint16_t>(saved.error().http_status);
        }
        return 0;
    } catch (...) {
        return 0;
    }
}

void release_store(void * context) noexcept {
    delete static_cast<store_context *>(context);
}

void credential_complete(void * context, const char * token, int placement,
                         const arcauth_error * failure) noexcept {
    std::unique_ptr<completion> callback(static_cast<completion *>(context));
    try {
        if (failure) {
            (*callback)(std::unexpected(copy_error(failure)));
        } else if (token) {
            (*callback)(std::optional<credential>{credential{token, placement_from_c(placement)}});
        } else {
            (*callback)(std::optional<credential>{});
        }
    } catch (...) {
        std::terminate();
    }
}

void credentials_complete(void * context, const arcauth_credential * values, size_t count,
                          const arcauth_error * failure) noexcept {
    std::unique_ptr<credentials_completion> callback(static_cast<credentials_completion *>(context));
    try {
        if (failure) {
            (*callback)(std::unexpected(copy_error(failure)));
            return;
        }
        std::vector<request_credential> output;
        output.reserve(count);
        for (size_t i = 0; i < count; ++i) {
            if (values[i].kind == ARCAUTH_CREDENTIAL_TOKEN) {
                output.emplace_back(credential{values[i].value, placement_from_c(values[i].placement)});
            } else if (values[i].kind == ARCAUTH_CREDENTIAL_BASIC) {
                char * header = nullptr;
                arcauth_error error{};
                if (!arcauth_basic_authorization(values[i].value, values[i].password, &header, &error)) {
                    auto result = std::unexpected(copy_error(&error));
                    arcauth_error_clear(&error);
                    (*callback)(std::move(result));
                    return;
                }
                std::unique_ptr<char, decltype(&arcauth_string_free)> owner(header, arcauth_string_free);
                output.emplace_back(basic_credential{header});
            } else {
                (*callback)(std::unexpected(error{"unsupported credential kind", 0}));
                return;
            }
        }
        (*callback)(std::move(output));
    } catch (...) {
        std::terminate();
    }
}

void tokens_complete(void * context, const arcauth_tokens * tokens,
                     const arcauth_error * failure) noexcept {
    std::unique_ptr<oauth_completion> callback(static_cast<oauth_completion *>(context));
    try {
        if (failure) {
            (*callback)(std::unexpected(copy_error(failure)));
            return;
        }
        auto max_expiry = std::chrono::duration_cast<std::chrono::milliseconds>(
            std::chrono::system_clock::time_point::max().time_since_epoch()).count();
        if (tokens->expires_at_ms > static_cast<std::uint64_t>(max_expiry)) {
            (*callback)(std::unexpected(error{"token expiry is out of range", 0}));
            return;
        }
        auto duration = std::chrono::milliseconds(tokens->expires_at_ms);
        oauth_tokens result{tokens->access_token, std::nullopt,
            std::chrono::system_clock::time_point(
                std::chrono::duration_cast<std::chrono::system_clock::duration>(duration))};
        if (tokens->refresh_token) result.refresh_token = tokens->refresh_token;
        (*callback)(std::move(result));
    } catch (...) {
        std::terminate();
    }
}

} // namespace

struct authenticator::state {
    arcauth_authenticator * handle = nullptr;
    ~state() { arcauth_authenticator_free(handle); }
};

struct credential_provider::state {
    arcauth_credential_provider * handle = nullptr;
    ~state() { arcauth_provider_free(handle); }
};

struct digest_authenticator::state {
    arcauth_digest * handle = nullptr;
    ~state() { arcauth_digest_free(handle); }
};

struct cookie_session::state {
    arcauth_cookie_session * handle = nullptr;
    ~state() { arcauth_cookie_session_free(handle); }
};

struct tls_client_identity::state {
    arcauth_client_identity * handle = nullptr;
    ~state() { arcauth_client_identity_free(handle); }
};

struct integrated_identity::state {
    arcauth_integrated_identity * handle = nullptr;
    ~state() { arcauth_integrated_identity_free(handle); }
};

authenticator::authenticator(std::shared_ptr<state> value) : state_(std::move(value)) {}
credential_provider::credential_provider(std::shared_ptr<state> value) : state_(std::move(value)) {}
digest_authenticator::digest_authenticator(std::shared_ptr<state> value) : state_(std::move(value)) {}
cookie_session::cookie_session(std::shared_ptr<state> value) : state_(std::move(value)) {}
tls_client_identity::tls_client_identity(std::shared_ptr<state> value) : state_(std::move(value)) {}
integrated_identity::integrated_identity(std::shared_ptr<state> value) : state_(std::move(value)) {}

result<authorization_session> begin_authorization(const std::string & authorize_endpoint,
    const std::string & token_endpoint, const std::string & client_id,
    const std::string & redirect_uri) {
    if (has_nul(authorize_endpoint) || has_nul(token_endpoint) || has_nul(client_id) ||
        has_nul(redirect_uri)) {
        return std::unexpected(error{"invalid OAuth authorization configuration", 0});
    }
    arcauth_authorization * raw = nullptr;
    arcauth_error failure{};
    if (!arcauth_authorization_begin(authorize_endpoint.c_str(), token_endpoint.c_str(),
            client_id.c_str(), redirect_uri.c_str(), &raw, &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    auto native = std::shared_ptr<arcauth_authorization>(raw, arcauth_authorization_free);
    return authorization_session{
        arcauth_authorization_url(raw), token_endpoint, client_id, redirect_uri,
        arcauth_authorization_state(raw), arcauth_authorization_verifier(raw),
        std::make_shared<std::atomic_bool>(false), std::move(native)};
}

void exchange_authorization_code(transport http, authorization_session session,
    std::string returned_state, std::string code, oauth_completion callback) {
    if (!http || !session.native || !session.used || session.used->exchange(true) ||
        has_nul(returned_state) || has_nul(code)) {
        callback(std::unexpected(error{"invalid or already used OAuth authorization response", 0}));
        return;
    }
    auto transport_owner = std::make_unique<transport_context>(transport_context{std::move(http)});
    auto completion_owner = std::make_unique<oauth_completion>(std::move(callback));
    arcauth_transport adapter{transport_owner.release(), post, release_transport};
    arcauth_authorization_exchange(
        static_cast<arcauth_authorization *>(session.native.get()), &adapter,
        returned_state.c_str(), code.c_str(), tokens_complete, completion_owner.release());
}

result<std::shared_ptr<authenticator>> authenticator::create(configuration config, transport http) {
    if (has_nul(config.issuer_origin) || has_nul(config.token_endpoint) ||
        has_nul(config.client_id) || has_nul(config.client_secret) || has_nul(config.scope) ||
        has_nul(config.refresh_token) || has_nul(config.api_key) ||
        has_nul(config.username) || has_nul(config.password) || has_nul(config.referer) ||
        has_nul(config.server_url) || has_nul(config.ip) ||
        (config.initial_token &&
            (has_nul(config.initial_token->access_token) ||
             (config.initial_token->refresh_token && has_nul(*config.initial_token->refresh_token))))) {
        return std::unexpected(error{"authentication configuration contains an invalid character", 0});
    }
    std::vector<const char *> origins;
    origins.reserve(config.trusted_origins.size());
    for (const auto & origin : config.trusted_origins) {
        if (has_nul(origin)) {
            return std::unexpected(error{"authentication configuration contains an invalid character", 0});
        }
        origins.push_back(origin.c_str());
    }

    arcauth_config input{};
    input.kind = static_cast<int>(config.kind);
    input.placement = placement_to_c(config.placement);
    input.trusted_origins = origins.data();
    input.trusted_origin_count = origins.size();
    input.issuer_origin = config.issuer_origin.c_str();
    input.token_endpoint = config.token_endpoint.c_str();
    input.client_id = config.client_id.c_str();
    input.client_secret = config.client_secret.c_str();
    input.refresh_token = config.refresh_token.c_str();
    input.api_key = config.api_key.c_str();
    input.username = config.username.c_str();
    input.password = config.password.c_str();
    input.referer = config.referer.c_str();
    input.server_url = config.server_url.c_str();
    if (config.portal_authenticator) input.portal = config.portal_authenticator->state_->handle;

    arcauth_tokens initial{};
    if (config.initial_token) {
        auto expiry = std::chrono::duration_cast<std::chrono::milliseconds>(
            config.initial_token->expires_at.time_since_epoch()).count();
        if (expiry < 0) return std::unexpected(error{"initial OAuth token expiry is invalid", 0});
        initial.access_token = config.initial_token->access_token.c_str();
        initial.refresh_token = config.initial_token->refresh_token
            ? config.initial_token->refresh_token->c_str() : nullptr;
        initial.expires_at_ms = static_cast<std::uint64_t>(expiry);
        input.initial_token = &initial;
    }
    if (config.store && (!config.store->load || !config.store->save)) {
        return std::unexpected(error{"refresh token storage requires load and save callbacks", 0});
    }
    if (config.binding && (config.kind != authentication_kind::portal_password || config.store)) {
        return std::unexpected(error{"token binding requires portal password without storage", 0});
    }
    auto http_owner = http ? std::make_unique<transport_context>(transport_context{std::move(http)})
                           : nullptr;
    auto store_owner = config.store ? std::make_unique<store_context>(store_context{std::move(*config.store), {}})
                                    : nullptr;
    auto state = std::make_shared<authenticator::state>();
    arcauth_transport http_adapter{http_owner.release(), post, release_transport};
    arcauth_store store_adapter{store_owner.release(), load, save, release_store};
    arcauth_error failure{};
    const auto created = config.binding
        ? arcauth_create_generate_token(&input, static_cast<int>(*config.binding), config.ip.c_str(),
              config.expiration_minutes, http_adapter.context ? &http_adapter : nullptr,
              &state->handle, &failure)
        : config.kind == authentication_kind::oauth_password
        ? arcauth_create_oauth_password(&input, config.scope.empty() ? nullptr : config.scope.c_str(),
              http_adapter.context ? &http_adapter : nullptr,
              store_adapter.context ? &store_adapter : nullptr, &state->handle, &failure)
        : arcauth_create(&input, http_adapter.context ? &http_adapter : nullptr,
              store_adapter.context ? &store_adapter : nullptr, &state->handle, &failure);
    if (!created) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return std::shared_ptr<authenticator>(new authenticator(std::move(state)));
}

void authenticator::authenticate(std::string target_url, completion callback) {
    if (has_nul(target_url)) {
        callback(std::unexpected(error{"resource origin is not trusted", 0}));
        return;
    }
    auto completion_owner = std::make_unique<completion>(std::move(callback));
    arcauth_authenticate(state_->handle, target_url.c_str(), credential_complete,
                         completion_owner.release());
}

result<void> authenticator::set_interactive_login(const std::string & authorize_endpoint,
                                                  const std::string & redirect_uri,
                                                  interactive_login login) {
    if (!login || has_nul(authorize_endpoint) || has_nul(redirect_uri)) {
        return std::unexpected(error{"invalid interactive login configuration", 0});
    }
    auto owner = std::make_unique<login_context>(login_context{std::move(login)});
    arcauth_interactive_login adapter{owner.release(), authorize, release_login};
    arcauth_error failure{};
    if (!arcauth_set_interactive_login(state_->handle, authorize_endpoint.c_str(),
                                       redirect_uri.c_str(), &adapter, &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return {};
}

void authenticator::invalidate(const std::string & rejected_value) {
    if (!has_nul(rejected_value)) arcauth_invalidate(state_->handle, rejected_value.c_str());
}

result<std::shared_ptr<credential_provider>> credential_provider::from_authenticator(
    const std::shared_ptr<authenticator> & auth) {
    if (!auth) return std::unexpected(error{"authenticator is required", 0});
    auto state = std::make_shared<credential_provider::state>();
    arcauth_error failure{};
    if (!arcauth_provider_from_authenticator(auth->state_->handle, &state->handle, &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return std::shared_ptr<credential_provider>(new credential_provider(std::move(state)));
}

result<std::shared_ptr<credential_provider>> credential_provider::basic(
    const std::string & username, const std::string & password,
    const std::vector<std::string> & trusted_origins) {
    if (has_nul(username) || has_nul(password)) {
        return std::unexpected(error{"invalid Basic credentials", 0});
    }
    std::vector<const char *> origins;
    origins.reserve(trusted_origins.size());
    for (const auto & origin : trusted_origins) {
        if (has_nul(origin)) return std::unexpected(error{"invalid trusted origin", 0});
        origins.push_back(origin.c_str());
    }
    auto state = std::make_shared<credential_provider::state>();
    arcauth_error failure{};
    if (!arcauth_provider_basic(username.c_str(), password.c_str(), origins.data(), origins.size(),
                                &state->handle, &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return std::shared_ptr<credential_provider>(new credential_provider(std::move(state)));
}

result<std::shared_ptr<credential_provider>> credential_provider::chain(
    const std::vector<std::shared_ptr<credential_provider>> & providers) {
    std::vector<const arcauth_credential_provider *> handles;
    handles.reserve(providers.size());
    for (const auto & provider : providers) {
        if (!provider) return std::unexpected(error{"credential provider is required", 0});
        handles.push_back(provider->state_->handle);
    }
    auto state = std::make_shared<credential_provider::state>();
    arcauth_error failure{};
    if (!arcauth_provider_chain(handles.data(), handles.size(), &state->handle, &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return std::shared_ptr<credential_provider>(new credential_provider(std::move(state)));
}

void credential_provider::authenticate(std::string target_url, credentials_completion callback) {
    if (has_nul(target_url)) {
        callback(std::unexpected(error{"resource origin is not trusted", 0}));
        return;
    }
    auto completion = std::make_unique<credentials_completion>(std::move(callback));
    arcauth_provider_authenticate(state_->handle, target_url.c_str(), credentials_complete,
                                  completion.release());
}

void credential_provider::invalidate(const std::string & rejected_value) {
    if (!has_nul(rejected_value)) arcauth_provider_invalidate(state_->handle, rejected_value.c_str());
}

result<std::shared_ptr<cookie_session>> cookie_session::create(
    const std::vector<std::string> & trusted_origins) {
    std::vector<const char *> origins;
    origins.reserve(trusted_origins.size());
    for (const auto & origin : trusted_origins) {
        if (has_nul(origin)) return std::unexpected(error{"invalid trusted origin", 0});
        origins.push_back(origin.c_str());
    }
    auto state = std::make_shared<cookie_session::state>();
    arcauth_error failure{};
    if (!arcauth_cookie_session_create(origins.data(), origins.size(), &state->handle, &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return std::shared_ptr<cookie_session>(new cookie_session(std::move(state)));
}

result<void> cookie_session::store(const std::string & target_url, const std::string & set_cookie) {
    if (has_nul(target_url) || has_nul(set_cookie)) {
        return std::unexpected(error{"invalid cookie input", 0});
    }
    arcauth_error failure{};
    if (!arcauth_cookie_session_store(state_->handle, target_url.c_str(), set_cookie.c_str(), &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return {};
}

result<std::optional<std::string>> cookie_session::header(const std::string & target_url) const {
    if (has_nul(target_url)) return std::unexpected(error{"invalid target URL", 0});
    char * value = nullptr;
    arcauth_error failure{};
    if (!arcauth_cookie_session_header(state_->handle, target_url.c_str(), &value, &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    std::unique_ptr<char, decltype(&arcauth_string_free)> owner(value, arcauth_string_free);
    if (!value) return std::optional<std::string>{};
    return std::optional<std::string>{value};
}

void cookie_session::clear() {
    arcauth_cookie_session_clear(state_->handle);
}

result<std::shared_ptr<digest_authenticator>> digest_authenticator::create(
    const std::string & username, const std::string & password,
    const std::vector<std::string> & trusted_origins) {
    if (has_nul(username) || has_nul(password)) {
        return std::unexpected(error{"invalid Digest credentials", 0});
    }
    std::vector<const char *> origins;
    origins.reserve(trusted_origins.size());
    for (const auto & origin : trusted_origins) {
        if (has_nul(origin)) return std::unexpected(error{"invalid trusted origin", 0});
        origins.push_back(origin.c_str());
    }
    auto state = std::make_shared<digest_authenticator::state>();
    arcauth_error failure{};
    if (!arcauth_digest_create(username.c_str(), password.c_str(), origins.data(), origins.size(),
                               &state->handle, &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return std::shared_ptr<digest_authenticator>(new digest_authenticator(std::move(state)));
}

result<void> digest_authenticator::challenge(const std::string & target_url,
                                              const std::string & header) {
    if (has_nul(target_url) || has_nul(header)) {
        return std::unexpected(error{"invalid Digest challenge", 0});
    }
    arcauth_error failure{};
    if (!arcauth_digest_challenge(state_->handle, target_url.c_str(), header.c_str(), &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return {};
}

result<bool> digest_authenticator::accept_challenge(const std::string & target_url,
                                                    const std::string & header) {
    if (has_nul(header)) return std::unexpected(error{"invalid authentication challenge", 0});
    arcauth_error failure{};
    int found = 0;
    if (!arcauth_digest_find_challenge(header.c_str(), &found, &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    if (!found) return false;
    auto accepted = challenge(target_url, header);
    if (!accepted) return std::unexpected(accepted.error());
    return true;
}

result<std::optional<std::string>> digest_authenticator::authorization(
    const std::string & method, const std::string & target_url,
    std::optional<std::span<const std::byte>> body) {
    if (has_nul(method) || has_nul(target_url)) {
        return std::unexpected(error{"invalid Digest request", 0});
    }
    arcauth_error failure{};
    char * header = nullptr;
    if (!arcauth_digest_authorization(state_->handle, method.c_str(), target_url.c_str(),
            body ? reinterpret_cast<const unsigned char *>(body->data()) : nullptr,
            body ? body->size() : 0, body.has_value(), &header, &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    std::unique_ptr<char, decltype(&arcauth_string_free)> owner(header, arcauth_string_free);
    if (!header) return std::optional<std::string>{};
    return std::optional<std::string>{header};
}

result<std::shared_ptr<tls_client_identity>> tls_client_identity::create(
    std::span<const std::byte> pem, const std::vector<std::string> & trusted_origins) {
    std::vector<const char *> origins;
    origins.reserve(trusted_origins.size());
    for (const auto & origin : trusted_origins) {
        if (has_nul(origin)) return std::unexpected(error{"invalid trusted origin", 0});
        origins.push_back(origin.c_str());
    }
    auto state = std::make_shared<tls_client_identity::state>();
    arcauth_error failure{};
    if (!arcauth_client_identity_create(reinterpret_cast<const unsigned char *>(pem.data()),
                                        pem.size(), origins.data(), origins.size(),
                                        &state->handle, &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return std::shared_ptr<tls_client_identity>(new tls_client_identity(std::move(state)));
}

result<void> tls_client_identity::validate_target(const std::string & target_url) const {
    if (has_nul(target_url)) return std::unexpected(error{"invalid target URL", 0});
    arcauth_error failure{};
    if (!arcauth_client_identity_validate_target(state_->handle, target_url.c_str(), &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return {};
}

result<std::span<const std::byte>> tls_client_identity::pem() const {
    const unsigned char * data = nullptr;
    std::size_t size = 0;
    if (!arcauth_client_identity_pem(state_->handle, &data, &size)) {
        return std::unexpected(error{"cannot access client identity", 0});
    }
    return std::span<const std::byte>{reinterpret_cast<const std::byte *>(data), size};
}

result<std::shared_ptr<integrated_identity>> integrated_identity::create(
    integrated_scheme scheme, std::optional<std::pair<std::string, std::string>> credentials,
    const std::vector<std::string> & trusted_origins) {
    if (credentials && (has_nul(credentials->first) || has_nul(credentials->second))) {
        return std::unexpected(error{"invalid integrated authentication credentials", 0});
    }
    std::vector<const char *> origins;
    origins.reserve(trusted_origins.size());
    for (const auto & origin : trusted_origins) {
        if (has_nul(origin)) return std::unexpected(error{"invalid trusted origin", 0});
        origins.push_back(origin.c_str());
    }
    auto state = std::make_shared<integrated_identity::state>();
    arcauth_error failure{};
    int value;
    switch (scheme) {
    case integrated_scheme::ntlm: value = ARCAUTH_NTLM; break;
    case integrated_scheme::negotiate: value = ARCAUTH_NEGOTIATE; break;
    default: return std::unexpected(error{"unsupported integrated authentication scheme", 0});
    }
    if (!arcauth_integrated_identity_create(value,
            credentials ? credentials->first.c_str() : nullptr,
            credentials ? credentials->second.c_str() : nullptr,
            origins.data(), origins.size(), &state->handle, &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return std::shared_ptr<integrated_identity>(new integrated_identity(std::move(state)));
}

result<void> integrated_identity::validate_target(const std::string & target_url) const {
    if (has_nul(target_url)) return std::unexpected(error{"invalid target URL", 0});
    arcauth_error failure{};
    if (!arcauth_integrated_identity_validate_target(state_->handle, target_url.c_str(), &failure)) {
        auto result = std::unexpected(copy_error(&failure));
        arcauth_error_clear(&failure);
        return result;
    }
    return {};
}

result<integrated_identity_info> integrated_identity::info() const {
    int scheme = 0;
    const char * username = nullptr;
    const char * password = nullptr;
    if (!arcauth_integrated_identity_info(state_->handle, &scheme, &username, &password)) {
        return std::unexpected(error{"cannot access integrated identity", 0});
    }
    if (scheme != ARCAUTH_NTLM && scheme != ARCAUTH_NEGOTIATE) {
        return std::unexpected(error{"unsupported integrated authentication scheme", 0});
    }
    integrated_identity_info info{scheme == ARCAUTH_NTLM ? integrated_scheme::ntlm
                                                          : integrated_scheme::negotiate,
                                  std::nullopt};
    if (username && password) info.credentials.emplace(username, password);
    return info;
}

} // namespace arcauth
