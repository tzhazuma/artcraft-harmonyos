//! C ABI bridge from the OpenHarmony NAPI module to upstream MaterialCraft crates
//! (storytold/materialcraft v0.5.0, commit c913d46dd0d04061be13b885212dc366e6a89123):
//! `materialcraft-nodes` (the CPU implementations of the node library, invoked through
//! `NodeDefinition::cook` + `CookContext`: Levels, Curve, Blur, Normal, Gradient map, HSL,
//! Emboss, Blend, Sharpen), `materialcraft-core` (Value / Gradient / Curve parameter types,
//! `Gradient::eval`, `Curve::eval`) and `craft-texture` (`Image`, linear float planes).
//!
//! `mc_render` builds a source height field, runs the selected upstream node cooks in series
//! and returns the chosen channel (albedo / normal / height / roughness / metallic / AO) or a
//! lit view shaded by a Cook-Torrance GGX loop written on the Rust side from the upstream
//! normal + albedo maps, as a downsized hex grid for the ArkUI Canvas.
//! All returned strings are heap C strings released with `mc_free_string`.

use std::collections::BTreeMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

use craft_texture::{Image, Kind};
use materialcraft_core::{Curve, CurvePoint, Gradient, GradientKey, OutputFormat, Value};
use materialcraft_nodes::{CookContext, NodeDefinition};
use serde_json::{json, Value as Json};

pub const UPSTREAM_TAG: &str = "v0.5.0";
pub const UPSTREAM_COMMIT: &str = "c913d46dd0d04061be13b885212dc366e6a89123";

const CRATES: &[&str] = &["materialcraft-nodes", "materialcraft-core", "craft-texture"];

const CHAIN: &[&str] = &["levels", "curve", "blur", "normal", "gradient_map", "hsl", "emboss", "blend", "sharpen"];

fn to_c(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(c) => c.into_raw(),
        Err(_) => CString::new("{\"ok\":false,\"error\":\"interior NUL\"}")
            .map(CString::into_raw)
            .unwrap_or(std::ptr::null_mut()),
    }
}

fn cstr_to_string(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

fn arg_f(v: &Json, key: &str, def: f64) -> f64 {
    v.get(key).and_then(|x| x.as_f64()).unwrap_or(def)
}

fn arg_s(v: &Json, key: &str, def: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or(def).to_string()
}

fn clamp01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn hex(c: [f32; 3]) -> String {
    let t = |v: f32| -> u8 { (clamp01(v) * 255.0 + 0.5) as u8 };
    format!("#{:02x}{:02x}{:02x}", t(c[0]), t(c[1]), t(c[2]))
}

fn linear_to_srgb(v: f32) -> f32 {
    let v = clamp01(v);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn pattern_names() -> &'static [&'static str] {
    &["cells", "dots", "waves", "rings", "grid", "gradient"]
}

fn grad_names() -> &'static [&'static str] {
    &["copper", "gold", "basalt", "jade", "concrete"]
}

fn view_names() -> &'static [&'static str] {
    &["lit", "albedo", "normal", "height", "roughness", "metallic", "ao"]
}

/// Linear RGBA gradient stops for a named palette (fed to the upstream Gradient map node).
fn gradient_stops(name: &str) -> Vec<([f32; 4], f32)> {
    match name {
        "gold" => vec![([0.02, 0.012, 0.004, 1.0], 0.0), ([0.32, 0.18, 0.03, 1.0], 0.35), ([0.85, 0.58, 0.12, 1.0], 0.72), ([1.0, 0.93, 0.62, 1.0], 1.0)],
        "basalt" => vec![([0.010, 0.012, 0.016, 1.0], 0.0), ([0.08, 0.09, 0.11, 1.0], 0.4), ([0.28, 0.30, 0.34, 1.0], 0.75), ([0.62, 0.64, 0.68, 1.0], 1.0)],
        "jade" => vec![([0.004, 0.02, 0.014, 1.0], 0.0), ([0.02, 0.16, 0.10, 1.0], 0.4), ([0.16, 0.55, 0.38, 1.0], 0.75), ([0.72, 0.95, 0.82, 1.0], 1.0)],
        "concrete" => vec![([0.05, 0.05, 0.055, 1.0], 0.0), ([0.22, 0.22, 0.23, 1.0], 0.45), ([0.48, 0.48, 0.49, 1.0], 0.8), ([0.82, 0.82, 0.80, 1.0], 1.0)],
        _ => vec![([0.05, 0.015, 0.008, 1.0], 0.0), ([0.35, 0.09, 0.03, 1.0], 0.4), ([0.86, 0.36, 0.12, 1.0], 0.75), ([1.0, 0.78, 0.52, 1.0], 1.0)],
    }
}

fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp01((x - e0) / (e1 - e0));
    t * t * (3.0 - 2.0 * t)
}

/// The source height field the node graph cooks (a procedural height map input).
fn source_height(pattern: &str, freq: f32, warp: f32, seed: u32, w: usize, h: usize) -> Image {
    let f = freq.max(0.5);
    Image::gray(w as u32, h as u32, move |px, py| {
        let u = (px as f32 + 0.5) / w as f32;
        let v = (py as f32 + 0.5) / h as f32;
        let x = u * f;
        let y = v * f;
        let wob = (hash2((x * 0.71) as i32, (y * 0.71) as i32, seed) - 0.5) * warp;
        let val = match pattern {
            "dots" => {
                let (ix, iy) = (x.floor(), y.floor());
                let (fx, fy) = (x - ix, y - iy);
                let mut best = 0.0f32;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let cx = ix as i32 + dx;
                        let cy = iy as i32 + dy;
                        let jx = hash2(cx, cy, seed) * 0.6 + 0.2;
                        let jy = hash2(cx, cy, seed.wrapping_add(977)) * 0.6 + 0.2;
                        let rad = 0.28 + 0.2 * hash2(cx, cy, seed.wrapping_add(31));
                        let d = ((fx + dx as f32 - jx).powi(2) + (fy + dy as f32 - jy).powi(2)).sqrt();
                        best = best.max(1.0 - smoothstep(rad * 0.35, rad, d));
                    }
                }
                best
            }
            "waves" => {
                let a = (x * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                let b = ((y + wob * 0.8) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                clamp01(a * 0.6 + b * 0.4)
            }
            "rings" => {
                let (ix, iy) = (x.floor(), y.floor());
                let (fx, fy) = (x - ix, y - iy);
                let cx = hash2(ix as i32, iy as i32, seed) * 0.5 + 0.25;
                let cy = hash2(ix as i32, iy as i32, seed.wrapping_add(53)) * 0.5 + 0.25;
                let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
                clamp01(0.5 + 0.5 * (d * 28.0 - 4.0 * (1.0 - smoothstep(0.0, 0.75, d))).cos())
            }
            "grid" => {
                let (fx, fy) = (x - x.floor(), y - y.floor());
                let ex = (fx.min(1.0 - fx) * 2.0).min(1.0);
                let ey = (fy.min(1.0 - fy) * 2.0).min(1.0);
                let edge = ex.min(ey * 1.3 + 0.0);
                smoothstep(0.0, 0.22, edge)
            }
            "gradient" => {
                let g = clamp01(u + v * 0.25 - 0.15);
                clamp01(g * 0.7 + 0.3 * (0.5 + 0.5 * ((u * f + warp * 2.0) * std::f32::consts::TAU).sin()))
            }
            _ => {
                // cells: rounded square cells with bevels and per-cell jitter
                let (ix, iy) = (x.floor(), y.floor());
                let (fx, fy) = (x - ix, y - iy);
                let mut best = 0.0f32;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let cx = ix as i32 + dx;
                        let cy = iy as i32 + dy;
                        let jx = hash2(cx, cy, seed) * 0.55 + 0.225;
                        let jy = hash2(cx, cy, seed.wrapping_add(911)) * 0.55 + 0.225;
                        let d = ((fx + dx as f32 - jx).abs().max(0.0) + (fy + dy as f32 - jy).abs().max(0.0)) + (fx + dx as f32 - jx).powi(2) * 0.0;
                        let dd = (((fx + dx as f32 - jx).powi(2) + (fy + dy as f32 - jy).powi(2)) as f32).sqrt();
                        let hgt = 1.0 - smoothstep(0.18, 0.52, dd.min(d * 1.1));
                        let jit = 0.72 + 0.28 * hash2(cx, cy, seed.wrapping_add(7));
                        best = best.max(hgt * jit);
                    }
                }
                best
            }
        };
        clamp01(val)
    })
}

struct Recipe {
    w: usize,
    prev: usize,
    pattern: String,
    frequency: f32,
    warp: f32,
    seed: u32,
    enable: BTreeMap<String, bool>,
    low: f32,
    high: f32,
    mid: f32,
    blur: f32,
    normal_intensity: f32,
    gradient: String,
    hue: f32,
    saturation: f32,
    lightness: f32,
    emboss: f32,
    emboss_angle: f32,
    blend_opacity: f32,
    blend_mode: i32,
    sharpen: f32,
    roughness: f32,
    metallic: f32,
    azimuth: f32,
    elevation: f32,
    sun: f32,
    sky: f32,
    view: String,
}

fn recipe_from_json(req: &Json) -> Recipe {
    let mut enable = BTreeMap::new();
    let nodes = req.get("nodes");
    for id in CHAIN {
        let def = matches!(*id, "levels" | "blur" | "normal" | "gradient_map" | "blend" | "hsl" | "emboss");
        let on = nodes.and_then(|n| n.get(*id)).and_then(|v| v.as_bool()).unwrap_or(def);
        enable.insert(id.to_string(), on);
    }
    let mid = arg_f(req, "mid", 0.5).clamp(0.05, 0.95) as f32;
    let contrast = arg_f(req, "contrast", 0.55).clamp(0.02, 1.0) as f32;
    Recipe {
        w: arg_f(req, "size", 128.0).clamp(48.0, 256.0) as usize,
        prev: arg_f(req, "preview", 48.0).clamp(16.0, 96.0) as usize,
        pattern: arg_s(req, "pattern", "cells"),
        frequency: arg_f(req, "frequency", 4.0).clamp(0.5, 16.0) as f32,
        warp: arg_f(req, "warp", 0.3).clamp(0.0, 1.0) as f32,
        seed: arg_f(req, "seed", 7.0).clamp(0.0, 99999.0) as u32,
        enable,
        low: (mid - contrast * 0.5).clamp(0.0, 0.98),
        high: (mid + contrast * 0.5).clamp(0.02, 1.0),
        mid,
        blur: arg_f(req, "blur", 1.5).clamp(0.0, 32.0) as f32,
        normal_intensity: arg_f(req, "normal_intensity", 2.5).clamp(0.0, 10.0) as f32,
        gradient: arg_s(req, "gradient", "copper"),
        hue: arg_f(req, "hue", 0.5).clamp(0.0, 1.0) as f32,
        saturation: arg_f(req, "saturation", 0.55).clamp(0.0, 1.0) as f32,
        lightness: arg_f(req, "lightness", 0.55).clamp(0.0, 1.0) as f32,
        emboss: arg_f(req, "emboss", 6.0).clamp(0.0, 32.0) as f32,
        emboss_angle: arg_f(req, "emboss_angle", 0.15) as f32,
        blend_opacity: arg_f(req, "blend_opacity", 0.55).clamp(0.0, 1.0) as f32,
        blend_mode: arg_f(req, "blend_mode", 9.0).clamp(0.0, 15.0) as i32,
        sharpen: arg_f(req, "sharpen", 1.0).clamp(0.0, 10.0) as f32,
        roughness: arg_f(req, "roughness", 0.36).clamp(0.03, 1.0) as f32,
        metallic: arg_f(req, "metallic", 0.55).clamp(0.0, 1.0) as f32,
        azimuth: arg_f(req, "azimuth", 35.0) as f32,
        elevation: arg_f(req, "elevation", 50.0).clamp(-90.0, 90.0) as f32,
        sun: arg_f(req, "sun", 1.9).clamp(0.0, 6.0) as f32,
        sky: arg_f(req, "sky", 0.85).clamp(0.0, 3.0) as f32,
        view: arg_s(req, "view", "lit"),
    }
}

struct Cooked {
    height: Image,
    normal: Image,
    albedo: Image,
    trace: Vec<Json>,
    channels: BTreeMap<String, f32>,
}

fn run_node(def: &NodeDefinition, w: u32, h: u32, inputs: &[Option<Image>], params: &BTreeMap<String, Value>, seed: u32, tile: bool) -> Result<Image, String> {
    let formats = vec![OutputFormat::F32; inputs.len()];
    let vars: BTreeMap<String, Value> = BTreeMap::new();
    let res = |_: &str| None;
    let ctx = CookContext {
        w,
        h,
        seed,
        format: OutputFormat::F32,
        input_formats: &formats,
        tile,
        inputs,
        params,
        resource: &res,
        vars: &vars,
    };
    let out = (def.cook)(&ctx).map_err(|e| format!("node {} failed: {}", def.id, e))?;
    out.into_iter().next().ok_or_else(|| format!("node {} produced no image", def.id))
}

fn node<'a>(id: &str) -> Result<&'a NodeDefinition, String> {
    materialcraft_nodes::find(id).ok_or_else(|| format!("upstream node {id} not found"))
}

fn cook_graph(r: &Recipe) -> Result<Cooked, String> {
    let w = r.w as u32;
    let h = r.w as u32;
    let mut trace: Vec<Json> = Vec::new();
    let mut params = BTreeMap::new();

    // source height field (the graph input, like a procedural bitmap)
    let mut height = source_height(&r.pattern, r.frequency, r.warp, r.seed, r.w as usize, r.w as usize);
    trace.push(json!({"id": "source", "label": "Height source", "w": w, "h": h}));

    // Levels node
    if r.enable["levels"] {
        params.clear();
        let lo = r.low;
        let hi = r.high;
        let mid = r.mid;
        params.insert("in_low".into(), Value::Float4([lo; 4]));
        params.insert("in_mid".into(), Value::Float4([mid; 4]));
        params.insert("in_high".into(), Value::Float4([hi; 4]));
        params.insert("out_low".into(), Value::Float4([0.0; 4]));
        params.insert("out_high".into(), Value::Float4([1.0; 4]));
        params.insert("clamp_intermediate".into(), Value::Bool(true));
        let def = node("levels")?;
        height = run_node(def, w, h, &[Some(height)], &params, r.seed & 0xFFFF, true)?;
        trace.push(json!({"id": "levels", "label": def.label, "w": w, "h": h}));
    }

    // Curve node (an S curve through the upstream Curve::eval bezier segments)
    if r.enable["curve"] {
        params.clear();
        let curve = Curve { points: vec![CurvePoint::new(0.0, 0.0), CurvePoint::new(0.3, 0.24), CurvePoint::new(0.7, 0.78), CurvePoint::new(1.0, 1.0)] };
        params.insert("curve".into(), Value::Curve(curve));
        let def = node("curve")?;
        height = run_node(def, w, h, &[Some(height)], &params, r.seed & 0xFFFF, true)?;
        trace.push(json!({"id": "curve", "label": def.label, "w": w, "h": h}));
    }

    // Blur node
    if r.enable["blur"] && r.blur > 0.01 {
        params.clear();
        params.insert("intensity".into(), Value::Float(r.blur));
        let def = node("blur")?;
        height = run_node(def, w, h, &[Some(height)], &params, r.seed & 0xFFFF, true)?;
        trace.push(json!({"id": "blur", "label": def.label, "w": w, "h": h}));
    }

    // Normal node: height -> tangent-space normal map
    let normal_def = node("normal")?;
    params.clear();
    params.insert("intensity".into(), Value::Float(r.normal_intensity));
    params.insert("opengl".into(), Value::Bool(true));
    params.insert("height_alpha".into(), Value::Bool(false));
    let normal = run_node(normal_def, w, h, &[Some(height.clone())], &params, r.seed & 0xFFFF, true)?;
    let normal = if r.enable["normal"] {
        trace.push(json!({"id": "normal", "label": normal_def.label, "w": w, "h": h}));
        normal
    } else {
        Image::filled(w, h, Kind::Color, [0.5, 0.5, 1.0, 1.0])
    };

    // Gradient map node: height -> colour albedo
    let mut albedo = if r.enable["gradient_map"] {
        params.clear();
        let keys: Vec<GradientKey> = gradient_stops(&r.gradient).into_iter().map(|(c, p)| GradientKey { pos: p, color: c, midpoint: 0.5 }).collect();
        params.insert("gradient".into(), Value::Gradient(Gradient { keys }));
        params.insert("interpolation".into(), Value::Int(0));
        params.insert("color_mode".into(), Value::Bool(true));
        let def = node("gradient_map")?;
        let img = run_node(def, w, h, &[Some(height.clone())], &params, r.seed & 0xFFFF, true)?;
        trace.push(json!({"id": "gradient_map", "label": def.label, "w": w, "h": h}));
        img
    } else {
        Image::gray(w, h, |x, y| height.get_gray(i64::from(x), i64::from(y), true)).to_color()
    };

    // HSL node on the albedo
    if r.enable["hsl"] {
        params.clear();
        params.insert("hue".into(), Value::Float(r.hue));
        params.insert("saturation".into(), Value::Float(r.saturation));
        params.insert("lightness".into(), Value::Float(r.lightness));
        let def = node("hsl")?;
        albedo = run_node(def, w, h, &[Some(albedo)], &params, r.seed & 0xFFFF, true)?;
        trace.push(json!({"id": "hsl", "label": def.label, "w": w, "h": h}));
    }

    // Emboss node: lights the albedo with the height relief (input 0 = image, input 1 = height)
    if r.enable["emboss"] && r.emboss > 0.01 {
        params.clear();
        params.insert("intensity".into(), Value::Float(r.emboss));
        params.insert("light_angle".into(), Value::Float(r.emboss_angle));
        params.insert("highlight".into(), Value::Color([1.0, 0.95, 0.86, 1.0]));
        params.insert("shadow".into(), Value::Color([0.12, 0.1, 0.1, 1.0]));
        let def = node("emboss")?;
        albedo = run_node(def, w, h, &[Some(albedo), Some(height.clone())], &params, r.seed & 0xFFFF, true)?;
        trace.push(json!({"id": "emboss", "label": def.label, "w": w, "h": h}));
    }

    // Blend node: the embossed albedo over the plain albedo (background) by opacity + mode
    if r.enable["blend"] {
        params.clear();
        let mode = r.blend_mode;
        params.insert("opacity".into(), Value::Float(r.blend_opacity));
        params.insert("mode".into(), Value::Int(mode));
        params.insert("alpha".into(), Value::Bool(true));
        params.insert("color_blending".into(), Value::Int(0));
        let def = node("blend")?;
        // foreground = embossed image; background = re-run gradient+HSL base for a true two-input blend
        let base = if r.enable["gradient_map"] {
            let mut p2 = BTreeMap::new();
            let keys: Vec<GradientKey> = gradient_stops(&r.gradient).into_iter().map(|(c, p)| GradientKey { pos: p, color: c, midpoint: 0.5 }).collect();
            p2.insert("gradient".into(), Value::Gradient(Gradient { keys }));
            p2.insert("interpolation".into(), Value::Int(0));
            p2.insert("color_mode".into(), Value::Bool(true));
            run_node(node("gradient_map")?, w, h, &[Some(height.clone())], &p2, r.seed & 0xFFFF, true)?
        } else {
            height.clone().to_color()
        };
        let fg = albedo.clone();
        albedo = run_node(def, w, h, &[Some(fg), Some(base)], &params, r.seed & 0xFFFF, true)?;
        trace.push(json!({"id": "blend", "label": def.label, "w": w, "h": h}));
    }

    // Sharpen node
    if r.enable["sharpen"] && r.sharpen > 0.01 {
        params.clear();
        params.insert("intensity".into(), Value::Float(r.sharpen));
        let def = node("sharpen")?;
        albedo = run_node(def, w, h, &[Some(albedo)], &params, r.seed & 0xFFFF, true)?;
        trace.push(json!({"id": "sharpen", "label": def.label, "w": w, "h": h}));
    }

    let mut channels = BTreeMap::new();
    channels.insert("roughness".into(), r.roughness);
    channels.insert("metallic".into(), r.metallic);
    Ok(Cooked { height, normal, albedo, trace, channels })
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Cook-Torrance GGX direct lighting + hemisphere ambient, bridge-side BRDF over the maps
/// cooked by the upstream MaterialCraft nodes.
fn shade_pbr(albedo: [f32; 3], normal_w: [f32; 3], rough: f32, metal: f32, ao: f32, light: [f32; 3], sun: f32, sky: f32) -> [f32; 3] {
    let n = normalize3(normal_w);
    let v = [0.0, 1.0, 0.0];
    let l = normalize3(light);
    let ndl = dot3(n, l).max(0.0);
    let ndv = dot3(n, v).max(1e-4);
    let h = normalize3([v[0] + l[0], v[1] + l[1], v[2] + l[2]]);
    let ndh = dot3(n, h).max(0.0);
    let vdh = dot3(v, h).max(0.0);
    let a = (rough * rough).max(0.002);
    let a2 = a * a;
    let denom = ndh * ndh * (a2 - 1.0) + 1.0;
    let d = a2 / (std::f32::consts::PI * denom * denom + 1e-6);
    let k = ((rough + 1.0) * (rough + 1.0)) / 8.0;
    let g = (ndl / (ndl * (1.0 - k) + k + 1e-6)) * (ndv / (ndv * (1.0 - k) + k + 1e-6));
    let f0 = [
        0.04 + (albedo[0] - 0.04) * metal,
        0.04 + (albedo[1] - 0.04) * metal,
        0.04 + (albedo[2] - 0.04) * metal,
    ];
    let fres = (1.0 - vdh).powi(5);
    let f = [f0[0] + (1.0 - f0[0]) * fres, f0[1] + (1.0 - f0[1]) * fres, f0[2] + (1.0 - f0[2]) * fres];
    let spec = d * g / (4.0 * ndl * ndv + 1e-4);
    let light_col = [1.0, 0.96, 0.88];
    let hemi = 0.45 + 0.55 * (0.5 + 0.5 * n[1]);
    let mut out = [0.0f32; 3];
    for c in 0..3 {
        let kd = (1.0 - f[c]) * (1.0 - metal);
        let diffuse = kd * albedo[c] / std::f32::consts::PI;
        let direct = (diffuse + f[c] * spec) * ndl * sun * light_col[c];
        let env = (1.0 - rough).powi(2) * 0.6 + 0.4;
        let ambient = albedo[c] * (1.0 - metal) * sky * hemi * ao * 0.75 + f0[c] * sky * hemi * ao * env * 0.9;
        let tone = direct + ambient;
        out[c] = linear_to_srgb(tone / (1.0 + tone * 0.12));
    }
    out
}

fn render_impl(req: &Json) -> Json {
    let r = recipe_from_json(req);
    let cooked = match cook_graph(&r) {
        Ok(c) => c,
        Err(e) => return json!({"ok": false, "error": e}),
    };
    let w = r.w;
    let h = r.w;
    let pw = r.prev.min(w).max(1);
    let mut acc = vec![[0.0f32; 3]; pw * pw];
    let mut cnt = vec![0.0f32; pw * pw];

    // 5x5 wrapped mean of height for bridge-side AO and roughness modulation
    let mut mean = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut a = 0.0f32;
            for dy in -2i32..=2 {
                for dx in -2i32..=2 {
                    let xx = (x as i32 + dx).rem_euclid(w as i32) as u32;
                    let yy = (y as i32 + dy).rem_euclid(h as i32) as u32;
                    a += cooked.height.get_gray(i64::from(xx), i64::from(yy), true);
                }
            }
            mean[y * w + x] = a / 25.0;
        }
    }

    let az = r.azimuth.to_radians();
    let el = r.elevation.to_radians();
    let light = [el.cos() * az.sin(), el.sin(), el.cos() * az.cos()];

    let mut trace_vals = Vec::new();
    let mut hmin = f32::MAX;
    let mut hmax = f32::MIN;
    for y in 0..h {
        for x in 0..w {
            let hx = x as i64;
            let hy = y as i64;
            let hv = cooked.height.get_gray(hx, hy, true);
            hmin = hmin.min(hv);
            hmax = hmax.max(hv);
            let rough = clamp01(r.roughness + (0.5 - hv) * 0.22);
            let ao = clamp01(1.0 - 3.0 * (mean[y * w + x] - hv).max(0.0));
            let albedo = cooked.albedo.get(hx, hy, true);
            let nraw = cooked.normal.get(hx, hy, true);
            let nrm = normalize3([nraw[0] * 2.0 - 1.0, nraw[1] * 2.0 - 1.0, nraw[2] * 2.0 - 1.0]);
            // tangent (x right, y down, z out) -> world (x right, y up, z toward viewer)
            let world = [nrm[0], nrm[2], nrm[1]];
            let col: [f32; 3] = match r.view.as_str() {
                "albedo" => [linear_to_srgb(albedo[0]), linear_to_srgb(albedo[1]), linear_to_srgb(albedo[2])],
                "normal" => [nrm[0] * 0.5 + 0.5, nrm[1] * 0.5 + 0.5, nrm[2] * 0.5 + 0.5],
                "height" => [hv, hv, hv],
                "roughness" => [rough, rough, rough],
                "metallic" => [r.metallic, r.metallic, r.metallic],
                "ao" => [ao, ao, ao],
                _ => shade_pbr([albedo[0], albedo[1], albedo[2]], world, rough, r.metallic, ao, light, r.sun, r.sky),
            };
            let k = (y * pw / h) * pw + (x * pw / w);
            acc[k][0] += col[0];
            acc[k][1] += col[1];
            acc[k][2] += col[2];
            cnt[k] += 1.0;
        }
    }
    for c in cnt.iter() {
        trace_vals.push(*c);
    }
    let mut cells = Vec::with_capacity(pw * pw);
    for k in 0..pw * pw {
        let c = if cnt[k] > 0.0 { [acc[k][0] / cnt[k], acc[k][1] / cnt[k], acc[k][2] / cnt[k]] } else { [0.0; 3] };
        cells.push(hex(c));
    }
    json!({
        "ok": true,
        "preview_w": pw,
        "preview_h": pw,
        "cells": cells,
        "trace": cooked.trace,
        "stats": {
            "height_min": ((hmin as f64) * 1000.0).round() / 1000.0,
            "height_max": ((hmax as f64) * 1000.0).round() / 1000.0,
            "roughness": ((r.roughness as f64) * 1000.0).round() / 1000.0,
            "metallic": ((r.metallic as f64) * 1000.0).round() / 1000.0,
            "channels": cooked.channels,
            "size": w,
        },
        "used": {
            "pattern": r.pattern,
            "gradient": r.gradient,
            "view": r.view,
            "nodes": cooked.trace.iter().map(|t| t["id"].clone()).collect::<Vec<_>>(),
        },
        "view": r.view,
    })
}

fn version_json() -> Json {
    json!({
        "ok": true,
        "bridge": "materialcraft-ohos-bridge",
        "version": env!("CARGO_PKG_VERSION"),
        "upstream_tag": UPSTREAM_TAG,
        "upstream_commit": UPSTREAM_COMMIT,
        "crates": CRATES,
        "core": "materialcraft_nodes::{find,catalog}::NodeDefinition::cook via CookContext (levels/curve/blur/normal/gradient_map/hsl/emboss/blend/sharpen) + materialcraft_core::{Gradient,Curve,Value} + craft_texture::Image",
    })
}

fn catalog_json() -> Json {
    let all = materialcraft_nodes::catalog();
    let mut nodes = Vec::new();
    for id in CHAIN {
        if let Some(def) = materialcraft_nodes::find(id) {
            let params: Vec<Json> = def.params.iter().take(12).map(|p| json!({"id": p.id, "label": p.label})).collect();
            nodes.push(json!({
                "id": def.id,
                "label": def.label,
                "description": def.description,
                "category": def.category,
                "inputs": def.inputs.iter().map(|p| json!({"id": p.id, "label": p.label})).collect::<Vec<_>>(),
                "params": params,
            }));
        }
    }
    let blend_modes: Vec<Json> = materialcraft_nodes::ops::BLEND_MODES.iter().enumerate().map(|(i, m)| json!({"index": i, "label": m})).collect();
    json!({
        "ok": true,
        "node_count": all.len(),
        "nodes": nodes,
        "blend_modes": blend_modes,
        "patterns": pattern_names(),
        "gradients": grad_names(),
        "views": view_names(),
        "chain": CHAIN,
    })
}

#[no_mangle]
pub extern "C" fn mc_version() -> *mut c_char {
    to_c(version_json().to_string())
}

#[no_mangle]
pub extern "C" fn mc_catalog() -> *mut c_char {
    to_c(catalog_json().to_string())
}

#[no_mangle]
pub extern "C" fn mc_render(input: *const c_char) -> *mut c_char {
    let s = cstr_to_string(input);
    let out = catch_unwind(AssertUnwindSafe(|| {
        let req: Json = serde_json::from_str(&s).unwrap_or_else(|_| json!({}));
        render_impl(&req).to_string()
    }))
    .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"panic in mc_render\"}".to_string());
    to_c(out)
}

#[no_mangle]
pub extern "C" fn mc_free_string(s: *mut c_char) {
    if !s.is_null() {
        unsafe {
            let _ = CString::from_raw(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique(cells: &[Json]) -> usize {
        let mut s = BTreeMap::new();
        for c in cells {
            *s.entry(c.as_str().unwrap_or("").to_string()).or_insert(0) += 1;
        }
        s.len()
    }

    #[test]
    fn cake_of_nodes_cooks_albedo_normal_height_and_lit_views() {
        let base = json!({"size": 64, "preview": 24, "pattern": "cells"});
        let lit = render_impl(&base);
        assert_eq!(lit["ok"], true, "render failed: {lit}");
        let ids: Vec<&str> = lit["trace"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
        assert!(ids.contains(&"levels") && ids.contains(&"blur") && ids.contains(&"normal") && ids.contains(&"gradient_map") && ids.contains(&"hsl") && ids.contains(&"emboss") && ids.contains(&"blend"));
        assert!(unique(lit["cells"].as_array().unwrap()) > 30, "lit preview must vary");
        for view in ["albedo", "normal", "height", "roughness", "ao"] {
            let mut req = base.clone();
            req["view"] = json!(view);
            let r = render_impl(&req);
            assert_eq!(r["ok"], true, "{view} failed: {r}");
            assert_ne!(r["cells"], lit["cells"], "{view} should differ from lit");
        }
    }

    #[test]
    fn height_map_moves_albedo_and_light_rotates_the_lit_view() {
        let mut a = json!({"size": 64, "preview": 16, "pattern": "cells", "frequency": 4.0});
        a["view"] = json!("albedo");
        let b = render_impl(&json!({"size": 64, "preview": 16, "pattern": "waves", "frequency": 6.0, "view": "albedo"}));
        let a2 = render_impl(&a);
        assert_ne!(a2["cells"], b["cells"], "pattern/frequency must change the gradient-mapped albedo");
        let lit_a = render_impl(&json!({"size": 64, "preview": 16, "azimuth": 35.0}));
        let lit_b = render_impl(&json!({"size": 64, "preview": 16, "azimuth": 200.0}));
        assert_ne!(lit_a["cells"], lit_b["cells"], "rotating the light must change the GGX shaded preview");
        assert_ne!(lit_a["cells"], a2["cells"]);
    }

    #[test]
    fn node_toggles_and_blend_mode_change_the_result() {
        let off = render_impl(&json!({"size": 64, "preview": 16, "nodes": {"hsl": false, "emboss": false, "blend": false, "curve": false}, "view": "albedo"}));
        let on = render_impl(&json!({"size": 64, "preview": 16, "view": "albedo"}));
        assert_eq!(off["ok"], true);
        assert_ne!(off["cells"], on["cells"]);
        let ids: Vec<&str> = off["trace"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
        assert!(!ids.contains(&"hsl") && !ids.contains(&"emboss"));
        let mul = render_impl(&json!({"size": 64, "preview": 16, "blend_mode": 3, "view": "albedo", "blend_opacity": 0.9}));
        let scr = render_impl(&json!({"size": 64, "preview": 16, "blend_mode": 10, "view": "albedo", "blend_opacity": 0.9}));
        assert_ne!(mul["cells"], scr["cells"], "Multiply vs Screen from the Blend node must differ");
    }

    #[test]
    fn catalog_exposes_upstream_node_definitions() {
        let c = catalog_json();
        assert_eq!(c["ok"], true);
        assert!(c["node_count"].as_u64().unwrap() > 20);
        let nodes = c["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), CHAIN.len());
        assert!(nodes.iter().any(|n| n["id"] == "normal" && n["label"] == "Normal"));
        assert!(c["blend_modes"].as_array().unwrap().iter().any(|m| m["label"] == "Overlay"));
    }

    #[test]
    fn c_abi_roundtrip() {
        let p = mc_version();
        let s = cstr_to_string(p);
        assert!(s.contains("v0.5.0"));
        mc_free_string(p);
        let arg = CString::new("{\"size\":48,\"preview\":16,\"nodes\":{\"blur\":false}}").unwrap();
        let q = mc_render(arg.as_ptr());
        let t = cstr_to_string(q);
        assert!(t.contains("\"ok\":true"), "{t}");
        mc_free_string(q);
    }
}
