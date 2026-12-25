cmake_minimum_required(VERSION 3.5.0)
project(texturecraft)
set(NATIVERENDER_ROOT_PATH ${CMAKE_CURRENT_SOURCE_DIR})
include_directories(${NATIVERENDER_ROOT_PATH} ${NATIVERENDER_ROOT_PATH}/include)

# libtexturecraft_bridge.a is the cross-compiled (aarch64-unknown-linux-ohos) Rust staticlib
# holding the vendored upstream TextureCraft core crates plus the C ABI bridge.
set(TEXTURECRAFT__BRIDGE ${CMAKE_CURRENT_SOURCE_DIR}/prebuilt/libtexturecraft_bridge.a)

add_library(texturecraft SHARED napi_init.cpp)
target_link_libraries(texturecraft PUBLIC
    ${TEXTURECRAFT__BRIDGE}
    libace_napi.z.so
    libhilog_ndk.z.so
    dl
    m)
