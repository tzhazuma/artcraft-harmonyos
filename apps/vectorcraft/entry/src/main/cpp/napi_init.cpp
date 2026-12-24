#include "napi/native_api.h"
#include <string>

// C ABI exported by the Rust bridge crate vectorcraft-ohos-bridge (vendored upstream core).
extern "C" {
char *vc_version(void);
char *vc_catalog(void);
char *vc_build(const char *);
char *vc_boolean(const char *, const char *, const char *);
char *vc_offset(const char *, double, const char *);
char *vc_outline(const char *, double, const char *, const char *);
char *vc_simplify(const char *, double);
char *vc_hit(const char *, double, double);
void vc_free_string(char *s);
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
        vc_free_string(raw);
    }
    napi_value out = nullptr;
    napi_create_string_utf8(env, s.c_str(), s.size(), &out);
    return out;
}

static napi_value Version(napi_env env, napi_callback_info info) {
    (void)info;
    return TakeResult(env, vc_version());
}

static napi_value Catalog(napi_env env, napi_callback_info info) {
    (void)info;
    return TakeResult(env, vc_catalog());
}

static napi_value Build(napi_env env, napi_callback_info info) {
    size_t argc = 1;
    napi_value args[1] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string a0 = argc > 0 ? ArgString(env, args[0]) : std::string();
    return TakeResult(env, vc_build(a0.c_str()));
}

static napi_value Boolean(napi_env env, napi_callback_info info) {
    size_t argc = 3;
    napi_value args[3] = {nullptr, nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string a0 = argc > 0 ? ArgString(env, args[0]) : std::string();
    std::string a1 = argc > 1 ? ArgString(env, args[1]) : std::string();
    std::string a2 = argc > 2 ? ArgString(env, args[2]) : std::string();
    return TakeResult(env, vc_boolean(a0.c_str(), a1.c_str(), a2.c_str()));
}

static napi_value Offset(napi_env env, napi_callback_info info) {
    size_t argc = 3;
    napi_value args[3] = {nullptr, nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string a0 = argc > 0 ? ArgString(env, args[0]) : std::string();
    double a1 = 0.0;
    if (argc > 1) { napi_get_value_double(env, args[1], &a1); }
    std::string a2 = argc > 2 ? ArgString(env, args[2]) : std::string();
    return TakeResult(env, vc_offset(a0.c_str(), a1, a2.c_str()));
}

static napi_value Outline(napi_env env, napi_callback_info info) {
    size_t argc = 4;
    napi_value args[4] = {nullptr, nullptr, nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string a0 = argc > 0 ? ArgString(env, args[0]) : std::string();
    double a1 = 0.0;
    if (argc > 1) { napi_get_value_double(env, args[1], &a1); }
    std::string a2 = argc > 2 ? ArgString(env, args[2]) : std::string();
    std::string a3 = argc > 3 ? ArgString(env, args[3]) : std::string();
    return TakeResult(env, vc_outline(a0.c_str(), a1, a2.c_str(), a3.c_str()));
}

static napi_value Simplify(napi_env env, napi_callback_info info) {
    size_t argc = 2;
    napi_value args[2] = {nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string a0 = argc > 0 ? ArgString(env, args[0]) : std::string();
    double a1 = 0.0;
    if (argc > 1) { napi_get_value_double(env, args[1], &a1); }
    return TakeResult(env, vc_simplify(a0.c_str(), a1));
}

static napi_value Hit(napi_env env, napi_callback_info info) {
    size_t argc = 3;
    napi_value args[3] = {nullptr, nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string a0 = argc > 0 ? ArgString(env, args[0]) : std::string();
    double a1 = 0.0;
    if (argc > 1) { napi_get_value_double(env, args[1], &a1); }
    double a2 = 0.0;
    if (argc > 2) { napi_get_value_double(env, args[2], &a2); }
    return TakeResult(env, vc_hit(a0.c_str(), a1, a2));
}

EXTERN_C_START
static napi_value Init(napi_env env, napi_value exports) {
    napi_property_descriptor desc[] = {
        {"version", nullptr, Version, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"catalog", nullptr, Catalog, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"build", nullptr, Build, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"boolean", nullptr, Boolean, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"offset", nullptr, Offset, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"outline", nullptr, Outline, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"simplify", nullptr, Simplify, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"hit", nullptr, Hit, nullptr, nullptr, nullptr, napi_default, nullptr},
    };
    napi_define_properties(env, exports, sizeof(desc) / sizeof(desc[0]), desc);
    return exports;
}
EXTERN_C_END

static napi_module vectorcraftModule = {
    .nm_version = 1,
    .nm_flags = 0,
    .nm_filename = nullptr,
    .nm_register_func = Init,
    .nm_modname = "vectorcraft",
    .nm_priv = ((void *)0),
    .reserved = {0},
};

extern "C" __attribute__((constructor)) void RegisterVectorcraftModule(void) {
    napi_module_register(&vectorcraftModule);
}
