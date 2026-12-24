cmake_minimum_required(VERSION 3.5.0)
project(cadcraft)
set(NATIVERENDER_ROOT_PATH ${CMAKE_CURRENT_SOURCE_DIR})
include_directories(${NATIVERENDER_ROOT_PATH} ${NATIVERENDER_ROOT_PATH}/include)

# libcadcraft_bridge.a is the cross-compiled (aarch64-unknown-linux-ohos) Rust staticlib
# holding the vendored upstream cadcraft-geom crate plus the C ABI bridge.
set(CADCRAFT_BRIDGE ${CMAKE_CURRENT_SOURCE_DIR}/prebuilt/libcadcraft_bridge.a)

add_library(cadcraft SHARED napi_init.cpp)
target_link_libraries(cadcraft PUBLIC
    ${CADCRAFT_BRIDGE}
    libace_napi.z.so
    libhilog_ndk.z.so
    dl
    m)
