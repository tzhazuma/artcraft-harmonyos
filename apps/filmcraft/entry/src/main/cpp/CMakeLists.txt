cmake_minimum_required(VERSION 3.5.0)
project(filmcraft)
set(NATIVERENDER_ROOT_PATH ${CMAKE_CURRENT_SOURCE_DIR})
include_directories(${NATIVERENDER_ROOT_PATH} ${NATIVERENDER_ROOT_PATH}/include)

# libfilmcraft_bridge.a is the cross-compiled (aarch64-unknown-linux-ohos) Rust staticlib
# holding the vendored upstream filmcraft core crates plus the C ABI bridge.
set(FILMCRAFT_BRIDGE ${CMAKE_CURRENT_SOURCE_DIR}/prebuilt/libfilmcraft_bridge.a)

add_library(filmcraft SHARED napi_init.cpp)
target_link_libraries(filmcraft PUBLIC
    ${FILMCRAFT_BRIDGE}
    libace_napi.z.so
    libhilog_ndk.z.so
    dl
    m)
