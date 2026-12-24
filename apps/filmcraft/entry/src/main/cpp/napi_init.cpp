#include "napi/native_api.h"
#include <string>

// C ABI exported by the Rust bridge crate filmcraft-ohos-bridge (vendored upstream core).
extern "C" {
char *fc_version(void);
char *fc_catalog(void);
char *fc_timeline(const char *);
char *fc_grade(const char *);
void fc_free_string(char *s);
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

static napi_value TakeResult(napi_env env, char *raw) {
    std::string s = raw ? raw : "";
    if (raw) {
        fc_free_string(raw);
    }
    napi_value out = nullptr;
    napi_create_string_utf8(env, s.c_str(), s.size(), &out);
    return out;
}

static napi_value Version(napi_env env, napi_callback_info info) {
    (void)info;
    return TakeResult(env, fc_version());
}

static napi_value Catalog(napi_env env, napi_callback_info info) {
    (void)info;
    return TakeResult(env, fc_catalog());
}

static napi_value Timeline(napi_env env, napi_callback_info info) {
    size_t argc = 1;
    napi_value args[1] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string a0 = argc > 0 ? ArgString(env, args[0]) : std::string();
    return TakeResult(env, fc_timeline(a0.c_str()));
}

static napi_value Grade(napi_env env, napi_callback_info info) {
    size_t argc = 1;
    napi_value args[1] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string a0 = argc > 0 ? ArgString(env, args[0]) : std::string();
    return TakeResult(env, fc_grade(a0.c_str()));
}

EXTERN_C_START
static napi_value Init(napi_env env, napi_value exports) {
    napi_property_descriptor desc[] = {
        {"version", nullptr, Version, nullptr, nullptr, nullptr, napi_default, nullptr},,
        {"catalog", nullptr, Catalog, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"timeline", nullptr, Timeline, nullptr, nullptr, nullptr, napi_default, nullptr},,
        {"grade", nullptr, Grade, nullptr, nullptr, nullptr, napi_default, nullptr},
    };
    napi_define_properties(env, exports, sizeof(desc) / sizeof(desc[0]), desc);
    return exports;
}
EXTERN_C_END

static napi_module filmcraftModule = {
    .nm_version = 1,
    .nm_flags = 0,
    .nm_filename = nullptr,
    .nm_register_func = Init,
    .nm_modname = "filmcraft",
    .nm_priv = ((void *)0),
    .reserved = {0},
};

extern "C" __attribute__((constructor)) void RegisterFilmcraftModule(void) {
    napi_module_register(&filmcraftModule);
}
