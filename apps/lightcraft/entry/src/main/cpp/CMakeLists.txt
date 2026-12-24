cmake_minimum_required(VERSION 3.5.0)
project(lightcraft)
set(NATIVERENDER_ROOT_PATH ${CMAKE_CURRENT_SOURCE_DIR})
include_directories(${NATIVERENDER_ROOT_PATH} ${NATIVERENDER_ROOT_PATH}/include)

# liblightcraft_bridge.a is the cross-compiled (aarch64-unknown-linux-ohos) Rust staticlib
# holding the vendored upstream lightcraft core crates plus the C ABI bridge.
set(LIGHTCRAFT_BRIDGE ${CMAKE_CURRENT_SOURCE_DIR}/prebuilt/liblightcraft_bridge.a)

add_library(lightcraft SHARED napi_init.cpp)
target_link_libraries(lightcraft PUBLIC
    ${LIGHTCRAFT_BRIDGE}
    libace_napi.z.so
    libhilog_ndk.z.so
    dl
    m)
