//! C ABI bridge from the OpenHarmony NAPI module to upstream SolidCraft crates
//! (tangency-labs/solidcraft v0.71.0): `solidcraft-color` (sRGB transfer, #rrggbb parsing /
//! formatting, surface palette) and `solidcraft-display-units` (length unit scaling and
//! formatting). The workbench projects a parametric solid (box / prism / cylinder) in
//! millimetres and labels every dimension through `display_units::format_length`.
//!
//! All returned strings are heap C strings released with `sc_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

use serde_json::{json, Value as Json};

use solidcraft_color::{hex, srgb};
use solidcraft_display_units::{format_length, length_precision, unit_scale};

pub const UPSTREAM_TAG: &str = "v0.71.0";
pub const UPSTREAM_COMMIT: &str = "solidcraft-v0.71.0";

const CRATES: &[&str] = &["solidcraft-color", "solidcraft-display-units"];
const WORKBENCH_UNITS: &[&str] = &["mm", "cm", "m", "in"];

fn cstr_to_string(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

fn to_c(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(c) => c.into_raw(),
        Err(_) => CString::new("{\"ok\":false,\"error\":\"interior NUL\"}")
            .map(CString::into_raw)
            .unwrap_or(std::ptr::null_mut()),
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn arg_f(v: &Json, key: &str, def: f64) -> f64 {
    v.get(key).and_then(|x| x.as_f64()).unwrap_or(def)
}

fn arg_s(v: &Json, key: &str, def: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or(def).to_string()
}

#[derive(Clone, Copy)]
struct V3 {
    x: f64,
    y: f64,
    z: f64,
}

fn mesh(shape: &str, w: f64, h: f64, d: f64, segments: usize) -> (Vec<V3>, Vec<(usize, usize)>) {
    let hw = w / 2.0;
    let hd = d / 2.0;
    let mut v = Vec::new();
    let mut e = Vec::new();
    match shape {
        "prism" => {
            // triangular prism: extruded triangle along Z
            for k in 0..2 {
                let z = if k == 0 { -hd } else { hd };
                for i in 0..3 {
                    let a = std::f64::consts::TAU * (i as f64) / 3.0 - std::f64::consts::FRAC_PI_2;
                    v.push(V3 { x: hw * a.cos(), y: h + hw * a.sin(), z });
                }
            }
            for i in 0..3 {
                e.push((i, (i + 1) % 3));
                e.push((3 + i, 3 + (i + 1) % 3));
                e.push((i, 3 + i));
            }
        }
        "cylinder" => {
            let n = segments.clamp(6, 64);
            for k in 0..2 {
                let z = if k == 0 { -hd } else { hd };
                for i in 0..n {
                    let a = std::f64::consts::TAU * (i as f64) / (n as f64);
                    v.push(V3 { x: hw * a.cos(), y: hw * a.sin(), z });
                }
            }
            for i in 0..n {
                let j = (i + 1) % n;
                e.push((i, j));
                e.push((n + i, n + j));
                e.push((i, n + i));
            }
        }
        _ => {
            // box
            for &z in &[-hd, hd] {
                for &y in &[-h, h] {
                    for &x in &[-hw, hw] {
                        v.push(V3 { x, y, z });
                    }
                }
            }
            for &i in &[0usize, 1, 2, 3, 4, 5, 6, 7] {
                // neighbours differing by one bit along x (1), y (2), z (4)
                for &bit in &[1usize, 2, 4] {
                    let j = i ^ bit;
                    if i < j {
                        e.push((i, j));
                    }
                }
            }
        }
    }
    (v, e)
}

fn project(p: V3, yaw: f64, pitch: f64) -> [f64; 2] {
    // yaw around Y, pitch around X, orthographic
    let (sy, cy) = yaw.to_radians().sin_cos();
    let (sp, cp) = pitch.to_radians().sin_cos();
    let x1 = p.x * cy + p.z * sy;
    let z1 = -p.x * sy + p.z * cy;
    let y2 = p.y * cp - z1 * sp;
    let _z2 = p.y * sp + z1 * cp;
    [x1, y2]
}

fn solid(args: &Json) -> Json {
    let shape = arg_s(args, "shape", "box");
    let w = arg_f(args, "w", 60.0).clamp(1.0, 4000.0);
    let h = arg_f(args, "h", 40.0).clamp(1.0, 4000.0);
    let d = arg_f(args, "d", 25.0).clamp(1.0, 4000.0);
    let yaw = arg_f(args, "yaw", 35.0);
    let pitch = arg_f(args, "pitch", 25.0);
    let segments = arg_f(args, "segments", 24.0) as usize;
    let units = arg_s(args, "units", "mm");
    let decimals = arg_f(args, "decimals", 2.0).clamp(0.0, 6.0) as u8;
    let color_text = arg_s(args, "color", "#2563eb");

    let (scale, suffix) = unit_scale(&units);
    let (verts, edges) = mesh(&shape, w, h, d, segments);

    // fit the projected mesh into a unit square (aspect preserved)
    let raw: Vec<[f64; 2]> = verts.iter().map(|p| project(*p, yaw, pitch)).collect();
    let (mut minx, mut miny, mut maxx, mut maxy) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in &raw {
        minx = minx.min(p[0]);
        miny = miny.min(p[1]);
        maxx = maxx.max(p[0]);
        maxy = maxy.max(p[1]);
    }
    let span = (maxx - minx).max(maxy - miny).max(1e-9);
    let cx = (minx + maxx) / 2.0;
    let cy = (miny + maxy) / 2.0;
    let screen: Vec<[f64; 2]> = raw
        .iter()
        .map(|p| [round3(0.5 + (p[0] - cx) / span), round3(0.5 - (p[1] - cy) / span)])
        .collect();

    let dims = vec![
        json!({"label": "W", "mm": round3(w), "text": format_length(w, &units, decimals),
               "number": solidcraft_display_units::length_number(w, &units, decimals),
               "precision": length_precision(w, &units, decimals)}),
        json!({"label": "H", "mm": round3(h), "text": format_length(h, &units, decimals)}),
        json!({"label": "D", "mm": round3(d), "text": format_length(d, &units, decimals)}),
    ];

    // colour: parse the hex through solidcraft-color, decode to linear, re-encode back
    let parsed = hex::parse(&color_text);
    let (rgb, alpha) = match parsed {
        Some((rgb, a)) => (rgb, a),
        None => ([37u8, 99, 235], None),
    };
    let linear = [
        srgb::decode8(rgb[0]),
        srgb::decode8(rgb[1]),
        srgb::decode8(rgb[2]),
    ];
    let roundtrip = [srgb::encode8(linear[0]), srgb::encode8(linear[1]), srgb::encode8(linear[2])];
    let color_out = json!({
        "input": color_text,
        "hex": match alpha { Some(a) => hex::format_alpha(rgb, a), None => hex::format(rgb) },
        "rgb": rgb,
        "linear": [round3(linear[0]), round3(linear[1]), round3(linear[2])],
        "roundtrip": roundtrip,
        "alpha": alpha,
        "gamma": round3(srgb::encode(0.5)),
    });

    // physical readout (mm based, then scaled with the display unit factor)
    let (volume_mm3, area_mm2) = match shape.as_str() {
        "cylinder" => {
            let r = w / 2.0;
            (std::f64::consts::PI * r * r * d, 2.0 * std::f64::consts::PI * r * d + 2.0 * std::f64::consts::PI * r * r)
        }
        "prism" => {
            let side = w;
            let tri_area = 3f64.sqrt() / 4.0 * side * side;
            (tri_area * d, 3.0 * side * d + 2.0 * tri_area)
        }
        _ => (w * h * d, 2.0 * (w * h + w * d + h * d)),
    };
    let u = unit_scale(&units);
    let unit_factor = if u.0.abs() < 1e-12 { 1.0 } else { u.0 };
    let _ = scale;

    json!({
        "ok": true,
        "tag": UPSTREAM_TAG,
        "shape": shape,
        "verts": verts.iter().map(|p| json!([round3(p.x), round3(p.y), round3(p.z)])).collect::<Vec<_>>(),
        "edges": edges.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(),
        "screen": screen,
        "dims": dims,
        "color": color_out,
        "units": {"id": units, "suffix": suffix, "scale": unit_factor},
        "info": {
            "volume": round3(volume_mm3 * unit_factor * unit_factor * unit_factor),
            "volume_mm3": round3(volume_mm3),
            "area": round3(area_mm2 * unit_factor * unit_factor),
            "area_mm2": round3(area_mm2),
            "volume_text": format_length(volume_mm3, &units, decimals) + "³",
            "vertices": verts.len(),
            "edges": edges.len(),
            "units_suffix": suffix,
        },
        "via": ["solidcraft_color::hex", "solidcraft_color::srgb", "solidcraft_display_units::format_length"]
    })
}

#[no_mangle]
pub extern "C" fn sc_version() -> *mut c_char {
    to_c(
        json!({
            "ok": true,
            "bridge": "solidcraft-ohos-bridge",
            "version": env!("CARGO_PKG_VERSION"),
            "upstream_tag": UPSTREAM_TAG,
            "upstream_commit": UPSTREAM_COMMIT,
            "crates": CRATES,
            "core": "solidcraft-color + solidcraft-display-units"
        })
        .to_string(),
    )
}

#[no_mangle]
pub extern "C" fn sc_catalog() -> *mut c_char {
    let units: Vec<Json> = WORKBENCH_UNITS
        .iter()
        .map(|u| {
            let (s, suffix) = unit_scale(u);
            json!({"id": u, "suffix": suffix, "scale": s})
        })
        .collect();
    let palette: Vec<Json> = [
        [37u8, 99, 235],
        [220, 38, 38],
        [22, 163, 74],
        [234, 88, 12],
        [147, 51, 234],
        [15, 118, 110],
        [71, 85, 105],
    ]
    .iter()
    .map(|c| json!({"hex": hex::format(*c), "rgb": c}))
    .collect();
    to_c(
        json!({
            "ok": true,
            "shapes": ["box", "prism", "cylinder"],
            "units": units,
            "palette": palette,
            "slider_hints": {
                "w": [10, 200, 1], "h": [10, 200, 1], "d": [10, 200, 1],
                "yaw": [-180, 180, 1], "pitch": [-89, 89, 1], "segments": [6, 48, 1]
            }
        })
        .to_string(),
    )
}

#[no_mangle]
pub extern "C" fn sc_solid(args_json: *const c_char) -> *mut c_char {
    let text = cstr_to_string(args_json);
    let out = catch_unwind(AssertUnwindSafe(|| {
        let v: Json = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
        solid(&v)
    }))
    .unwrap_or_else(|_| json!({"ok": false, "error": "panic in solid bridge"}));
    to_c(out.to_string())
}

#[no_mangle]
pub extern "C" fn sc_free_string(s: *mut c_char) {
    if !s.is_null() {
        unsafe {
            let _ = CString::from_raw(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_has_8_verts_and_12_edges() {
        let r = solid(&json!({"shape": "box", "w": 60, "h": 40, "d": 25}));
        assert_eq!(r["verts"].as_array().unwrap().len(), 8);
        assert_eq!(r["edges"].as_array().unwrap().len(), 12);
        assert!(r["info"]["volume_mm3"].as_f64().unwrap() > 59999.0);
    }

    #[test]
    fn colour_roundtrip_uses_upstream_hex_and_srgb() {
        let r = solid(&json!({"color": "#2563eb"}));
        assert_eq!(r["color"]["hex"].as_str().unwrap(), "#2563eb");
        assert_eq!(r["color"]["roundtrip"][0].as_u64().unwrap(), 37);
    }

    #[test]
    fn unit_labels_scale() {
        let mm = solid(&json!({"units": "mm", "w": 25.4, "h": 10, "d": 10}));
        let inch = solid(&json!({"units": "in", "w": 25.4, "h": 10, "d": 10}));
        assert!(mm["dims"][0]["text"].as_str().unwrap().contains("mm"));
        assert!(inch["dims"][0]["text"].as_str().unwrap().contains("in"));
        assert_ne!(mm["dims"][0]["text"], inch["dims"][0]["text"]);
    }

    #[test]
    fn screen_coords_fit_unit_square() {
        let r = solid(&json!({"shape": "cylinder", "yaw": 40, "pitch": 30}));
        for p in r["screen"].as_array().unwrap() {
            let x = p[0].as_f64().unwrap();
            let y = p[1].as_f64().unwrap();
            assert!(x >= -0.01 && x <= 1.01 && y >= -0.01 && y <= 1.01);
        }
    }
}
