# arc

Rust libraries for the ArcGIS REST API:

- **[arcauth](arcauth/)** handles ArcGIS authentication, token acquisition, and
  renewal. It also exposes a C ABI and a C++ wrapper.
- **[arcrst](arcrst/)** provides the ArcGIS REST client and resource APIs. It
  uses arcauth for authentication.

## Rust

Install the published crates as needed:

```toml
[dependencies]
arcauth = "0.1"
arcrst = "0.2"
```

In this repository, the workspace patch uses the local arcauth crate so both
crates can be developed together. The published arcrst package depends on
arcauth from crates.io; publish arcauth first.

```text
cargo test --workspace
cargo test -p arcrst --all-features
```

The minimum supported Rust version is 1.89. The arcrst README describes its
transport features and authentication setup.

## C and C++

arcauth can be built independently from the `arcauth` directory with CMake.
It requires Cargo, Rust, and a C++23 compiler. Applications may use it as a
subdirectory or install it and call `find_package(arcauth CONFIG REQUIRED)`.
Link `arcauth::rust` for the C ABI, or `arcauth::arcauth` for the C++ wrapper.
See the [arcauth README](arcauth/README.md) for the API and transport contracts.

For a Git submodule checked out at `external/arc`:

```cmake
add_subdirectory(external/arc/arcauth)
target_link_libraries(my_application PRIVATE arcauth::rust)
```

Alternatively, install arcauth and consume its CMake package:

```text
cmake -S arcauth -B build
cmake --build build --config Release
cmake --install build --config Release --prefix <install-prefix>
```

```cmake
find_package(arcauth CONFIG REQUIRED)
target_link_libraries(my_application PRIVATE arcauth::arcauth)
```

Set `CMAKE_PREFIX_PATH` to the installation prefix when configuring the
consumer. Keep the workspace `Cargo.lock` when building from a checkout.

## License

Apache-2.0. See [LICENSE](LICENSE).
