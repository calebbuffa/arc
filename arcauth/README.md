# arcauth

Authentication for the ArcGIS REST API, with Rust, C, and C++ interfaces.

Supports API keys, OAuth 2.0 with PKCE and token refresh, portal and federated
server tokens, Basic and Digest authentication, cookies, client certificates,
and NTLM/Negotiate credentials.

## Rust

Add the crate to your `Cargo.toml`:

```toml
[dependencies]
arcauth = "0.1"
```

Create an authenticator and request a credential for a trusted URL:

```rust
use arcauth::{
    provider::{Authenticator, Configuration, Kind},
    TokenPlacement,
};

fn main() -> Result<(), arcauth::provider::Error> {
    let auth = Authenticator::new(
        Configuration {
            kind: Kind::ApiKey("your-api-key".into()),
            trusted_origins: vec!["https://www.arcgis.com".into()],
            placement: TokenPlacement::EsriBearer,
            issuer_origin: String::new(),
            token_endpoint: String::new(),
            initial_token: None,
            store: None,
        },
        None,
    )?;

    auth.authenticate("https://www.arcgis.com/sharing/rest", Box::new(|result| {
        match result {
            Ok(Some(token)) => {
                // Use token.value() and token.placement() in the request.
                let _ = (token.value(), token.placement());
            }
            Ok(None) => {} // Anonymous authentication.
            Err(error) => eprintln!("Authentication failed: {error}"),
        }
    }));
    Ok(())
}
```

For renewable credentials, provide an HTTP transport and the token endpoint.
Applications supply their own HTTP transport, browser integration, and secure
token storage as needed. The transport must verify TLS, reject redirects, and
complete each request exactly once. Only send credentials to trusted origins.

## C and C++

From the repository root, build and install with CMake, Rust, Cargo, and a
C++23 compiler:

```sh
cmake -S arcauth -B build
cmake --build build --config Release
cmake --install build --config Release --prefix <install-prefix>
```

Then set `CMAKE_PREFIX_PATH` to the install prefix and link the appropriate
target:

```cmake
find_package(arcauth CONFIG REQUIRED)
target_link_libraries(my_c_app PRIVATE arcauth::rust)
target_link_libraries(my_cpp_app PRIVATE arcauth::arcauth)
```

C applications include `<arcauth/arcauth.h>`; C++ applications include
`<arcauth/arcauth.hpp>`. You can also use `add_subdirectory` with the `arcauth`
source directory. Cross-compilation requires `ARCAUTH_RUST_TARGET`.

### C example

```c
#include <arcauth/arcauth.h>
#include <stdio.h>

static void on_credential(void *context, const char *token, int placement,
                          const arcauth_error *error) {
    (void)context;
    if (error) {
        fprintf(stderr, "Authentication failed: %s\n", error->message);
    } else if (token) {
        /* Use token and placement in the request before the callback returns. */
        (void)placement;
    }
}

int main(void) {
    const char *origins[] = {"https://www.arcgis.com"};
    arcauth_config config = {0};
    config.kind = ARCAUTH_API_KEY;
    config.api_key = "your-api-key";
    config.placement = ARCAUTH_ESRI_BEARER;
    config.trusted_origins = origins;
    config.trusted_origin_count = 1;

    arcauth_authenticator *auth = NULL;
    arcauth_error error = {0};
    if (!arcauth_create(&config, NULL, NULL, &auth, &error)) {
        fprintf(stderr, "Authentication setup failed: %s\n", error.message);
        arcauth_error_clear(&error);
        return 1;
    }

    arcauth_authenticate(auth, "https://www.arcgis.com/sharing/rest",
                         on_credential, NULL);
    arcauth_authenticator_free(auth);
    return 0;
}
```

### C++ example

```cpp
#include <arcauth/arcauth.hpp>
#include <iostream>

int main() {
    arcauth::configuration config;
    config.kind = arcauth::authentication_kind::api_key;
    config.api_key = "your-api-key";
    config.placement = arcauth::token_placement::esri_bearer;
    config.trusted_origins = {"https://www.arcgis.com"};

    auto auth = arcauth::authenticator::create(config);
    if (!auth) {
        std::cerr << "Authentication setup failed: " << auth.error().message << '\n';
        return 1;
    }

    (*auth)->authenticate("https://www.arcgis.com/sharing/rest", [](auto result) {
        if (!result) {
            std::cerr << "Authentication failed: " << result.error().message << '\n';
        } else if (*result) {
            // Use (*result)->value and (*result)->placement in the request.
        }
    });
}
```

These API-key examples complete immediately. Other authentication methods may
complete asynchronously: keep callback context and transport dependencies alive
until completion. C callback results are borrowed and must be copied if needed
after the callback returns.

## Documentation

See the [Rust API documentation](https://docs.rs/arcauth) and the C and C++
headers for API details and ownership requirements.

Licensed under Apache-2.0.
