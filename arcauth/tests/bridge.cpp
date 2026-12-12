#include <arcauth/arcauth.hpp>
#undef NDEBUG
#include <cassert>
#include <stdexcept>

int main() {
    arcauth::configuration config;
    config.kind = arcauth::authentication_kind::client_credentials;
    config.trusted_origins = {"https://example.test"};
    config.issuer_origin = "https://issuer.test";
    config.token_endpoint = "https://issuer.test/token";
    config.client_id = "client";
    config.client_secret = "secret";
    int posts = 0;
    arcauth::transport transport = [&posts](arcauth::http_request request, auto complete) {
        ++posts;
        assert(request.url == "https://issuer.test/token");
        complete(arcauth::http_response{200, R"({"access_token":"issued","expires_in":120})"});
        throw std::runtime_error("throw after completion");
    };
    auto auth = arcauth::authenticator::create(std::move(config), std::move(transport));
    assert(auth);
    for (int i = 0; i != 2; ++i) {
        (*auth)->authenticate("https://example.test/resource", [](auto result) {
            assert(result && *result && (*result)->value == "issued");
        });
    }
    assert(posts == 1);
    (*auth)->invalidate("issued");
    (*auth)->authenticate("https://example.test/resource", [](auto result) {
        assert(result && *result && (*result)->value == "issued");
    });
    assert(posts == 2);
    auto invalid_url = std::string("https://example.test", 20) + '\0' + ".attacker.test";
    (*auth)->authenticate(invalid_url, [](auto result) { assert(!result); });
    assert(posts == 2);

    arcauth::configuration bound;
    bound.kind = arcauth::authentication_kind::portal_password;
    bound.binding = arcauth::token_binding::request_ip;
    bound.trusted_origins = {"https://example.test"};
    bound.issuer_origin = "https://issuer.test";
    bound.token_endpoint = "https://issuer.test/token";
    bound.username = "user";
    bound.password = "password";
    bound.expiration_minutes = 60;
    auto bound_auth = arcauth::authenticator::create(std::move(bound),
        [](arcauth::http_request request, auto complete) {
            assert(request.body.find("client=requestip") != std::string::npos);
            assert(request.body.find("expiration=60") != std::string::npos);
            complete(arcauth::http_response{200, R"({"token":"issued","expires":4102444800000})"});
        });
    assert(bound_auth);
    (*bound_auth)->authenticate("https://example.test", [](auto result) {
        assert(result && *result && (*result)->value == "issued");
    });

    arcauth::configuration key;
    key.kind = arcauth::authentication_kind::api_key;
    key.api_key = "token";
    key.placement = arcauth::token_placement::esri_bearer;
    key.trusted_origins = {"https://example.test"};
    auto key_auth = arcauth::authenticator::create(std::move(key));
    auto basic = arcauth::credential_provider::basic("user", "password", {"https://example.test"});
    assert(key_auth && basic);
    auto token = arcauth::credential_provider::from_authenticator(*key_auth);
    assert(token);
    auto chain = arcauth::credential_provider::chain({*basic, *token});
    assert(chain);
    (*chain)->authenticate("https://example.test", [](auto result) {
        assert(result && result->size() == 2);
        assert(std::get<arcauth::basic_credential>((*result)[0]).authorization == "Basic dXNlcjpwYXNzd29yZA==");
        assert(std::get<arcauth::credential>((*result)[1]).value == "token");
    });
    (*chain)->authenticate("https://other.test", [](auto result) { assert(!result); });

    const std::string secret = "client identity";
    auto identity = arcauth::tls_client_identity::create(
        std::as_bytes(std::span(secret)), {"https://example.test"});
    assert(identity);
    auto bytes = (*identity)->pem();
    assert(bytes && bytes->size() == secret.size());
    assert((*identity)->validate_target("https://example.test/resource"));
    assert(!(*identity)->validate_target("https://other.test/resource"));

    arcauth::configuration renewable;
    renewable.kind = arcauth::authentication_kind::refresh_token;
    renewable.trusted_origins = {"https://example.test"};
    renewable.issuer_origin = "https://issuer.test";
    renewable.token_endpoint = "https://issuer.test/token";
    renewable.client_id = "client";
    renewable.refresh_token = "old";
    auto recovery = arcauth::authenticator::create(std::move(renewable),
        [](arcauth::http_request request, auto complete) {
            if (request.body.find("grant_type=refresh_token") != std::string::npos) {
                complete(arcauth::http_response{400, R"({"error":"invalid_grant"})"});
            } else {
                assert(request.body.find("grant_type=authorization_code") != std::string::npos);
                complete(arcauth::http_response{200,
                    R"({"access_token":"recovered","refresh_token":"new","expires_in":120})"});
            }
        });
    assert(recovery);
    assert((*recovery)->set_interactive_login("https://issuer.test/authorize", "app://redirect",
        [](std::string url, std::string redirect, auto complete) {
            assert(redirect == "app://redirect");
            auto start = url.find("&state=") + 7;
            auto end = url.find('&', start);
            assert(end != std::string::npos);
            complete(arcauth::authorization_response{redirect, url.substr(start, end - start), "code"});
        }));
    (*recovery)->authenticate("https://example.test", [](auto result) {
        assert(result && *result && (*result)->value == "recovered");
    });

    arcauth::configuration first;
    first.kind = arcauth::authentication_kind::interactive;
    first.trusted_origins = {"https://example.test"};
    first.issuer_origin = "https://issuer.test";
    first.token_endpoint = "https://issuer.test/token";
    first.client_id = "client";
    auto login = arcauth::authenticator::create(std::move(first),
        [](arcauth::http_request request, auto complete) {
            assert(request.body.find("grant_type=authorization_code") != std::string::npos);
            complete(arcauth::http_response{200, R"({"access_token":"first","expires_in":120})"});
        });
    assert(login);
    assert((*login)->set_interactive_login("https://issuer.test/authorize", "app://redirect",
        [](std::string url, std::string redirect, auto complete) {
            auto start = url.find("&state=") + 7;
            auto end = url.find('&', start);
            assert(end != std::string::npos);
            complete(arcauth::authorization_response{redirect, url.substr(start, end - start), "code"});
        }));
    (*login)->authenticate("https://example.test", [](auto result) {
        assert(result && *result && (*result)->value == "first");
    });
}
