cmake_minimum_required(VERSION 3.5.0)
project(gridcraft)
set(NATIVERENDER_ROOT_PATH ${CMAKE_CURRENT_SOURCE_DIR})
include_directories(${NATIVERENDER_ROOT_PATH} ${NATIVERENDER_ROOT_PATH}/include)

# libgridcraft_bridge.a is the cross-compiled (aarch64-unknown-linux-ohos) Rust staticlib
# holding the vendored upstream GridCraft core crates plus the C ABI bridge. CI copies it
# into prebuilt/ before running hvigor.
set(GRIDCRAFT_BRIDGE ${CMAKE_CURRENT_SOURCE_DIR}/prebuilt/libgridcraft_bridge.a)

add_library(gridcraft SHARED napi_init.cpp)
target_link_libraries(gridcraft PUBLIC
    ${GRIDCRAFT_BRIDGE}
    libace_napi.z.so
    libhilog_ndk.z.so
    libtime_service_ndk.so
    dl
    m)
