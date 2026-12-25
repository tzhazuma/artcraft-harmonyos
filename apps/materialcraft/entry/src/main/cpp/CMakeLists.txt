cmake_minimum_required(VERSION 3.5.0)
project(materialcraft)
set(NATIVERENDER_ROOT_PATH ${CMAKE_CURRENT_SOURCE_DIR})
include_directories(${NATIVERENDER_ROOT_PATH} ${NATIVERENDER_ROOT_PATH}/include)

# libmaterialcraft_bridge.a is the cross-compiled (aarch64-unknown-linux-ohos) Rust staticlib
# holding the vendored upstream MaterialCraft core crates plus the C ABI bridge.
set(MATERIALCRAFT__BRIDGE ${CMAKE_CURRENT_SOURCE_DIR}/prebuilt/libmaterialcraft_bridge.a)

add_library(materialcraft SHARED napi_init.cpp)
target_link_libraries(materialcraft PUBLIC
    ${MATERIALCRAFT__BRIDGE}
    libace_napi.z.so
    libhilog_ndk.z.so
    dl
    m)
