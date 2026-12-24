cmake_minimum_required(VERSION 3.5.0)
project(designcraft)
set(NATIVERENDER_ROOT_PATH ${CMAKE_CURRENT_SOURCE_DIR})
include_directories(${NATIVERENDER_ROOT_PATH} ${NATIVERENDER_ROOT_PATH}/include)

# libdesigncraft_bridge.a is the cross-compiled (aarch64-unknown-linux-ohos) Rust staticlib
# holding the vendored upstream designcraft core crates plus the C ABI bridge.
set(DESIGNCRAFT_BRIDGE ${CMAKE_CURRENT_SOURCE_DIR}/prebuilt/libdesigncraft_bridge.a)

add_library(designcraft SHARED napi_init.cpp)
target_link_libraries(designcraft PUBLIC
    ${DESIGNCRAFT_BRIDGE}
    libace_napi.z.so
    libhilog_ndk.z.so
    dl
    m)
