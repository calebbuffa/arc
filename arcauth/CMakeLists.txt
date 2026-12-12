cmake_minimum_required(VERSION 3.25)
project(arcauth VERSION 0.1.0 LANGUAGES C CXX)

include(GNUInstallDirs)
include(CMakePackageConfigHelpers)
include(CTest)
find_package(Threads REQUIRED)
find_program(CARGO_EXECUTABLE cargo REQUIRED)

execute_process(
    COMMAND "${CARGO_EXECUTABLE}" locate-project --workspace --message-format plain
        --manifest-path "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml"
    RESULT_VARIABLE cargo_project_result
    OUTPUT_VARIABLE cargo_workspace_manifest
    ERROR_VARIABLE cargo_project_error
    OUTPUT_STRIP_TRAILING_WHITESPACE)
if(NOT cargo_project_result EQUAL 0)
    message(FATAL_ERROR "Cannot locate the Cargo workspace: ${cargo_project_error}")
endif()
get_filename_component(cargo_workspace_dir "${cargo_workspace_manifest}" DIRECTORY)

set(ARCAUTH_RUST_TARGET "" CACHE STRING "Cargo target triple for the Rust authentication library")
if(CMAKE_CROSSCOMPILING AND NOT ARCAUTH_RUST_TARGET)
    message(FATAL_ERROR "Cross compilation requires ARCAUTH_RUST_TARGET")
endif()

set(cargo_args build --release --locked
    --manifest-path "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml"
    --target-dir "${CMAKE_CURRENT_BINARY_DIR}/cargo")
set(cargo_output_dir "${CMAKE_CURRENT_BINARY_DIR}/cargo")
if(ARCAUTH_RUST_TARGET)
    list(APPEND cargo_args --target "${ARCAUTH_RUST_TARGET}")
    string(APPEND cargo_output_dir "/${ARCAUTH_RUST_TARGET}")
endif()
set(rust_filename "${CMAKE_STATIC_LIBRARY_PREFIX}arcauth_rust${CMAKE_STATIC_LIBRARY_SUFFIX}")
set(rust_library "${CMAKE_CURRENT_BINARY_DIR}/${rust_filename}")
file(GLOB_RECURSE rust_sources CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/src/*.rs")
add_custom_command(OUTPUT "${rust_library}"
    COMMAND "${CARGO_EXECUTABLE}" ${cargo_args}
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different
        "${cargo_output_dir}/release/${CMAKE_STATIC_LIBRARY_PREFIX}arcauth${CMAKE_STATIC_LIBRARY_SUFFIX}"
        "${rust_library}"
    DEPENDS ${rust_sources} "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml"
        "${cargo_workspace_manifest}" "${cargo_workspace_dir}/Cargo.lock"
    VERBATIM)
add_custom_target(arcauth_rust_build DEPENDS "${rust_library}")
add_library(arcauth::rust STATIC IMPORTED GLOBAL)
set_target_properties(arcauth::rust PROPERTIES
    IMPORTED_LOCATION "${rust_library}"
    INTERFACE_INCLUDE_DIRECTORIES "${CMAKE_CURRENT_SOURCE_DIR}/include")
add_dependencies(arcauth::rust arcauth_rust_build)
if(WIN32)
    set_property(TARGET arcauth::rust PROPERTY INTERFACE_LINK_LIBRARIES
        "ntdll;userenv;ws2_32;dbghelp;synchronization")
else()
    set_property(TARGET arcauth::rust PROPERTY INTERFACE_LINK_LIBRARIES
        "Threads::Threads;${CMAKE_DL_LIBS};m")
endif()

add_library(arcauth STATIC src/arcauth.cpp)
add_library(arcauth::arcauth ALIAS arcauth)
target_compile_features(arcauth PUBLIC cxx_std_23)
set_target_properties(arcauth PROPERTIES CXX_EXTENSIONS OFF)
target_include_directories(arcauth PUBLIC
    "$<BUILD_INTERFACE:${CMAKE_CURRENT_SOURCE_DIR}/include>"
    "$<INSTALL_INTERFACE:${CMAKE_INSTALL_INCLUDEDIR}>")
target_link_libraries(arcauth PUBLIC arcauth::rust)

if(BUILD_TESTING)
    add_executable(arcauth_c_test tests/abi.c)
    target_link_libraries(arcauth_c_test PRIVATE arcauth::rust)
    add_test(NAME arcauth.c-abi COMMAND arcauth_c_test)
    add_executable(arcauth_cpp_test tests/bridge.cpp)
    target_link_libraries(arcauth_cpp_test PRIVATE arcauth::arcauth)
    add_test(NAME arcauth.cpp-bridge COMMAND arcauth_cpp_test)
endif()

install(TARGETS arcauth EXPORT arcauth-targets
    ARCHIVE DESTINATION "${CMAKE_INSTALL_LIBDIR}")
install(FILES "${rust_library}" DESTINATION "${CMAKE_INSTALL_LIBDIR}")
install(DIRECTORY include/arcauth DESTINATION "${CMAKE_INSTALL_INCLUDEDIR}")
install(EXPORT arcauth-targets NAMESPACE arcauth::
    DESTINATION "${CMAKE_INSTALL_LIBDIR}/cmake/arcauth")
configure_package_config_file(cmake/arcauth-config.cmake.in
    "${CMAKE_CURRENT_BINARY_DIR}/arcauth-config.cmake"
    INSTALL_DESTINATION "${CMAKE_INSTALL_LIBDIR}/cmake/arcauth"
    PATH_VARS CMAKE_INSTALL_LIBDIR CMAKE_INSTALL_INCLUDEDIR)
write_basic_package_version_file("${CMAKE_CURRENT_BINARY_DIR}/arcauth-config-version.cmake"
    VERSION "${PROJECT_VERSION}" COMPATIBILITY SameMajorVersion)
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/arcauth-config.cmake"
    "${CMAKE_CURRENT_BINARY_DIR}/arcauth-config-version.cmake"
    DESTINATION "${CMAKE_INSTALL_LIBDIR}/cmake/arcauth")
