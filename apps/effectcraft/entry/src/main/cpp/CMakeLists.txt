cmake_minimum_required(VERSION 3.5.0)
project(effectcraft)
set(NATIVERENDER_ROOT_PATH ${CMAKE_CURRENT_SOURCE_DIR})
include_directories(${NATIVERENDER_ROOT_PATH} ${NATIVERENDER_ROOT_PATH}/include)

# libeffectcraft_bridge.a is the cross-compiled (aarch64-unknown-linux-ohos) Rust staticlib
# holding the vendored upstream effectcraft core crates plus the C ABI bridge.
set(EFFECTCRAFT_BRIDGE ${CMAKE_CURRENT_SOURCE_DIR}/prebuilt/libeffectcraft_bridge.a)

add_library(effectcraft SHARED napi_init.cpp)
target_link_libraries(effectcraft PUBLIC
    ${EFFECTCRAFT_BRIDGE}
    libace_napi.z.so
    libhilog_ndk.z.so
    dl
    m)
