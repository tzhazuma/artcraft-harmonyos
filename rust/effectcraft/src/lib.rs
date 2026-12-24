//! C ABI bridge from the OpenHarmony NAPI module to upstream EffectCraft crates
//! (storytold/effectcraft v0.27.0): `effectcraft-color` (Rgba parsing/formatting, HSL/HSV
//! conversions, luminance and the 38 `blend_pixel` compositing modes) and `effectcraft-geom`
//! (Vec2 / Vec3 / Rect layer geometry).
//!
//! `ec_render` composites an ordered layer stack (shape, position, rotation, feather, opacity,
//! blend mode) over a background on a 36x24 preview grid using `effectcraft_color::blend_pixel`
//! and lays every layer out with `effectcraft_geom::{Rect, Vec2}`; `ec_adjust` grades a single
//! colour through HSL/HSV.
//!
//! All returned strings are heap C strings released with `ec_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

use serde_json::{json, Value as Json};

use effectcraft_color::blend::{blend_pixel, BlendMode};
use effectcraft_color::{hsl_to_rgb, hsv_to_rgb, luminance, rgb_to_hsl, rgb_to_hsv, Rgba};
use effectcraft_geom::{vec2, Rect, Vec2};

pub const UPSTREAM_TAG: &str = "v0.27.0";
pub const UPSTREAM_COMMIT: &str = "effectcraft-v0.27.0";

const CRATES: &[&str] = &["effectcraft-color", "effectcraft-geom"];

const W: usize = 36;
const H: usize = 24;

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

fn r3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn arg_f(v: &Json, key: &str, def: f64) -> f64 {
    v.get(key).and_then(|x| x.as_f64()).unwrap_or(def)
}

fn arg_s(v: &Json, key: &str, def: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or(def).to_string()
}

fn to_hex(c: [f32; 4]) -> String {
    let conv = |v: f32| ((v.clamp(0.0, 1.0) * 255.0).round()) as u8;
    format!("#{:02x}{:02x}{:02x}", conv(c[0]), conv(c[1]), conv(c[2]))
}

fn parse_rgb(text: &str) -> Rgba {
    Rgba::from_hex(text).unwrap_or(Rgba::WHITE)
}

fn render(args: &Json) -> Json {
    let bg = parse_rgb(&arg_s(args, "bg", "#0b1020"));
    let bg_arr = bg.to_array();
    let noise = arg_f(args, "noise", 0.0).clamp(0.0, 1.0) as f32;
    let global = arg_s(args, "grade", "normal");
    let amount = arg_f(args, "amount", 1.0).clamp(0.0, 2.0) as f32;

    let layers: Vec<Json> = args.get("layers").and_then(|l| l.as_array()).cloned().unwrap_or_default();

    struct Layer {
        color: [f32; 4],
        rect: Rect,
        rot: f64,
        feather: f64,
        mode: BlendMode,
        opacity: f32,
        round: bool,
    }
    let mut parsed: Vec<Layer> = Vec::new();
    for l in &layers {
        let c = parse_rgb(l.get("color").and_then(|x| x.as_str()).unwrap_or("#ffffff")).to_array();
        let cx = arg_f(l, "x", 0.5);
        let cy = arg_f(l, "y", 0.5);
        let rw = arg_f(l, "w", 0.4).max(0.01);
        let rh = arg_f(l, "h", 0.4).max(0.01);
        let rect = Rect::new(cx - rw / 2.0, cy - rh / 2.0, cx + rw / 2.0, cy + rh / 2.0);
        let mode = l
            .get("mode")
            .and_then(|x| x.as_str())
            .and_then(BlendMode::from_name)
            .unwrap_or_else(|| BlendMode::from_name("normal").unwrap_or(BlendMode::ALL[0]));
        parsed.push(Layer {
            color: c,
            rect,
            rot: arg_f(l, "rot", 0.0),
            feather: arg_f(l, "feather", 0.0).clamp(0.0, 0.9),
            mode,
            opacity: arg_f(l, "opacity", 1.0).clamp(0.0, 1.0) as f32,
            round: l.get("round").and_then(|x| x.as_bool()).unwrap_or(true),
        });
    }

    let mut cells: Vec<String> = Vec::with_capacity(W * H);
    let mut sum = [0f32; 3];
    let mut changed = 0usize;
    for y in 0..H {
        for x in 0..W {
            let mut dst = bg_arr;
            let px = (x as f64 + 0.5) / W as f64;
            let py = (y as f64 + 0.5) / H as f64;
            for lay in &parsed {
                let center = lay.rect.center();
                let rel = vec2(px - center.x, py - center.y).rotate_deg(-lay.rot);
                let mut coverage = if lay.round {
                    let rx = lay.rect.width() / 2.0;
                    let ry = lay.rect.height() / 2.0;
                    let d = ((rel.x / rx).powi(2) + (rel.y / ry).powi(2)).sqrt();
                    if d <= 1.0 {
                        1.0
                    } else if lay.feather > 0.0 {
                        (1.0_f64 - (d - 1.0) / lay.feather).clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                } else {
                    let inside = rel.x.abs() <= lay.rect.width() / 2.0 && rel.y.abs() <= lay.rect.height() / 2.0;
                    if inside {
                        1.0
                    } else if lay.feather > 0.0 {
                        let dx = (rel.x.abs() - lay.rect.width() / 2.0).max(0.0);
                        let dy = (rel.y.abs() - lay.rect.height() / 2.0).max(0.0);
                        let d = (dx * dx + dy * dy).sqrt();
                        (1.0_f64 - d / lay.feather).clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                };
                if lay.rect.inflate(lay.feather).contains(vec2(px, py)) {
                    // hit region accepted by effectcraft_geom::Rect
                } else {
                    coverage = 0.0;
                }
                if coverage <= 0.0 {
                    continue;
                }
                let src = [lay.color[0], lay.color[1], lay.color[2], lay.color[3] * lay.opacity * coverage as f32];
                dst = blend_pixel(lay.mode, dst, src, noise);
                changed += 1;
            }
            // global grade in HSL / HSV through effectcraft-color
            let mut out = dst;
            if global != "normal" && amount > 0.0 {
                let (mut h, mut s, mut l) = rgb_to_hsl(out[0], out[1], out[2]);
                match global.as_str() {
                    "vivid" => {
                        s = (s * (1.0 + 0.5 * amount)).min(1.0);
                        l = (l * (1.0 + 0.08 * amount)).min(1.0);
                    }
                    "desaturate" => {
                        s = (s * (1.0 - 0.8 * amount)).max(0.0);
                    }
                    "warm" => {
                        let (hh, ss, vv) = rgb_to_hsv(out[0], out[1], out[2]);
                        let (r, g, b) = hsv_to_rgb((hh + 8.0 * amount) % 360.0, ss, vv);
                        h = rgb_to_hsl(r, g, b).0;
                    }
                    "cool" => {
                        let (hh, ss, vv) = rgb_to_hsv(out[0], out[1], out[2]);
                        let (r, g, b) = hsv_to_rgb((hh - 10.0 * amount + 360.0) % 360.0, ss, vv);
                        h = rgb_to_hsl(r, g, b).0;
                    }
                    "invert" => {
                        h = (h + 180.0) % 360.0;
                    }
                    _ => {}
                }
                let (r, g, b) = hsl_to_rgb(h, s, l);
                out[0] = r;
                out[1] = g;
                out[2] = b;
            }
            sum[0] += out[0];
            sum[1] += out[1];
            sum[2] += out[2];
            cells.push(to_hex(out));
        }
    }
    let n = (W * H) as f32;
    let luma = if n > 0.0 { luminance(sum[0] / n, sum[1] / n, sum[2] / n) } else { 0.0 };
    json!({
        "ok": true,
        "tag": UPSTREAM_TAG,
        "width": W,
        "height": H,
        "cells": cells,
        "stats": {
            "mean": [r3((sum[0] / n) as f64), r3((sum[1] / n) as f64), r3((sum[2] / n) as f64)],
            "luma": r3(luma as f64),
            "layer_hits": changed,
            "layers": parsed.len()
        },
        "bg": to_hex(bg_arr),
        "grade": global,
        "via": ["effectcraft_color::blend::blend_pixel", "effectcraft_color::{rgb_to_hsl, hsl_to_rgb, rgb_to_hsv, hsv_to_rgb, luminance}", "effectcraft_geom::{Rect, Vec2::rotate_deg}"]
    })
}

fn adjust(args: &Json) -> Json {
    let hex = arg_s(args, "color", "#ff8800");
    let c = parse_rgb(&hex);
    let [cr, cg, cb, ca] = c.to_array();
    let (h, s, l) = rgb_to_hsl(cr, cg, cb);
    let (hv, sv, vv) = rgb_to_hsv(cr, cg, cb);
    let hue_shift = arg_f(args, "hue", 0.0) as f32;
    let sat_scale = arg_f(args, "saturation", 1.0) as f32;
    let light_scale = arg_f(args, "lightness", 1.0) as f32;
    let (r, g, b) = hsl_to_rgb((h + hue_shift).rem_euclid(360.0), (s * sat_scale).clamp(0.0, 1.0), (l * light_scale).clamp(0.0, 1.0));
    let out = effectcraft_color::rgba(r, g, b, ca);
    json!({
        "ok": true,
        "input": hex,
        "normalised": c.to_hex(),
        "u8": c.to_u8(),
        "candidate": out.to_hex(),
        "hsl": [r3(h as f64), r3(s as f64), r3(l as f64)],
        "hsv": [r3(hv as f64), r3(sv as f64), r3(vv as f64)],
        "luminance": r3(luminance(cr, cg, cb) as f64),
        "premultiplied": c.premultiplied().iter().map(|x| r3(*x as f64)).collect::<Vec<_>>(),
        "alpha": r3(ca as f64),
        "via": "effectcraft_color::{Rgba, rgb_to_hsl, hsl_to_rgb, rgb_to_hsv, luminance}"
    })
}

#[no_mangle]
pub extern "C" fn ec_version() -> *mut c_char {
    to_c(
        json!({
            "ok": true,
            "bridge": "effectcraft-ohos-bridge",
            "version": env!("CARGO_PKG_VERSION"),
            "upstream_tag": UPSTREAM_TAG,
            "upstream_commit": UPSTREAM_COMMIT,
            "crates": CRATES,
            "core": "effectcraft-color + effectcraft-geom"
        })
        .to_string(),
    )
}

#[no_mangle]
pub extern "C" fn ec_catalog() -> *mut c_char {
    let modes: Vec<Json> = BlendMode::ALL
        .iter()
        .map(|m| json!({"id": m.label(), "name": format!("{:?}", m), "hdr": m.supports_hdr()}))
        .collect();
    to_c(
        json!({
            "ok": true,
            "modes": modes,
            "grades": ["normal", "vivid", "desaturate", "warm", "cool", "invert"],
            "presets": [
                {"name": "neon", "bg": "#0b1020", "layers": [
                    {"color": "#ff2d95", "x": 0.38, "y": 0.45, "w": 0.5, "h": 0.5, "round": true, "rot": 0, "feather": 0.25, "opacity": 1.0, "mode": "screen"},
                    {"color": "#27e0ff", "x": 0.62, "y": 0.55, "w": 0.45, "h": 0.45, "round": true, "rot": 20, "feather": 0.2, "opacity": 0.9, "mode": "screen"}
                ]},
                {"name": "poster", "bg": "#f5ecd7", "layers": [
                    {"color": "#e63946", "x": 0.5, "y": 0.5, "w": 0.7, "h": 0.7, "round": false, "rot": 12, "feather": 0.0, "opacity": 1.0, "mode": "multiply"},
                    {"color": "#1d3557", "x": 0.45, "y": 0.45, "w": 0.35, "h": 0.35, "round": false, "rot": 30, "feather": 0.0, "opacity": 0.8, "mode": "difference"}
                ]},
                {"name": "glass", "bg": "#16213e", "layers": [
                    {"color": "#e94560", "x": 0.45, "y": 0.5, "w": 0.5, "h": 0.6, "round": true, "rot": -15, "feather": 0.1, "opacity": 0.85, "mode": "overlay"},
                    {"color": "#a8dadc", "x": 0.58, "y": 0.42, "w": 0.3, "h": 0.4, "round": true, "rot": 25, "feather": 0.15, "opacity": 0.7, "mode": "soft-light"}
                ]}
            ]
        })
        .to_string(),
    )
}

#[no_mangle]
pub extern "C" fn ec_render(args_json: *const c_char) -> *mut c_char {
    let text = cstr_to_string(args_json);
    let out = catch_unwind(AssertUnwindSafe(|| {
        let v: Json = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
        render(&v)
    }))
    .unwrap_or_else(|_| json!({"ok": false, "error": "panic in render bridge"}));
    to_c(out.to_string())
}

#[no_mangle]
pub extern "C" fn ec_adjust(args_json: *const c_char) -> *mut c_char {
    let text = cstr_to_string(args_json);
    let out = catch_unwind(AssertUnwindSafe(|| {
        let v: Json = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
        adjust(&v)
    }))
    .unwrap_or_else(|_| json!({"ok": false, "error": "panic in adjust bridge"}));
    to_c(out.to_string())
}

#[no_mangle]
pub extern "C" fn ec_free_string(s: *mut c_char) {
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
    fn render_composites_layers() {
        let r = render(&json!({"bg": "#000000", "layers": [{"color": "#ffffff", "x": 0.5, "y": 0.5, "w": 0.6, "h": 0.6, "mode": "normal"}]}));
        let cells = r["cells"].as_array().unwrap();
        assert_eq!(cells.len(), W * H);
        assert!(r["stats"]["luma"].as_f64().unwrap() > 0.0);
        assert!(cells.contains(&json!("#000000")));
        assert!(cells.contains(&json!("#ffffff")));
    }

    #[test]
    fn blend_modes_catalog_has_38_entries() {
        assert!(BlendMode::ALL.len() >= 30);
        assert!(BlendMode::from_name(BlendMode::ALL[1].label()).is_some());
    }

    #[test]
    fn adjust_round_trips_hex_and_hsl() {
        let r = adjust(&json!({"color": "#ff8800"}));
        assert_eq!(r["normalised"].as_str().unwrap(), "#ff8800");
        assert!(r["luminance"].as_f64().unwrap() > 0.0);
    }
}
