#include "napi/native_api.h"
#include <string>

// C ABI exported by the Rust bridge crate cadcraft-ohos-bridge (vendored cadcraft-geom).
extern "C" {
char *cad_version(void);
char *cad_line_line(const char *l1, const char *l2);
char *cad_line_circle(const char *line, const char *circle);
char *cad_circle_circle(const char *c1, const char *c2);
char *cad_circle_3pt(const char *points);
char *cad_arc_3pt(const char *points);
char *cad_offset_line(const char *line, double dist);
char *cad_polyline(const char *points, int closed);
char *cad_spline(const char *points, double t);
char *cad_tangent_points(const char *circle, const char *point);
void cad_free_string(char *s);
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

static double ArgDouble(napi_env env, napi_value v) {
    double d = 0.0;
    napi_get_value_double(env, v, &d);
    return d;
}

static napi_value TakeResult(napi_env env, char *raw) {
    std::string s = raw ? raw : "";
    if (raw) {
        cad_free_string(raw);
    }
    napi_value out = nullptr;
    napi_create_string_utf8(env, s.c_str(), s.size(), &out);
    return out;
}

static napi_value Version(napi_env env, napi_callback_info info) {
    return TakeResult(env, cad_version());
}

static napi_value LineLine(napi_env env, napi_callback_info info) {
    size_t argc = 2;
    napi_value args[2] = {nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string a = argc > 0 ? ArgString(env, args[0]) : std::string();
    std::string b = argc > 1 ? ArgString(env, args[1]) : std::string();
    return TakeResult(env, cad_line_line(a.c_str(), b.c_str()));
}

static napi_value LineCircle(napi_env env, napi_callback_info info) {
    size_t argc = 2;
    napi_value args[2] = {nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string line = argc > 0 ? ArgString(env, args[0]) : std::string();
    std::string circle = argc > 1 ? ArgString(env, args[1]) : std::string();
    return TakeResult(env, cad_line_circle(line.c_str(), circle.c_str()));
}

static napi_value CircleCircle(napi_env env, napi_callback_info info) {
    size_t argc = 2;
    napi_value args[2] = {nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string a = argc > 0 ? ArgString(env, args[0]) : std::string();
    std::string b = argc > 1 ? ArgString(env, args[1]) : std::string();
    return TakeResult(env, cad_circle_circle(a.c_str(), b.c_str()));
}

static napi_value Circle3pt(napi_env env, napi_callback_info info) {
    size_t argc = 1;
    napi_value args[1] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string pts = argc > 0 ? ArgString(env, args[0]) : std::string();
    return TakeResult(env, cad_circle_3pt(pts.c_str()));
}

static napi_value Arc3pt(napi_env env, napi_callback_info info) {
    size_t argc = 1;
    napi_value args[1] = {nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string pts = argc > 0 ? ArgString(env, args[0]) : std::string();
    return TakeResult(env, cad_arc_3pt(pts.c_str()));
}

static napi_value OffsetLine(napi_env env, napi_callback_info info) {
    size_t argc = 2;
    napi_value args[2] = {nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string line = argc > 0 ? ArgString(env, args[0]) : std::string();
    double dist = argc > 1 ? ArgDouble(env, args[1]) : 0.0;
    return TakeResult(env, cad_offset_line(line.c_str(), dist));
}

static napi_value Polyline(napi_env env, napi_callback_info info) {
    size_t argc = 2;
    napi_value args[2] = {nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string pts = argc > 0 ? ArgString(env, args[0]) : std::string();
    int32_t closed = 0;
    if (argc > 1) {
        napi_get_value_int32(env, args[1], &closed);
    }
    return TakeResult(env, cad_polyline(pts.c_str(), closed));
}

static napi_value Spline(napi_env env, napi_callback_info info) {
    size_t argc = 2;
    napi_value args[2] = {nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string pts = argc > 0 ? ArgString(env, args[0]) : std::string();
    double t = argc > 1 ? ArgDouble(env, args[1]) : 0.5;
    return TakeResult(env, cad_spline(pts.c_str(), t));
}

static napi_value TangentPoints(napi_env env, napi_callback_info info) {
    size_t argc = 2;
    napi_value args[2] = {nullptr, nullptr};
    napi_get_cb_info(env, info, &argc, args, nullptr, nullptr);
    std::string circle = argc > 0 ? ArgString(env, args[0]) : std::string();
    std::string point = argc > 1 ? ArgString(env, args[1]) : std::string();
    return TakeResult(env, cad_tangent_points(circle.c_str(), point.c_str()));
}

EXTERN_C_START
static napi_value Init(napi_env env, napi_value exports) {
    napi_property_descriptor desc[] = {
        {"version", nullptr, Version, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"lineLine", nullptr, LineLine, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"lineCircle", nullptr, LineCircle, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"circleCircle", nullptr, CircleCircle, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"circle3pt", nullptr, Circle3pt, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"arc3pt", nullptr, Arc3pt, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"offsetLine", nullptr, OffsetLine, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"polyline", nullptr, Polyline, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"spline", nullptr, Spline, nullptr, nullptr, nullptr, napi_default, nullptr},
        {"tangentPoints", nullptr, TangentPoints, nullptr, nullptr, nullptr, napi_default, nullptr},
    };
    napi_define_properties(env, exports, sizeof(desc) / sizeof(desc[0]), desc);
    return exports;
}
EXTERN_C_END

static napi_module cadcraftModule = {
    .nm_version = 1,
    .nm_flags = 0,
    .nm_filename = nullptr,
    .nm_register_func = Init,
    .nm_modname = "cadcraft",
    .nm_priv = ((void *)0),
    .reserved = {0},
};

extern "C" __attribute__((constructor)) void RegisterCadcraftModule(void) {
    napi_module_register(&cadcraftModule);
}
