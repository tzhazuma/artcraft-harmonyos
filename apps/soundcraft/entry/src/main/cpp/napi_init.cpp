#include "napi/native_api.h"
#include <string>

// C ABI exported by the Rust bridge crate soundcraft-ohos-bridge (vendored soundcraft-dsp).
extern "C" {
char *snd_version(void);
char *snd_plugins(void);
char *snd_generate(int waveform, double freq, double level_db, double sample_rate, int frames);
char *snd_analyze(int waveform, double freq, double level_db, double sample_rate, int frames);
char *snd_filter(int waveform, double freq, double level_db, double sample_rate, int frames, int kind, double cutoff,
                 double q, double gain_db);
char *snd_plugin(int waveform, double freq, double level_db, double sample_rate, int frames, const char *plugin_id,
                 const char *params);
char *snd_pitch(int waveform, double freq, double level_db, double sample_rate, int frames, double semitones);
char *snd_normalize(int waveform, double freq, double level_db, double sample_rate, int frames, double target_db);
void snd_free_string(char *s);
}

static std::string ArgString(napi_env env, napi_value v) {
    size_t len = 0;
    if (napi_get_value_string_utf8(env, v, nullptr, 0, &len) != napi_ok) {
        return std::string();
    }
    std::string s(len, '\0');
    size_t copied = 0;
    napi_get_value_string_utf8(env, v, &s[0], len, &copied);
    s.resize(copied);
    return s;
}

static int32_t ArgInt(napi_env env, napi_value v) {
    int32_t i = 0;
    napi_get_value_int32(env, v, &i);
    return i;
}

static double ArgDouble(napi_env env, napi_value v) {
    double d = 0.0;
    napi_get_value_double(env, v, &d);
    return d;
}

static napi_value TakeResult(napi_env env, char *raw) {
    std::string s = raw ? raw : "";
    if (raw) {
        snd_free_string(raw);
    }
    napi_value out = nullptr;
    napi_create_string_utf8(env, s.c_str(), s.size(), &out);
    return out;
}

static napi_value Version(napi_env env, napi_callback_info info) {
    return TakeResult(env, snd_version());
}

static napi_value Plugins(napi_env env, napi_callback_info info) {
    return TakeResult(env, snd_plugins());
}

static napi_value Generate(napi_env env, napi_callback_info info) {
    size_t argc = 5;
    napi_value args[5] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    int32_t wave = argc > 0 ? ArgInt(env, args[0]) : 0;
    double freq = argc > 1 ? ArgDouble(env, args[1]) : 440.0;
    double level = argc > 2 ? ArgDouble(env, args[2]) : -6.0;
    double sr = argc > 3 ? ArgDouble(env, args[3]) : 48000.0;
    int32_t frames = argc > 4 ? ArgInt(env, args[4]) : 48000;
    return TakeResult(env, snd_generate(wave, freq, level, sr, frames));
}

static napi_value Analyze(napi_env env, napi_callback_info info) {
    size_t argc = 5;
    napi_value args[5] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    int32_t wave = argc > 0 ? ArgInt(env, args[0]) : 0;
    double freq = argc > 1 ? ArgDouble(env, args[1]) : 440.0;
    double level = argc > 2 ? ArgDouble(env, args[2]) : -6.0;
    double sr = argc > 3 ? ArgDouble(env, args[3]) : 48000.0;
    int32_t frames = argc > 4 ? ArgInt(env, args[4]) : 48000;
    return TakeResult(env, snd_analyze(wave, freq, level, sr, frames));
}

static napi_value Filter(napi_env env, napi_callback_info info) {
    size_t argc = 9;
    napi_value args[9] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    int32_t wave = argc > 0 ? ArgInt(env, args[0]) : 0;
    double freq = argc > 1 ? ArgDouble(env, args[1]) : 440.0;
    double level = argc > 2 ? ArgDouble(env, args[2]) : -6.0;
    double sr = argc > 3 ? ArgDouble(env, args[3]) : 48000.0;
    int32_t frames = argc > 4 ? ArgInt(env, args[4]) : 48000;
    int32_t kind = argc > 5 ? ArgInt(env, args[5]) : 0;
    double cutoff = argc > 6 ? ArgDouble(env, args[6]) : 1000.0;
    double q = argc > 7 ? ArgDouble(env, args[7]) : 0.707;
    double gain = argc > 8 ? ArgDouble(env, args[8]) : 0.0;
    return TakeResult(env, snd_filter(wave, freq, level, sr, frames, kind, cutoff, q, gain));
}

static napi_value Plugin(napi_env env, napi_callback_info info) {
    size_t argc = 7;
    napi_value args[7] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    int32_t wave = argc > 0 ? ArgInt(env, args[0]) : 0;
    double freq = argc > 1 ? ArgDouble(env, args[1]) : 440.0;
    double level = argc > 2 ? ArgDouble(env, args[2]) : -6.0;
    double sr = argc > 3 ? ArgDouble(env, args[3]) : 48000.0;
    int32_t frames = argc > 4 ? ArgInt(env, args[4]) : 48000;
    std::string id = argc > 5 ? ArgString(env, args[5]) : std::string();
    std::string params = argc > 6 ? ArgString(env, args[6]) : std::string();
    return TakeResult(env, snd_plugin(wave, freq, level, sr, frames, id.c_str(), params.c_str()));
}

static napi_value Pitch(napi_env env, napi_callback_info info) {
    size_t argc = 6;
    napi_value args[6] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    int32_t wave = argc > 0 ? ArgInt(env, args[0]) : 0;
    double freq = argc > 1 ? ArgDouble(env, args[1]) : 440.0;
    double level = argc > 2 ? ArgDouble(env, args[2]) : -6.0;
    double sr = argc > 3 ? ArgDouble(env, args[3]) : 48000.0;
    int32_t frames = argc > 4 ? ArgInt(env, args[4]) : 48000;
    double semitones = argc > 5 ? ArgDouble(env, args[5]) : 12.0;
    return TakeResult(env, snd_pitch(wave, freq, level, sr, frames, semitones));
}

static napi_value Normalize(napi_env env, napi_callback_info info) {
    size_t argc = 6;
    napi_value args[6] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    int32_t wave = argc > 0 ? ArgInt(env, args[0]) : 0;
    double freq = argc > 1 ? ArgDouble(env, args[1]) : 440.0;
    double level = argc > 2 ? ArgDouble(env, args[2]) : -6.0;
    double sr = argc > 3 ? ArgDouble(env, args[3]) : 48000.0;
    int32_t frames = argc > 4 ? ArgInt(env, args[4]) : 48000;
    double target = argc > 5 ? ArgDouble(env, args[5]) : -1.0;
    return TakeResult(env, snd_normalize(wave, freq, level, sr, frames, target));
}

EXTERN_C_START
static napi_value Init(napi_env env, napi_value exports) {
    napi_property_descriptor desc[] = {
        {"version", nullptr, Version, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"plugins", nullptr, Plugins, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"generate", nullptr, Generate, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"analyze", nullptr, Analyze, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"applyFilter", nullptr, Filter, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"runPlugin", nullptr, Plugin, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"pitchShift", nullptr, Pitch, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"normalize", nullptr, Normalize, nullptr, nullptr, nullptr, napi_default, nullptr},
    };
    napi_define_properties(env, exports, sizeof(desc) / sizeof(desc[0]), desc);
    return exports;
}
EXTERN_C_END

static napi_module soundcraftModule = {
    .nm_version = 1,
    .nm_flags = 0,
    .nm_filename = nullptr,
    .nm_register_func = Init,
    .nm_modname = "soundcraft",
    .nm_priv = ((void *)0),
    .reserved = {0},
};

extern "C" __attribute__((constructor)) void RegisterSoundcraftModule(void) {
    napi_module_register(&soundcraftModule);
}
