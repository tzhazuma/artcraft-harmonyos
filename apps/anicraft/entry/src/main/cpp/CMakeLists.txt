cmake_minimum_required(VERSION 3.5.0)
project(anicraft)
set(NATIVERENDER_ROOT_PATH ${CMAKE_CURRENT_SOURCE_DIR})
include_directories(${NATIVERENDER_ROOT_PATH} ${NATIVERENDER_ROOT_PATH}/include)

# libanicraft_bridge.a is the cross-compiled (aarch64-unknown-linux-ohos) Rust staticlib
# holding the vendored upstream AniCraft core crates (doc, geom, actions, audio, render, gpu +
# wgpu 30) plus the C ABI bridge.
set(ANICRAFT__BRIDGE ${CMAKE_CURRENT_SOURCE_DIR}/prebuilt/libanicraft_bridge.a)

# ohaudio_bridge.cpp uses the OpenHarmony NDK OHAudio API (ohaudio headers + libohaudio.so
# from the OHOS sysroot); the NEEDED entry libohaudio.so resolves to the device system lib.
add_library(anicraft SHARED napi_init.cpp ohaudio_bridge.cpp)
target_link_libraries(anicraft PUBLIC
    ${ANICRAFT__BRIDGE}
    ohaudio
    libace_napi.z.so
    libhilog_ndk.z.so
    dl
    m)
