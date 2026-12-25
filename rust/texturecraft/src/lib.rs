//! C ABI bridge from the OpenHarmony NAPI module to upstream TextureCraft crates
//! (storytold/texturecraft v0.7.4, commit a9bcffc905db6ae3d9c421474ac21b5c3d692227):
//! `texturecraft-texel` (deterministic noise: pcg3d / value / perlin / worley / cellular /
//! fbm, sRGB transfer) and `texturecraft-core` (Per-channel blend math `blend3`/`mix3`, curve
//! presets, `HeightToNormal::normal`, and Cook-Torrance `StylizedShading::shade` with the
//! Channel set / `StylizedLighting` / `SunAndSky`).
//!
//! `tc_render` synthesises a procedural material on the Rust side: two noise layers are
//! blended through `texturecraft_core::blend::blend3`, shaped by `shape_gray` and a
//! `CurvePreset`, turned into a tangent-space normal map with `HeightToNormal`, shaded per
//! texel by `StylizedShading::shade`, and returned as a downsized hex colour grid for the
//! ArkUI Canvas. All returned strings are heap C strings released with `tc_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

use serde_json::{json, Value as Json};
use texturecraft_core::blend::{blend3, mix3, BlendMode};
use texturecraft_core::channel::Channel;
use texturecraft_core::curve_preset::CurvePreset;
use texturecraft_core::directional_light::DirectionalLight;
use texturecraft_core::gradient_input::{ramp, shape_gray};
use texturecraft_core::height_to_normal::HeightToNormal;
use texturecraft_core::stylized_lighting::StylizedLighting;
use texturecraft_core::sun_and_sky::SunAndSky;
use texturecraft_texel::linear_to_srgb;
use texturecraft_texel::noise;

pub const UPSTREAM_TAG: &str = "v0.7.4";
pub const UPSTREAM_COMMIT: &str = "a9bcffc905db6ae3d9c421474ac21b5c3d692227";

const CRATES: &[&str] = &["texturecraft-texel", "texturecraft-core"];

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

fn arg_b(v: &Json, key: &str, def: bool) -> bool {
    v.get(key).and_then(|x| x.as_bool()).unwrap_or(def)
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

/// Palette stops in linear RGB (0..1).
fn palette(name: &str) -> Vec<[f32; 3]> {
    match name {
        "moss" => vec![[0.012, 0.03, 0.01], [0.07, 0.18, 0.05], [0.28, 0.42, 0.12], [0.75, 0.78, 0.45]],
        "slate" => vec![[0.02, 0.025, 0.035], [0.10, 0.13, 0.18], [0.34, 0.39, 0.46], [0.82, 0.86, 0.9]],
        "gold" => vec![[0.05, 0.025, 0.005], [0.35, 0.16, 0.02], [0.85, 0.52, 0.10], [1.0, 0.9, 0.55]],
        "ocean" => vec![[0.005, 0.02, 0.05], [0.02, 0.12, 0.28], [0.05, 0.42, 0.55], [0.65, 0.92, 0.95]],
        _ => vec![[0.03, 0.01, 0.01], [0.28, 0.04, 0.02], [0.85, 0.25, 0.05], [1.0, 0.82, 0.35]],
    }
}

fn palette_names() -> &'static [&'static str] {
    &["lava", "moss", "slate", "gold", "ocean"]
}

fn noise_names() -> &'static [&'static str] {
    &["fbm_perlin", "perlin", "value", "worley", "fbm_worley", "ridged", "cellular"]
}

fn pattern_names() -> &'static [&'static str] {
    &["clouds", "marble", "wood", "rings", "cells", "terrain"]
}

fn view_names() -> &'static [&'static str] {
    &["lit", "albedo", "normal", "height", "roughness", "metallic", "ao"]
}

/// One layer of procedural height in 0..1 from upstream texel noise.
fn height_source(kind: &str, p: [f32; 3], seed: u32, octaves: u32) -> f32 {
    let n = octaves.clamp(1, 8);
    match kind {
        "perlin" => noise::perlin(p, seed),
        "value" => noise::value(p, seed),
        "worley" => noise::worley(p, seed),
        "cellular" => {
            let (f1, f2, _id) = noise::cellular(p, seed);
            clamp01((f2 - f1) * 1.6)
        }
        "fbm_worley" => clamp01(0.5 + (noise::fbm(p, n, seed, noise::worley) - 0.5) * 2.0),
        "ridged" => clamp01(1.0 - (noise::fbm(p, n, seed, noise::perlin) * 2.0 - 1.0).abs()),
        _ => clamp01(0.5 + (noise::fbm(p, n, seed, noise::perlin) - 0.5) * 2.1),
    }
}

fn pattern_value(pattern: &str, kind: &str, u: f32, v: f32, scale: f32, seed: u32, octaves: u32) -> f32 {
    let p = [u * scale, v * scale, 0.37];
    match pattern {
        "marble" => {
            let n = noise::fbm([u * scale, v * scale, 1.7], octaves.clamp(1, 8), seed, noise::perlin);
            clamp01(0.5 + 0.5 * (std::f32::consts::PI * (u * scale * 2.0 + n * 2.4)).sin())
        }
        "wood" => {
            let n = noise::fbm([u * scale * 0.6, v * scale * 0.6, 2.3], octaves.clamp(1, 8), seed, noise::perlin);
            let d = (u * scale + n * 0.35) * 9.0;
            clamp01(0.5 + 0.5 * (d.sin() + 0.35 * (d * 2.0).sin()))
        }
        "rings" => {
            let (f1, _f2, _id) = noise::cellular([u * scale * 1.5, v * scale * 1.5, 0.5], seed);
            let r = (f1 * 12.0).fract();
            clamp01(1.0 - (r - 0.5).abs() * 2.0)
        }
        "cells" => {
            let (f1, _f2, _id) = noise::cellular([u * scale * 2.0, v * scale * 2.0, 0.9], seed);
            clamp01(1.0 - f1 * 1.4)
        }
        "terrain" => clamp01(1.0 - (noise::fbm(p, octaves.clamp(1, 8), seed, noise::perlin) * 2.0 - 1.0).abs()),
        _ => height_source(kind, p, seed, octaves),
    }
}

fn curve_by_name(name: &str) -> CurvePreset {
    CurvePreset::ALL.iter().copied().find(|c| c.id().eq_ignore_ascii_case(name) || c.label().eq_ignore_ascii_case(name)).unwrap_or(CurvePreset::Round)
}

struct Params {
    work: usize,
    prev: usize,
    noise: String,
    pattern: String,
    palette_name: String,
    scale: f32,
    octaves: u32,
    seed: u32,
    blend: BlendMode,
    blend_amount: f32,
    curve: CurvePreset,
    balance: f32,
    contrast: f32,
    invert: bool,
    normal_intensity: f32,
    roughness: f32,
    metallic: f32,
    azimuth: f32,
    elevation: f32,
    sun: f32,
    sky: f32,
    view: String,
}

impl Params {
    fn from_json(req: &Json) -> Params {
        let blend_name = arg_s(req, "blend", "Overlay");
        Params {
            work: arg_f(req, "work", 128.0).clamp(48.0, 256.0) as usize,
            prev: arg_f(req, "preview", 48.0).clamp(16.0, 96.0) as usize,
            noise: arg_s(req, "noise", "fbm_perlin"),
            pattern: arg_s(req, "pattern", "clouds"),
            palette_name: arg_s(req, "palette", "lava"),
            scale: arg_f(req, "scale", 4.0).clamp(0.5, 24.0) as f32,
            octaves: arg_f(req, "octaves", 4.0).clamp(1.0, 8.0) as u32,
            seed: arg_f(req, "seed", 42.0).clamp(0.0, 99999.0) as u32,
            blend: BlendMode::parse(&blend_name).unwrap_or(BlendMode::Overlay),
            blend_amount: arg_f(req, "blend_amount", 0.65).clamp(0.0, 1.0) as f32,
            curve: curve_by_name(&arg_s(req, "curve", "Ease")),
            balance: arg_f(req, "balance", 0.5).clamp(0.0, 1.0) as f32,
            contrast: arg_f(req, "contrast", 0.0).clamp(0.0, 1.0) as f32,
            invert: arg_b(req, "invert", false),
            normal_intensity: arg_f(req, "normal_intensity", 10.0).clamp(0.0, 50.0) as f32,
            roughness: arg_f(req, "roughness", 0.5).clamp(0.03, 1.0) as f32,
            metallic: arg_f(req, "metallic", 0.0).clamp(0.0, 1.0) as f32,
            azimuth: arg_f(req, "azimuth", 35.0) as f32,
            elevation: arg_f(req, "elevation", 50.0).clamp(-90.0, 90.0) as f32,
            sun: arg_f(req, "sun", 1.05).clamp(0.0, 6.0) as f32,
            sky: arg_f(req, "sky", 0.38).clamp(0.0, 3.0) as f32,
            view: arg_s(req, "view", "lit"),
        }
    }
}

struct Rendered {
    cells: Vec<String>,
    pw: usize,
    ph: usize,
    min: f32,
    max: f32,
    mean: f32,
    blend: String,
    curve: String,
    palette: String,
    view: String,
    normal_peak: f32,
    lit_peak: [f32; 3],
}

fn render(p: &Params) -> Rendered {
    let w = p.work;
    let h = w;
    let n = w * h;
    let mut height = vec![0.0f32; n];
    let stops = palette(&p.palette_name);

    // 1) two procedural noise layers combined through texturecraft_core::blend
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let v = (y as f32 + 0.5) / h as f32;
            let a = pattern_value(&p.pattern, &p.noise, u, v, p.scale, p.seed, p.octaves);
            let b = height_source(&p.noise, [u * p.scale * 3.1 + 11.3, v * p.scale * 3.1 + 5.7, 0.73], p.seed.wrapping_add(7919), p.octaves);
            let a = shape_gray(a, p.balance, p.contrast, p.invert);
            let blended = blend3(p.blend, [a; 3], [b; 3]);
            let mixed = mix3([a; 3], blended, p.blend_amount);
            let shaped = p.curve.at(clamp01(mixed[0]));
            height[y * w + x] = shaped;
        }
    }

    // 2) height -> tangent normal through upstream HeightToNormal
    let h2n = HeightToNormal { world_units: false, intensity: p.normal_intensity, ..HeightToNormal::LIBRARY };
    let mut normals = vec![[0.0f32; 3]; n];
    for y in 0..h {
        for x in 0..w {
            let hl = height[y * w + ((x + w - 1) % w)];
            let hr = height[y * w + ((x + 1) % w)];
            let hu = height[((y + h - 1) % h) * w + x];
            let hd = height[((y + 1) % h) * w + x];
            let slope = [(hr - hl) * 0.5, (hd - hu) * 0.5];
            normals[y * w + x] = h2n.normal_for_size(slope, [w as u32, h as u32]);
        }
    }

    // 3) bridge-side AO / curvature from the height against a 5x5 wrapped blur
    let radius: i32 = 2;
    let mut blur = vec![0.0f32; n];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0f32;
            let mut cnt = 0.0f32;
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    let xx = ((x as i32 + dx).rem_euclid(w as i32)) as usize;
                    let yy = ((y as i32 + dy).rem_euclid(h as i32)) as usize;
                    acc += height[yy * w + xx];
                    cnt += 1.0;
                }
            }
            blur[y * w + x] = acc / cnt;
        }
    }

    // 4) material channels (upstream Channel::ALL defaults, overridden with the request)
    let mut channels: Vec<[f32; 3]> = Channel::ALL.iter().map(|c| c.default_value()).collect();
    channels[Channel::Roughness.index()] = [p.roughness; 3];
    channels[Channel::Metallic.index()] = [p.metallic; 3];
    channels[Channel::AmbientOcclusion.index()] = [1.0; 3];

    let lighting = match p.palette_name.as_str() {
        "moss" => StylizedLighting { sky_color: [0.25, 0.4, 0.45], horizon_color: [0.55, 0.62, 0.55], ground_color: [0.05, 0.06, 0.03], ..StylizedLighting::library() },
        "ocean" => StylizedLighting { sky_color: [0.2, 0.5, 0.85], horizon_color: [0.65, 0.78, 0.86], ground_color: [0.02, 0.05, 0.1], ..StylizedLighting::library() },
        _ => StylizedLighting::library(),
    };
    let sun = SunAndSky {
        sun: DirectionalLight { azimuth: p.azimuth, elevation: p.elevation, intensity: p.sun, color: [1.0, 0.96, 0.88] },
        sky_intensity: p.sky,
        diffuse_ao: 1.0,
    };
    let shading = lighting.shading(sun);

    let mut min_h = f32::MAX;
    let mut max_h = f32::MIN;
    let mut sum_h = 0.0f32;
    let mut normal_peak = 0.0f32;
    let mut lit_peak = [0.0f32; 3];

    let pw_used = p.prev.min(w).max(1);
    let mut cells_acc = vec![[0.0f32; 3]; pw_used * pw_used];
    let mut cells_n = vec![0.0f32; pw_used * pw_used];

    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let hv = height[i];
            min_h = min_h.min(hv);
            max_h = max_h.max(hv);
            sum_h += hv;

            let alb = ramp(&stops, &[], true, hv).unwrap_or([hv, hv, hv]);
            let diff = hv - blur[i];
            let ao = clamp01(1.0 - 3.0 * (-diff).max(0.0));
            let curvature = clamp01(0.5 + 3.0 * diff);
            let nrm = normals[i];
            normal_peak = normal_peak.max(nrm[0].abs()).max(nrm[1].abs());
            // tangent (x right, y down, z out) -> world (x right, y up, z toward viewer)
            let world = [nrm[0], nrm[2], nrm[1]];
            let lit = shading.shade(alb, world, [ao, curvature], &channels);
            lit_peak[0] = lit_peak[0].max(lit[0]);
            lit_peak[1] = lit_peak[1].max(lit[1]);
            lit_peak[2] = lit_peak[2].max(lit[2]);

            let shown: [f32; 3] = match p.view.as_str() {
                "albedo" => [linear_to_srgb(alb[0]), linear_to_srgb(alb[1]), linear_to_srgb(alb[2])],
                "normal" => [nrm[0] * 0.5 + 0.5, nrm[1] * 0.5 + 0.5, nrm[2] * 0.5 + 0.5],
                "height" => [hv, hv, hv],
                "roughness" => [p.roughness, p.roughness, p.roughness],
                "metallic" => [p.metallic, p.metallic, p.metallic],
                "ao" => [ao, ao, ao],
                _ => [linear_to_srgb(lit[0]), linear_to_srgb(lit[1]), linear_to_srgb(lit[2])],
            };
            let k = (y * pw_used / h) * pw_used + (x * pw_used / w);
            cells_acc[k][0] += shown[0];
            cells_acc[k][1] += shown[1];
            cells_acc[k][2] += shown[2];
            cells_n[k] += 1.0;
        }
    }

    let mut cells = Vec::with_capacity(pw_used * pw_used);
    for k in 0..pw_used * pw_used {
        let c = if cells_n[k] > 0.0 { [cells_acc[k][0] / cells_n[k], cells_acc[k][1] / cells_n[k], cells_acc[k][2] / cells_n[k]] } else { [0.0; 3] };
        cells.push(hex(c));
    }
    Rendered {
        cells,
        pw: pw_used,
        ph: pw_used,
        min: min_h,
        max: max_h,
        mean: sum_h / n as f32,
        blend: format!("{:?}", p.blend),
        curve: p.curve.label().to_string(),
        palette: p.palette_name.clone(),
        view: p.view.clone(),
        normal_peak,
        lit_peak,
    }
}

fn render_impl(req: &Json) -> Json {
    let p = Params::from_json(req);
    let r = render(&p);
    json!({
        "ok": true,
        "preview_w": r.pw,
        "preview_h": r.ph,
        "cells": r.cells,
        "stats": {
            "height_min": ((r.min as f64) * 1000.0).round() / 1000.0,
            "height_max": ((r.max as f64) * 1000.0).round() / 1000.0,
            "height_mean": ((r.mean as f64) * 1000.0).round() / 1000.0,
            "normal_peak": ((r.normal_peak as f64) * 1000.0).round() / 1000.0,
            "lit_peak": [r.lit_peak[0], r.lit_peak[1], r.lit_peak[2]],
            "work": p.work,
        },
        "used": {
            "blend": r.blend,
            "curve": r.curve,
            "palette": r.palette,
            "view": r.view,
            "noise": p.noise,
            "pattern": p.pattern,
            "easing": "texturecraft_core::StylizedShading::shade",
        }
    })
}

fn version_json() -> Json {
    json!({
        "ok": true,
        "bridge": "texturecraft-ohos-bridge",
        "version": env!("CARGO_PKG_VERSION"),
        "upstream_tag": UPSTREAM_TAG,
        "upstream_commit": UPSTREAM_COMMIT,
        "crates": CRATES,
        "core": "texturecraft_texel::noise::{perlin,worley,cellular,value,fbm} + texturecraft_core::{blend3,mix3,shape_gray,ramp,CurvePreset::at,HeightToNormal::normal_for_size,StylizedShading::shade}",
    })
}

fn catalog_json() -> Json {
    let blends: Vec<Json> = BlendMode::all().map(|m| json!({"id": format!("{:?}", m), "label": m.label()})).collect();
    let curves: Vec<Json> = CurvePreset::ALL.iter().map(|c| json!({"id": c.id(), "label": c.label()})).collect();
    json!({
        "ok": true,
        "noise": noise_names(),
        "patterns": pattern_names(),
        "palettes": palette_names(),
        "views": view_names(),
        "blend_modes": blends,
        "curves": curves,
    })
}

#[no_mangle]
pub extern "C" fn tc_version() -> *mut c_char {
    to_c(version_json().to_string())
}

#[no_mangle]
pub extern "C" fn tc_catalog() -> *mut c_char {
    to_c(catalog_json().to_string())
}

#[no_mangle]
pub extern "C" fn tc_render(input: *const c_char) -> *mut c_char {
    let s = cstr_to_string(input);
    let out = catch_unwind(AssertUnwindSafe(|| {
        let req: Json = serde_json::from_str(&s).unwrap_or_else(|_| json!({}));
        render_impl(&req).to_string()
    }))
    .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"panic in tc_render\"}".to_string());
    to_c(out)
}

#[no_mangle]
pub extern "C" fn tc_free_string(s: *mut c_char) {
    if !s.is_null() {
        unsafe {
            let _ = CString::from_raw(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn default_render_produces_a_varied_texture() {
        let r = render_impl(&json!({"preview": 32, "work": 64}));
        assert_eq!(r["ok"], true);
        let cells = r["cells"].as_array().unwrap();
        assert_eq!(cells.len(), 32 * 32);
        let mut set = BTreeMap::new();
        for c in cells {
            *set.entry(c.as_str().unwrap().to_string()).or_insert(0) += 1;
        }
        assert!(set.len() > 40, "texture must have tonal variation, got {} unique colours", set.len());
        assert!(r["stats"]["height_max"].as_f64().unwrap() > r["stats"]["height_min"].as_f64().unwrap());
    }

    #[test]
    fn height_to_normal_and_stylized_shading_move_with_light_and_view() {
        let base = json!({"preview": 24, "work": 64, "pattern": "terrain", "noise": "fbm_perlin", "scale": 5, "normal_intensity": 12});
        let mut lit = base.clone();
        lit["view"] = json!("lit");
        let mut nrm = base.clone();
        nrm["view"] = json!("normal");
        let mut hgt = base.clone();
        hgt["view"] = json!("height");
        let a = render_impl(&lit);
        let b = render_impl(&nrm);
        let c = render_impl(&hgt);
        assert_ne!(a["cells"], b["cells"]);
        assert_ne!(a["cells"], c["cells"]);
        assert!(a["stats"]["normal_peak"].as_f64().unwrap() > 0.05, "height field must tilt normals");
        let mut rot = lit.clone();
        rot["azimuth"] = json!(215.0);
        let d = render_impl(&rot);
        assert_ne!(a["cells"], d["cells"], "rotating the light must change the shaded preview");
    }

    #[test]
    fn blend_modes_seeds_and_curves_change_the_result() {
        let a = render_impl(&json!({"preview": 16, "work": 48, "blend": "Multiply", "blend_amount": 0.8}));
        let b = render_impl(&json!({"preview": 16, "work": 48, "blend": "Screen", "blend_amount": 0.8}));
        let c = render_impl(&json!({"preview": 16, "work": 48, "blend": "Multiply", "blend_amount": 0.8, "seed": 7}));
        let d = render_impl(&json!({"preview": 16, "work": 48, "blend": "Multiply", "blend_amount": 0.8, "curve": "Peak"}));
        assert_ne!(a["cells"], b["cells"], "Multiply vs Screen must differ");
        assert_ne!(a["cells"], c["cells"], "seed must change noise");
        assert_ne!(a["cells"], d["cells"], "curve preset must reshape the height");
        assert_eq!(a["used"]["blend"], "Multiply");
    }

    #[test]
    fn catalog_lists_upstream_blend_modes_curves_and_noise() {
        let c = catalog_json();
        assert!(c["blend_modes"].as_array().unwrap().iter().any(|m| m["id"] == "Overlay"));
        assert!(c["blend_modes"].as_array().unwrap().len() >= 20);
        assert_eq!(c["curves"].as_array().unwrap().len(), 12);
        assert!(c["noise"].as_array().unwrap().iter().any(|m| m == "worley"));
    }

    #[test]
    fn c_abi_roundtrip() {
        let p = tc_version();
        let s = cstr_to_string(p);
        assert!(s.contains("v0.7.4"));
        tc_free_string(p);
        let arg = CString::new("{\"preview\":16,\"work\":32}").unwrap();
        let q = tc_render(arg.as_ptr());
        let t = cstr_to_string(q);
        assert!(t.contains("\"ok\":true"));
        tc_free_string(q);
    }
}
