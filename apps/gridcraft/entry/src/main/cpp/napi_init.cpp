#include "napi/native_api.h"
#include <string>

// C ABI exported by the Rust bridge crate gridcraft-ohos-bridge
// (vendored upstream gridcraft-core / formula / functions / numfmt / model / calc).
extern "C" {
char *gc_version(void);
char *gc_eval(const char *cells, const char *formula);
char *gc_parse(const char *formula);
char *gc_format(const char *code, double value);
char *gc_functions(const char *query);
void gc_free_string(char *s);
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
        gc_free_string(raw);
    }
    napi_value out = nullptr;
    napi_create_string_utf8(env, s.c_str(), s.size(), &out);
    return out;
}

static napi_value Version(napi_env env, napi_callback_info info) {
    return TakeResult(env, gc_version());
}

static napi_value EvalFormula(napi_env env, napi_callback_info info) {
    size_t argc = 2;
    napi_value args[2] = {nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string cells = argc > 0 ? ArgString(env, args[0]) : std::string();
    std::string formula = argc > 1 ? ArgString(env, args[1]) : std::string();
    return TakeResult(env, gc_eval(cells.c_str(), formula.c_str()));
}

static napi_value ParseFormula(napi_env env, napi_callback_info info) {
    size_t argc = 1;
    napi_value args[1] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string formula = argc > 0 ? ArgString(env, args[0]) : std::string();
    return TakeResult(env, gc_parse(formula.c_str()));
}

static napi_value FormatNumber(napi_env env, napi_callback_info info) {
    size_t argc = 2;
    napi_value args[2] = {nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string code = argc > 0 ? ArgString(env, args[0]) : std::string();
    double value = 0.0;
    if (argc > 1) {
        napi_get_value_double(env, args[1], &value);
    }
    return TakeResult(env, gc_format(code.c_str(), value));
}

static napi_value SearchFunctions(napi_env env, napi_callback_info info) {
    size_t argc = 1;
    napi_value args[1] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string query = argc > 0 ? ArgString(env, args[0]) : std::string();
    return TakeResult(env, gc_functions(query.c_str()));
}

EXTERN_C_START
static napi_value Init(napi_env env, napi_value exports) {
    napi_property_descriptor desc[] = {
        {"version", nullptr, Version, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"evalFormula", nullptr, EvalFormula, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"parseFormula", nullptr, ParseFormula, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"formatNumber", nullptr, FormatNumber, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"searchFunctions", nullptr, SearchFunctions, nullptr, nullptr, nullptr, napi_default, nullptr},
    };
    napi_define_properties(env, exports, sizeof(desc) / sizeof(desc[0]), desc);
    return exports;
}
EXTERN_C_END

static napi_module gridcraftModule = {
    .nm_version = 1,
    .nm_flags = 0,
    .nm_filename = nullptr,
    .nm_register_func = Init,
    .nm_modname = "gridcraft",
    .nm_priv = ((void *)0),
    .reserved = {0},
};

extern "C" __attribute__((constructor)) void RegisterGridcraftModule(void) {
    napi_module_register(&gridcraftModule);
}
