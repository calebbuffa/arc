#pragma once

#include <atomic>
#include <chrono>
#include <cstdint>
#include <expected>
#include <functional>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <utility>
#include <variant>
#include <vector>

namespace arcauth {

struct error {
    std::string message;
    int http_status = 0;
};

template <typename Value>
using result = std::expected<Value, error>;

enum class token_placement {
    bearer,
    esri_bearer,
    query,
};

struct credential {
    std::string value;
    token_placement placement = token_placement::bearer;
};

struct basic_credential {
    std::string authorization;
};

using request_credential = std::variant<credential, basic_credential>;
using credentials_completion = std::function<void(result<std::vector<request_credential>>)>;

using completion = std::function<void(result<std::optional<credential>>)>;

struct http_request {
    std::string url;
    std::string body;
    std::vector<std::pair<std::string, std::string>> headers;
};

struct http_response {
    int status = 0;
    std::string body;
};

// The transport must POST without recursive resource authentication, enforce TLS, refuse redirects,
// never throw, and invoke its callback exactly once. It may invoke callbacks inline or on another
// thread. Transport and completion callbacks must be safe to invoke from any thread and not throw.
using transport = std::function<void(http_request, std::function<void(result<http_response>)>)>;

struct token_store {
    // Secure storage callbacks must be thread-safe and must not throw.
    std::function<result<std::optional<std::string>>()> load;
    std::function<result<void>(const std::string &)> save;
};

struct oauth_tokens {
    std::string access_token;
    std::optional<std::string> refresh_token;
    std::chrono::system_clock::time_point expires_at;
};

using oauth_completion = std::function<void(result<oauth_tokens>)>;

struct authorization_response {
    std::string redirect_uri;
    std::string state;
    std::string code;
};

// The host opens the URL and reports the actual redirect URI without OAuth response
// parameters. The completion is called exactly once; callbacks must be thread-safe.
using interactive_login = std::function<void(std::string authorize_url, std::string redirect_uri,
                                             std::function<void(result<authorization_response>)>)>;

struct authorization_session {
    std::string authorize_url;
    std::string token_url;
    std::string client_id;
    std::string redirect_uri;
    std::string state;
    std::string verifier;
    std::shared_ptr<std::atomic_bool> used;
    std::shared_ptr<void> native;
};

// Both endpoints must have the same HTTPS origin. The redirect URI must exactly match the
// registered URI; callers must validate the received redirect URI before passing its parameters.
result<authorization_session> begin_authorization(const std::string & authorize_endpoint,
                                                  const std::string & token_endpoint,
                                                  const std::string & client_id,
                                                  const std::string & redirect_uri);

// The session is single-use, including across copies. Securely retain its verifier.
void exchange_authorization_code(transport http, authorization_session session,
                                 std::string returned_state, std::string code,
                                 oauth_completion callback);

enum class authentication_kind {
    anonymous,
    api_key,
    client_credentials,
    refresh_token,
    portal_password,
    federated_server,
    oauth_password,
    portal_discovery,
    interactive,
};

enum class token_binding {
    referer,
    ip,
    request_ip,
};

class authenticator;

struct configuration {
    authentication_kind kind = authentication_kind::anonymous;
    // Exact allowed HTTPS origins for resource URLs. Paths are not an authorization boundary.
    std::vector<std::string> trusted_origins;
    token_placement placement = token_placement::bearer;
    // The configured token endpoint must share the exact issuer origin.
    std::string issuer_origin;
    std::string token_endpoint;
    std::string client_id;
    std::string client_secret;
    std::string scope;
    std::string refresh_token;
    // Optional initial OAuth result, for example from exchange_authorization_code.
    std::optional<oauth_tokens> initial_token;
    std::string api_key;
    std::string username;
    std::string password;
    std::string referer;
    // When set, use generateToken with the selected binding. Otherwise portal_password
    // retains its original referer-bound behavior.
    std::optional<token_binding> binding;
    std::string ip;
    std::uint32_t expiration_minutes = 0;
    // Federated exchange: the server URL must share an explicitly trusted resource origin.
    std::string server_url;
    std::shared_ptr<authenticator> portal_authenticator;
    std::optional<token_store> store;
};

class authenticator : public std::enable_shared_from_this<authenticator> {
public:
    // All credentials and injected callbacks remain owned by the authenticator. The store, if
    // supplied for refresh_token, is consulted at creation and updated on token rotation.
    static result<std::shared_ptr<authenticator>> create(configuration config, transport http = {});

    // On a rejected refresh grant, obtain a new PKCE authorization through the host.
    result<void> set_interactive_login(const std::string & authorize_endpoint,
                                       const std::string & redirect_uri, interactive_login login);

    // Thread-safe. Provided the injected callbacks honor their contracts, completion is called
    // exactly once, possibly inline or on a transport thread. Concurrent refreshes are coalesced.
    // Submission exceptions are reported to queued waiters when possible. Allocation failures
    // while preparing or delivering a completion can still throw; callbacks must not throw.
    // Keep transport dependencies alive until completion. Cancellation is not supported.
    void authenticate(std::string target_url, completion callback);

    // Evicts only the matching cached token; it does not retry or change fixed API keys.
    void invalidate(const std::string & rejected_value);

private:
    friend class credential_provider;
    struct state;
    explicit authenticator(std::shared_ptr<state> state);
    std::shared_ptr<state> state_;
};

class credential_provider {
public:
    static result<std::shared_ptr<credential_provider>> from_authenticator(
        const std::shared_ptr<authenticator> & authenticator);
    static result<std::shared_ptr<credential_provider>> basic(
        const std::string & username, const std::string & password,
        const std::vector<std::string> & trusted_origins);
    static result<std::shared_ptr<credential_provider>> chain(
        const std::vector<std::shared_ptr<credential_provider>> & providers);

    void authenticate(std::string target_url, credentials_completion callback);
    void invalidate(const std::string & rejected_value);

private:
    struct state;
    explicit credential_provider(std::shared_ptr<state> state);
    std::shared_ptr<state> state_;
};

class cookie_session {
public:
    static result<std::shared_ptr<cookie_session>> create(
        const std::vector<std::string> & trusted_origins);
    result<void> store(const std::string & target_url, const std::string & set_cookie);
    result<std::optional<std::string>> header(const std::string & target_url) const;
    void clear();

private:
    struct state;
    explicit cookie_session(std::shared_ptr<state> state);
    std::shared_ptr<state> state_;
};

class digest_authenticator {
public:
    static result<std::shared_ptr<digest_authenticator>> create(
        const std::string & username, const std::string & password,
        const std::vector<std::string> & trusted_origins);
    result<void> challenge(const std::string & target_url, const std::string & header);
    result<bool> accept_challenge(const std::string & target_url, const std::string & header);
    result<std::optional<std::string>> authorization(
        const std::string & method, const std::string & target_url,
        std::optional<std::span<const std::byte>> body);

private:
    struct state;
    explicit digest_authenticator(std::shared_ptr<state> state);
    std::shared_ptr<state> state_;
};

class tls_client_identity {
public:
    static result<std::shared_ptr<tls_client_identity>> create(
        std::span<const std::byte> pem, const std::vector<std::string> & trusted_origins);
    result<void> validate_target(const std::string & target_url) const;
    // Secret bytes remain valid only while this identity is retained.
    result<std::span<const std::byte>> pem() const;

private:
    struct state;
    explicit tls_client_identity(std::shared_ptr<state> state);
    std::shared_ptr<state> state_;
};

enum class integrated_scheme { ntlm, negotiate };

struct integrated_identity_info {
    integrated_scheme scheme;
    std::optional<std::pair<std::string, std::string>> credentials;
};

class integrated_identity {
public:
    static result<std::shared_ptr<integrated_identity>> create(
        integrated_scheme scheme, std::optional<std::pair<std::string, std::string>> credentials,
        const std::vector<std::string> & trusted_origins);
    result<void> validate_target(const std::string & target_url) const;
    result<integrated_identity_info> info() const;

private:
    struct state;
    explicit integrated_identity(std::shared_ptr<state> state);
    std::shared_ptr<state> state_;
};

}  // namespace arcauth
