// OHAudio (NDK libohaudio.so) renderer bridge for the AniCraft HarmonyOS shell.
// Real speaker output: OH_AudioStreamBuilder -> OH_AudioRenderer with an OnWriteData
// callback that pulls 16-bit stereo PCM from the loop buffer filled by the Rust bridge
// (mixed by upstream anicraft-audio). No ArkTS audio APIs are used.

#include <ohaudio/native_audiostreambuilder.h>
#include <ohaudio/native_audiorenderer.h>
#include <ohaudio/native_audiostream_base.h>

#include <algorithm>
#include <atomic>
#include <cstdint>
#include <cstring>
#include <mutex>
#include <string>
#include <vector>

namespace {

std::mutex g_api_mu;
std::mutex g_buf_mu;
OH_AudioStreamBuilder* g_builder = nullptr;
OH_AudioRenderer* g_renderer = nullptr;
std::string g_error;

std::vector<int16_t> g_pcm;
size_t g_cursor = 0;
bool g_loop = true;

std::atomic<int32_t> g_state{0}; // 0 stopped, 1 playing, 2 paused, 3 error
std::atomic<int32_t> g_channels{2};
std::atomic<int64_t> g_frames_played{0};
std::atomic<int64_t> g_callbacks{0};
std::atomic<int64_t> g_underflows{0};
std::atomic<int64_t> g_bytes_written{0};

int32_t fail_locked(const char* step, int32_t code) {
    g_state.store(3);
    g_error = std::string(step) + " returned " + std::to_string(code);
    return code != 0 ? code : static_cast<int32_t>(AUDIOSTREAM_ERROR_SYSTEM);
}

void cleanup_locked() {
    if (g_renderer != nullptr) {
        OH_AudioRenderer_Stop(g_renderer);
        OH_AudioRenderer_Release(g_renderer);
        g_renderer = nullptr;
    }
    if (g_builder != nullptr) {
        OH_AudioStreamBuilder_Destroy(g_builder);
        g_builder = nullptr;
    }
}

int32_t WriteData(OH_AudioRenderer* renderer, void* userData, void* buffer, int32_t length) {
    (void)renderer;
    (void)userData;
    if (buffer == nullptr || length <= 0) {
        return 0;
    }
    int16_t* out = static_cast<int16_t*>(buffer);
    int32_t total = length / static_cast<int32_t>(sizeof(int16_t));
    if (total <= 0) {
        return 0;
    }
    g_callbacks.fetch_add(1);
    int32_t produced = 0;
    bool under = false;
    {
        std::lock_guard<std::mutex> lk(g_buf_mu);
        const size_t avail = g_pcm.size();
        if (avail == 0) {
            std::memset(out, 0, static_cast<size_t>(length));
            g_underflows.fetch_add(1);
            return 0;
        }
        while (produced < total) {
            if (g_cursor >= avail) {
                if (g_loop) {
                    g_cursor = 0;
                } else {
                    under = true;
                    break;
                }
            }
            size_t n = std::min(static_cast<size_t>(total - produced), avail - g_cursor);
            std::memcpy(out + produced, g_pcm.data() + g_cursor, n * sizeof(int16_t));
            produced += static_cast<int32_t>(n);
            g_cursor += n;
        }
    }
    if (produced < total) {
        std::memset(out + produced, 0, static_cast<size_t>(total - produced) * sizeof(int16_t));
        under = true;
    }
    if (under) {
        g_underflows.fetch_add(1);
    }
    int32_t channels = g_channels.load();
    if (channels < 1) {
        channels = 1;
    }
    g_frames_played.fetch_add(static_cast<int64_t>(produced / channels));
    g_bytes_written.fetch_add(static_cast<int64_t>(produced) * 2);
    return 0;
}

} // namespace

extern "C" {

int32_t an_ohaudio_start(int32_t sample_rate, int32_t channels) {
    std::lock_guard<std::mutex> lk(g_api_mu);
    cleanup_locked();
    g_error.clear();
    if (sample_rate < 8000 || sample_rate > 192000 || channels < 1 || channels > 2) {
        g_state.store(3);
        g_error = "invalid sample_rate/channels";
        return static_cast<int32_t>(AUDIOSTREAM_ERROR_INVALID_PARAM);
    }
    g_channels.store(channels);
    OH_AudioStreamBuilder* builder = nullptr;
    int32_t rc = static_cast<int32_t>(OH_AudioStreamBuilder_Create(&builder, AUDIOSTREAM_TYPE_RENDERER));
    if (rc != 0 || builder == nullptr) {
        if (builder != nullptr) {
            OH_AudioStreamBuilder_Destroy(builder);
        }
        return fail_locked("OH_AudioStreamBuilder_Create", rc);
    }
    g_builder = builder;

    rc = static_cast<int32_t>(OH_AudioStreamBuilder_SetSamplingRate(builder, sample_rate));
    if (rc != 0) return fail_locked("OH_AudioStreamBuilder_SetSamplingRate", rc);
    rc = static_cast<int32_t>(OH_AudioStreamBuilder_SetChannelCount(builder, channels));
    if (rc != 0) return fail_locked("OH_AudioStreamBuilder_SetChannelCount", rc);
    rc = static_cast<int32_t>(OH_AudioStreamBuilder_SetSampleFormat(builder, AUDIOSTREAM_SAMPLE_S16LE));
    if (rc != 0) return fail_locked("OH_AudioStreamBuilder_SetSampleFormat", rc);
    rc = static_cast<int32_t>(OH_AudioStreamBuilder_SetEncodingType(builder, AUDIOSTREAM_ENCODING_TYPE_RAW));
    if (rc != 0) return fail_locked("OH_AudioStreamBuilder_SetEncodingType", rc);
    rc = static_cast<int32_t>(OH_AudioStreamBuilder_SetLatencyMode(builder, AUDIOSTREAM_LATENCY_MODE_NORMAL));
    if (rc != 0) return fail_locked("OH_AudioStreamBuilder_SetLatencyMode", rc);
    rc = static_cast<int32_t>(OH_AudioStreamBuilder_SetRendererInfo(builder, AUDIOSTREAM_USAGE_MUSIC));
    if (rc != 0) return fail_locked("OH_AudioStreamBuilder_SetRendererInfo", rc);

    OH_AudioRenderer_Callbacks callbacks;
    std::memset(&callbacks, 0, sizeof(callbacks));
    callbacks.OH_AudioRenderer_OnWriteData = WriteData;
    rc = static_cast<int32_t>(OH_AudioStreamBuilder_SetRendererCallback(builder, callbacks, nullptr));
    if (rc != 0) return fail_locked("OH_AudioStreamBuilder_SetRendererCallback", rc);

    OH_AudioRenderer* renderer = nullptr;
    rc = static_cast<int32_t>(OH_AudioStreamBuilder_GenerateRenderer(builder, &renderer));
    OH_AudioStreamBuilder_Destroy(builder);
    g_builder = nullptr;
    if (rc != 0 || renderer == nullptr) {
        return fail_locked("OH_AudioStreamBuilder_GenerateRenderer", rc);
    }
    g_renderer = renderer;
    rc = static_cast<int32_t>(OH_AudioRenderer_Start(g_renderer));
    if (rc != 0) {
        OH_AudioRenderer_Release(g_renderer);
        g_renderer = nullptr;
        return fail_locked("OH_AudioRenderer_Start", rc);
    }
    g_state.store(1);
    return 0;
}

int32_t an_ohaudio_set_pcm(const int16_t* data, int32_t samples, int32_t loop_enabled) {
    if (samples < 0 || (data == nullptr && samples > 0)) {
        return static_cast<int32_t>(AUDIOSTREAM_ERROR_INVALID_PARAM);
    }
    std::lock_guard<std::mutex> lk(g_buf_mu);
    if (samples > 0) {
        g_pcm.assign(data, data + samples);
    } else {
        g_pcm.clear();
    }
    g_cursor = 0;
    g_loop = loop_enabled != 0;
    g_frames_played.store(0);
    g_callbacks.store(0);
    g_underflows.store(0);
    g_bytes_written.store(0);
    return 0;
}

int32_t an_ohaudio_pause() {
    std::lock_guard<std::mutex> lk(g_api_mu);
    if (g_renderer == nullptr) {
        return static_cast<int32_t>(AUDIOSTREAM_ERROR_ILLEGAL_STATE);
    }
    if (g_state.load() == 2) {
        return 0;
    }
    int32_t rc = static_cast<int32_t>(OH_AudioRenderer_Pause(g_renderer));
    if (rc != 0) {
        return fail_locked("OH_AudioRenderer_Pause", rc);
    }
    g_state.store(2);
    return 0;
}

int32_t an_ohaudio_resume() {
    std::lock_guard<std::mutex> lk(g_api_mu);
    if (g_renderer == nullptr) {
        return static_cast<int32_t>(AUDIOSTREAM_ERROR_ILLEGAL_STATE);
    }
    if (g_state.load() == 1) {
        return 0;
    }
    int32_t rc = static_cast<int32_t>(OH_AudioRenderer_Start(g_renderer));
    if (rc != 0) {
        return fail_locked("OH_AudioRenderer_Start(resume)", rc);
    }
    g_state.store(1);
    return 0;
}

int32_t an_ohaudio_stop() {
    std::lock_guard<std::mutex> lk(g_api_mu);
    cleanup_locked();
    g_state.store(0);
    g_error.clear();
    {
        std::lock_guard<std::mutex> blk(g_buf_mu);
        g_pcm.clear();
        g_cursor = 0;
    }
    return 0;
}

int32_t an_ohaudio_state_code() {
    return g_state.load();
}

int64_t an_ohaudio_frames_played() {
    return g_frames_played.load();
}

int64_t an_ohaudio_callbacks() {
    return g_callbacks.load();
}

int64_t an_ohaudio_underflows() {
    return g_underflows.load();
}

int64_t an_ohaudio_bytes_written() {
    return g_bytes_written.load();
}

int32_t an_ohaudio_error_copy(char* buf, int32_t cap) {
    if (buf == nullptr || cap <= 0) {
        return 0;
    }
    std::lock_guard<std::mutex> lk(g_api_mu);
    size_t n = std::min(g_error.size(), static_cast<size_t>(cap - 1));
    if (n > 0) {
        std::memcpy(buf, g_error.data(), n);
    }
    buf[n] = '\0';
    return static_cast<int32_t>(n);
}

} // extern "C"
