//! C ABI bridge from the OpenHarmony NAPI module to the vendored upstream `photocraft-compose`
//! CPU compositor adjustment engine (upstream storytold/photocraft v0.24.6): Photoshop-style
//! adjustment layers evaluated by `photocraft_compose::adjust::{apply_in, adjust_color}` over a
//! `Buffer` — Brightness/Contrast (legacy and modern), Levels, Curves, Exposure, Vibrance
//! (legacy and modern measured tables), Hue/Saturation, Color Balance, Black & White, Photo
//! Filter, Channel Mixer, Gradient Map, Invert, Posterize, Threshold.
//!
//! The bridge renders a procedural test photograph (sky, sun, colour patches, skin, grey ramp),
//! applies an ordered adjustment stack through the real engine and returns the preview grid,
//! statistics, histogram and colour probes. Every string returned across the ABI is a heap C
//! string owned by the caller and released with `pc_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::OnceLock;

use photocraft_color::ColorMode;
use photocraft_compose::adjust::{apply_in, adjust_color, Transfer};
use photocraft_compose::Buffer;
use photocraft_geom::Rect;
use photocraft_doc::adjust::{Adjustment, CurvePoint, HueRange, LevelsChannel, ToneSpace};
use serde_json::{json, Value as Json};

pub const UPSTREAM_TAG: &str = "v0.24.6";
pub const UPSTREAM_COMMIT: &str = "3d66f4ef4448acd3ff969884df052d4b8cacf2f7";

const CRATES: &[&str] = &[
    "photocraft-compose",
    "photocraft-doc",
    "photocraft-color",
    "photocraft-raster",
    "photocraft-vector",
    "photocraft-geom",
    "craft-cms",
    "craft-tracked",
    "craft-ui-macros",
];

const W: usize = 64;
const H: usize = 40;
const PW: usize = 32;
const PH: usize = 20;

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

fn guard(f: impl FnOnce() -> Json) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(f))
        .unwrap_or_else(|_| json!({"ok": false, "error": "panic inside PhotoCraft adjustment engine"}));
    to_c(result.to_string())
}

fn err(msg: impl Into<String>) -> Json {
    json!({"ok": false, "error": msg.into()})
}

fn hex(c: [f32; 4]) -> String {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    format!("#{:02x}{:02x}{:02x}", ch(c[0]), ch(c[1]), ch(c[2]))
}

fn luma(c: [f32; 4]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Procedural "test photograph" in sRGB 0..1 (straight alpha 1): a sky gradient with a sun,
/// skin and synthetic colour patches, and a grey ramp.
fn synth_photo() -> &'static [[f32; 4]] {
    static PHOTO: OnceLock<Vec<[f32; 4]>> = OnceLock::new();
    PHOTO.get_or_init(|| {
        let mut px = Vec::with_capacity(W * H);
        let patches: [[f32; 3]; 6] = [
            [0.80, 0.58, 0.45], // skin
            [0.82, 0.16, 0.13], // red
            [0.93, 0.72, 0.14], // yellow
            [0.24, 0.55, 0.22], // green
            [0.16, 0.52, 0.62], // cyan
            [0.22, 0.30, 0.78], // blue
        ];
        for y in 0..H {
            let v = y as f32 / (H - 1) as f32;
            for x in 0..W {
                let u = x as f32 / (W - 1) as f32;
                let c: [f32; 3] = if v < 0.48 {
                    // sky gradient (deep blue -> pale warm near the horizon)
                    let t = v / 0.48;
                    let mut c = [0.16 + 0.55 * t, 0.36 + 0.42 * t, 0.80 + 0.08 * t];
                    // sun disc
                    let (sx, sy) = (0.72f32, 0.22f32);
                    let d = ((u - sx).powi(2) + ((v - sy) * (H as f32 / W as f32)).powi(2)).sqrt();
                    if d < 0.085 {
                        let glow = (1.0 - d / 0.085).clamp(0.0, 1.0);
                        c = [c[0] + (1.0 - c[0]) * glow, c[1] + (0.97 - c[1]) * glow, c[2] + (0.86 - c[2]) * glow];
                    }
                    c
                } else if v < 0.80 {
                    // colour patch row
                    let idx = ((u * 5.999) as usize).min(5);
                    let t = (v - 0.48) / 0.32;
                    patches[idx].map(|ch| (ch * (0.82 + 0.18 * t)).clamp(0.0, 1.0))
                } else {
                    // grey ramp 0.04 .. 1.0 with a warm cast on the far right to exercise WB-ish ops
                    let g = 0.04 + u * 0.94;
                    [g, g * 0.98, g * 0.94]
                };
                px.push([c[0], c[1], c[2], 1.0]);
            }
        }
        px
    })
}

fn buffer_from(px: &[[f32; 4]]) -> Buffer {
    let mut buf = Buffer::transparent(Rect { x0: 0, y0: 0, x1: W as i32, y1: H as i32 });
    buf.px.copy_from_slice(px);
    buf
}

fn preview_hex(px: &[[f32; 4]]) -> Vec<String> {
    let mut out = Vec::with_capacity(PW * PH);
    for py in 0..PH {
        for pxx in 0..PW {
            let mut acc = [0.0f32; 4];
            for dy in 0..2 {
                for dx in 0..2 {
                    let p = px[(py * 2 + dy) * W + pxx * 2 + dx];
                    for ch in 0..4 {
                        acc[ch] += p[ch];
                    }
                }
            }
            out.push(hex([acc[0] / 4.0, acc[1] / 4.0, acc[2] / 4.0, 1.0]));
        }
    }
    out
}

fn stats_of(px: &[[f32; 4]]) -> Json {
    let n = px.len().max(1) as f64;
    let mut mean = [0.0f64; 3];
    let mut lmean = 0.0f64;
    let mut hi = 0usize;
    let mut lo = 0usize;
    let mut sat = 0.0f64;
    for p in px {
        for ch in 0..3 {
            mean[ch] += p[ch].clamp(0.0, 1.0) as f64;
        }
        let y = luma(*p).clamp(0.0, 1.0) as f64;
        lmean += y;
        if y >= 0.996 {
            hi += 1;
        }
        if y <= 0.004 {
            lo += 1;
        }
        let mx = p[0].max(p[1]).max(p[2]);
        let mn = p[0].min(p[1]).min(p[2]);
        sat += if mx > 1e-4 { ((mx - mn) / mx) as f64 } else { 0.0 };
    }
    let lmean = lmean / n;
    let mut lvar = 0.0f64;
    let mut hist = [0usize; 16];
    for p in px {
        let y = luma(*p).clamp(0.0, 1.0) as f64;
        lvar += (y - lmean).powi(2);
        hist[((y * 16.0) as usize).min(15)] += 1;
    }
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    json!({
        "mean": [r3(mean[0] / n), r3(mean[1] / n), r3(mean[2] / n)],
        "luma_mean": r3(lmean),
        "luma_std": r3((lvar / n).sqrt()),
        "clip_black": r3(lo as f64 / n),
        "clip_white": r3(hi as f64 / n),
        "saturation": r3(sat / n),
        "hist": hist.to_vec(),
    })
}

fn fnum(v: &Json, key: &str, default: f32) -> f32 {
    v.get(key).and_then(|x| x.as_f64()).filter(|x| x.is_finite()).map(|x| x as f32).unwrap_or(default)
}

fn fbool(v: &Json, key: &str, default: bool) -> bool {
    v.get(key).and_then(|x| x.as_bool()).unwrap_or(default)
}

fn farr3(v: &Json, key: &str, default: [f32; 3]) -> [f32; 3] {
    match v.get(key).and_then(|x| x.as_array()).filter(|a| a.len() == 3) {
        Some(a) => {
            let mut out = default;
            for i in 0..3 {
                if let Some(n) = a[i].as_f64().filter(|n| n.is_finite()) {
                    out[i] = n as f32;
                }
            }
            out
        }
        None => default,
    }
}

fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        lo
    }
}

fn bw_weights(name: &str) -> Option<[f32; 6]> {
    // Photoshop Black & White mix percentages: red, yellow, green, cyan, blue, magenta
    Some(match name {
        "default" => [40.0, 60.0, 40.0, 60.0, 20.0, 80.0],
        "red" => [90.0, 60.0, 30.0, 50.0, 15.0, 70.0],
        "yellow" => [70.0, 85.0, 40.0, 40.0, 10.0, 60.0],
        "green" => [30.0, 50.0, 90.0, 60.0, 20.0, 50.0],
        "blue" => [20.0, 20.0, 20.0, 50.0, 90.0, 80.0],
        "magenta" => [50.0, 30.0, 10.0, 40.0, 30.0, 90.0],
        "infrared" => [80.0, 70.0, 20.0, -20.0, -50.0, 90.0],
        _ => return None,
    })
}

fn filter_color(name: &str) -> Option<[f32; 3]> {
    Some(match name {
        "warming85" => [0.925, 0.541, 0.0],
        "warming81" => [0.929, 0.722, 0.459],
        "cooling82" => [0.522, 0.722, 0.93],
        "cooling80" => [0.549, 0.749, 1.0],
        "sepia" => [0.702, 0.451, 0.251],
        "deep_yellow" => [0.98, 0.82, 0.3],
        "deep_red" => [0.98, 0.35, 0.3],
        _ => return None,
    })
}

fn gradient_stops(v: &Json) -> Result<(Vec<(f32, [f32; 3])>, bool, bool), String> {
    let name = v.get("preset").and_then(|x| x.as_str()).unwrap_or("bw");
    let stops: Vec<(f32, [f32; 3])> = match name {
        "bw" => vec![(0.0, [0.0, 0.0, 0.0]), (1.0, [1.0, 1.0, 1.0])],
        "sepia" => vec![(0.0, [0.10, 0.06, 0.03]), (0.5, [0.55, 0.40, 0.25]), (1.0, [1.0, 0.95, 0.82])],
        "sunset" => vec![(0.0, [0.08, 0.02, 0.18]), (0.5, [0.85, 0.30, 0.25]), (1.0, [1.0, 0.90, 0.45])],
        "cyanotype" => vec![(0.0, [0.02, 0.05, 0.15]), (1.0, [0.75, 0.90, 1.0])],
        "custom" => {
            let mut s = Vec::new();
            if let Some(arr) = v.get("stops").and_then(|x| x.as_array()) {
                for item in arr.iter().take(16) {
                    let pair = item.as_array();
                    match pair {
                        Some(p) if p.len() == 2 => {
                            let pos = p[0].as_f64().unwrap_or(0.0) as f32;
                            let col = p[1].as_array().filter(|c| c.len() == 3);
                            if let Some(c) = col {
                                s.push((
                                    clamp(pos, 0.0, 1.0),
                                    [
                                        c[0].as_f64().unwrap_or(0.0) as f32,
                                        c[1].as_f64().unwrap_or(0.0) as f32,
                                        c[2].as_f64().unwrap_or(0.0) as f32,
                                    ],
                                ));
                            }
                        }
                        _ => {}
                    }
                }
            }
            if s.len() < 2 {
                return Err("gradient_map custom needs at least 2 stops [[pos,[r,g,b]], ...]".into());
            }
            s
        }
        other => return Err(format!("unknown gradient_map preset: {other}")),
    };
    Ok((stops, fbool(v, "reverse", false), fbool(v, "dither", false)))
}

fn build_adj(entry: &Json) -> Result<(Adjustment, String), String> {
    let op = entry.get("op").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
    let adj = match op.as_str() {
        "brightness_contrast" | "brightness" => Adjustment::BrightnessContrast {
            brightness: clamp(fnum(entry, "brightness", 0.0), -150.0, 150.0),
            contrast: clamp(fnum(entry, "contrast", 0.0), -100.0, 100.0),
            legacy: fbool(entry, "legacy", false),
        },
        "exposure" => {
            let gamma = fnum(entry, "gamma", 1.0);
            if gamma < 0.1 {
                return Err("exposure gamma must be >= 0.1".into());
            }
            Adjustment::Exposure {
                exposure: clamp(fnum(entry, "exposure", 0.0), -5.0, 5.0),
                offset: clamp(fnum(entry, "offset", 0.0), -0.5, 0.5),
                gamma: clamp(gamma, 0.1, 9.99),
            }
        }
        "levels" => {
            let in_black = clamp(fnum(entry, "in_black", 0.0), 0.0, 1.0);
            let in_white = clamp(fnum(entry, "in_white", 1.0), 0.0, 1.0);
            if in_white <= in_black + 0.001 {
                return Err("levels in_white must be greater than in_black".into());
            }
            let master = LevelsChannel {
                in_black,
                in_white,
                gamma: clamp(fnum(entry, "gamma", 1.0), 0.1, 9.99),
                out_black: clamp(fnum(entry, "out_black", 0.0), 0.0, 1.0),
                out_white: clamp(fnum(entry, "out_white", 1.0), 0.0, 1.0),
            };
            Adjustment::Levels {
                master,
                per_channel: [LevelsChannel::default(), LevelsChannel::default(), LevelsChannel::default()],
                space: ToneSpace::Rgb,
                black: LevelsChannel::default(),
            }
        }
        "curves" => {
            let mut master: Vec<CurvePoint> = Vec::new();
            if let Some(arr) = entry.get("points").and_then(|v| v.as_array()) {
                for p in arr.iter().take(32) {
                    if let Some(pair) = p.as_array().filter(|p| p.len() == 2) {
                        let input = pair[0].as_f64().unwrap_or(0.0) as f32;
                        let output = pair[1].as_f64().unwrap_or(0.0) as f32;
                        if input.is_finite() && output.is_finite() {
                            master.push(CurvePoint { input: clamp(input, 0.0, 1.0), output: clamp(output, 0.0, 1.0) });
                        }
                    }
                }
            }
            if master.len() < 2 {
                return Err("curves needs at least 2 points [[input,output],...]".into());
            }
            master.sort_by(|a, b| a.input.total_cmp(&b.input));
            Adjustment::Curves {
                master,
                per_channel: [Vec::new(), Vec::new(), Vec::new()],
                space: ToneSpace::Rgb,
                black: Vec::new(),
                pencil: fbool(entry, "pencil", false),
            }
        }
        "vibrance" => Adjustment::Vibrance {
            vibrance: clamp(fnum(entry, "vibrance", 0.0), -100.0, 100.0),
            saturation: clamp(fnum(entry, "saturation", 0.0), -100.0, 100.0),
            temperature: clamp(fnum(entry, "temperature", 0.0), -100.0, 100.0),
            tint: clamp(fnum(entry, "tint", 0.0), -100.0, 100.0),
            use_legacy: fbool(entry, "use_legacy", true),
        },
        "hue_saturation" | "huesaturation" => Adjustment::HueSaturation {
            hue: clamp(fnum(entry, "hue", 0.0), -180.0, 180.0),
            saturation: clamp(fnum(entry, "saturation", 0.0), -100.0, 100.0),
            lightness: clamp(fnum(entry, "lightness", 0.0), -100.0, 100.0),
            colorize: fbool(entry, "colorize", false),
            ranges: HueRange::defaults(),
        },
        "color_balance" => Adjustment::ColorBalance {
            shadows: farr3(entry, "shadows", [0.0; 3]).map(|v| clamp(v, -100.0, 100.0)),
            midtones: farr3(entry, "midtones", [0.0; 3]).map(|v| clamp(v, -100.0, 100.0)),
            highlights: farr3(entry, "highlights", [0.0; 3]).map(|v| clamp(v, -100.0, 100.0)),
            preserve_luminosity: fbool(entry, "preserve_luminosity", true),
        },
        "black_white" | "blackwhite" => {
            let preset = entry.get("preset").and_then(|v| v.as_str()).unwrap_or("default");
            let mut weights = bw_weights(preset).ok_or_else(|| format!("unknown black_white preset: {preset}"))?;
            if let Some(arr) = entry.get("weights").and_then(|v| v.as_array()).filter(|a| a.len() == 6) {
                for i in 0..6 {
                    if let Some(n) = arr[i].as_f64() {
                        weights[i] = clamp(n as f32, -200.0, 300.0);
                    }
                }
            }
            let tint = match entry.get("tint").and_then(|v| v.as_array()).filter(|a| a.len() == 3) {
                Some(a) => Some([
                    a[0].as_f64().unwrap_or(0.5) as f32,
                    a[1].as_f64().unwrap_or(0.5) as f32,
                    a[2].as_f64().unwrap_or(0.5) as f32,
                ]),
                None => None,
            };
            Adjustment::BlackWhite { weights, tint }
        }
        "photo_filter" | "photofilter" => {
            let preset = entry.get("preset").and_then(|v| v.as_str()).unwrap_or("warming85");
            let color = filter_color(preset).ok_or_else(|| format!("unknown photo_filter preset: {preset}"))?;
            Adjustment::PhotoFilter {
                color,
                density: clamp(fnum(entry, "density", 25.0), 0.0, 100.0) / 100.0,
                preserve_luminosity: fbool(entry, "preserve_luminosity", true),
            }
        }
        "channel_mixer" | "channelmixer" => {
            let mut matrix = [[0.0f32; 4]; 3];
            if let Some(rows) = entry.get("matrix").and_then(|v| v.as_array()).filter(|a| a.len() == 3) {
                for r in 0..3 {
                    if let Some(row) = rows[r].as_array().filter(|a| a.len() == 4) {
                        for c in 0..4 {
                            matrix[r][c] = clamp(row[c].as_f64().unwrap_or(0.0) as f32 / 100.0, -2.0, 2.0);
                        }
                    }
                }
            } else {
                return Err("channel_mixer needs matrix [[r,g,b,c],[...],[...]] in percent".into());
            }
            Adjustment::ChannelMixer { matrix, monochrome: fbool(entry, "monochrome", false), cmyk: None }
        }
        "gradient_map" | "gradientmap" => {
            let (stops, reverse, dither) = gradient_stops(entry)?;
            Adjustment::GradientMap { stops, reverse, dither, source: None }
        }
        "invert" => Adjustment::Invert,
        "posterize" => {
            let levels = fnum(entry, "levels", 6.0).round();
            if !(2.0..=255.0).contains(&levels) {
                return Err("posterize levels must be in 2..=255".into());
            }
            Adjustment::Posterize { levels: levels as u32 }
        }
        "threshold" => Adjustment::Threshold { level: clamp(fnum(entry, "level", 0.5), 0.0, 1.0) },
        other => return Err(format!("unknown adjustment op: {other}")),
    };
    let label = adj.label().to_string();
    Ok((adj, label))
}

const PROBES: [(&str, [f32; 3]); 7] = [
    ("black", [0.0, 0.0, 0.0]),
    ("mid grey", [0.5, 0.5, 0.5]),
    ("white", [1.0, 1.0, 1.0]),
    ("skin", [0.80, 0.58, 0.45]),
    ("red", [0.82, 0.16, 0.13]),
    ("sky", [0.30, 0.55, 0.86]),
    ("foliage", [0.24, 0.55, 0.22]),
];

fn parse_ops(v: &Json) -> Result<Vec<Json>, String> {
    let arr = match v {
        Json::Array(a) => a.clone(),
        Json::Object(o) => o
            .get("ops")
            .and_then(|x| x.as_array())
            .cloned()
            .ok_or_else(|| "expected an array of ops or an object with an \"ops\" array".to_string())?,
        _ => return Err("expected an array of ops or an object with an \"ops\" array".to_string()),
    };
    if arr.len() > 24 {
        return Err("adjustment stack is limited to 24 ops".into());
    }
    Ok(arr)
}

fn render(stack: &Json) -> Result<Json, String> {
    let entries = parse_ops(stack)?;
    let mut built: Vec<(Adjustment, String)> = Vec::with_capacity(entries.len());
    for (i, e) in entries.iter().enumerate() {
        let (adj, label) = build_adj(e).map_err(|msg| format!("op #{i}: {msg}"))?;
        built.push((adj, label));
    }
    let before = synth_photo();
    let mut buf = buffer_from(before);
    for (adj, _) in &built {
        apply_in(adj, &mut buf, Transfer::Srgb, None, ColorMode::Rgb);
    }
    let after = buf.px.clone();

    // colour probes through the same stack, per pixel through `adjust_color`
    let mut probes: Vec<Json> = Vec::with_capacity(PROBES.len());
    for (name, c) in PROBES {
        let mut cur = [c[0], c[1], c[2], 1.0];
        for (adj, _) in &built {
            cur = adjust_color(adj, cur);
        }
        probes.push(json!({
            "name": name,
            "before": hex([c[0], c[1], c[2], 1.0]),
            "after": hex(cur),
            "after_rgb": [
                (cur[0].clamp(0.0, 1.0) * 1000.0).round() / 1000.0,
                (cur[1].clamp(0.0, 1.0) * 1000.0).round() / 1000.0,
                (cur[2].clamp(0.0, 1.0) * 1000.0).round() / 1000.0,
            ],
        }));
    }

    let ops_out: Vec<Json> = built.iter().enumerate().map(|(i, (_, label))| json!({"index": i, "label": label})).collect();
    Ok(json!({
        "ok": true,
        "tag": UPSTREAM_TAG,
        "width": W, "height": H, "preview_w": PW, "preview_h": PH,
        "edit_mode": "8-bit sRGB document (depth None, ColorMode::Rgb)",
        "ops": ops_out,
        "before": preview_hex(before),
        "after": preview_hex(&after),
        "stats": {"before": stats_of(before), "after": stats_of(&after)},
        "probes": probes,
    }))
}

#[no_mangle]
pub extern "C" fn pc_version() -> *mut c_char {
    guard(|| {
        json!({
            "ok": true,
            "bridge": "photocraft-ohos-bridge",
            "version": env!("CARGO_PKG_VERSION"),
            "upstream": "storytold/photocraft",
            "upstream_tag": UPSTREAM_TAG,
            "upstream_commit": UPSTREAM_COMMIT,
            "crates": CRATES,
            "adjusted_via": ["photocraft_compose::adjust::apply_in", "photocraft_compose::adjust::adjust_color"],
        })
    })
}

/// Adjustment op catalog with slider ranges for the ArkUI property editor.
#[no_mangle]
pub extern "C" fn pc_catalog() -> *mut c_char {
    guard(|| {
        json!({
            "ok": true,
            "ops": [
                {"op": "brightness_contrast", "label": "Brightness/Contrast", "params": [
                    {"name": "brightness", "min": -150, "max": 150, "step": 1, "default": 0},
                    {"name": "contrast", "min": -100, "max": 100, "step": 1, "default": 0},
                    {"name": "legacy", "type": "bool", "default": false}
                ]},
                {"op": "exposure", "label": "Exposure", "params": [
                    {"name": "exposure", "min": -5, "max": 5, "step": 0.05, "default": 0},
                    {"name": "offset", "min": -0.5, "max": 0.5, "step": 0.01, "default": 0},
                    {"name": "gamma", "min": 0.1, "max": 3.0, "step": 0.02, "default": 1}
                ]},
                {"op": "levels", "label": "Levels", "params": [
                    {"name": "in_black", "min": 0, "max": 1, "step": 0.01, "default": 0},
                    {"name": "in_white", "min": 0, "max": 1, "step": 0.01, "default": 1},
                    {"name": "gamma", "min": 0.1, "max": 3.0, "step": 0.02, "default": 1},
                    {"name": "out_black", "min": 0, "max": 1, "step": 0.01, "default": 0},
                    {"name": "out_white", "min": 0, "max": 1, "step": 0.01, "default": 1}
                ]},
                {"op": "curves", "label": "Curves", "params": [{"name": "points", "type": "points"}]},
                {"op": "vibrance", "label": "Vibrance", "params": [
                    {"name": "vibrance", "min": -100, "max": 100, "step": 1, "default": 0},
                    {"name": "saturation", "min": -100, "max": 100, "step": 1, "default": 0},
                    {"name": "temperature", "min": -100, "max": 100, "step": 1, "default": 0},
                    {"name": "tint", "min": -100, "max": 100, "step": 1, "default": 0},
                    {"name": "use_legacy", "type": "bool", "default": true}
                ]},
                {"op": "hue_saturation", "label": "Hue/Saturation", "params": [
                    {"name": "hue", "min": -180, "max": 180, "step": 1, "default": 0},
                    {"name": "saturation", "min": -100, "max": 100, "step": 1, "default": 0},
                    {"name": "lightness", "min": -100, "max": 100, "step": 1, "default": 0},
                    {"name": "colorize", "type": "bool", "default": false}
                ]},
                {"op": "color_balance", "label": "Color Balance", "params": [{"name": "shadows|midtones|highlights", "min": -100, "max": 100, "step": 1, "type": "vec3"}, {"name": "preserve_luminosity", "type": "bool", "default": true}]},
                {"op": "black_white", "label": "Black & White", "presets": ["default","red","yellow","green","blue","magenta","infrared"]},
                {"op": "photo_filter", "label": "Photo Filter", "presets": ["warming85","warming81","cooling82","cooling80","sepia","deep_yellow","deep_red"], "params": [{"name": "density", "min": 0, "max": 100, "step": 1, "default": 25}]},
                {"op": "channel_mixer", "label": "Channel Mixer", "params": [{"name": "matrix", "type": "3x4 percent"}, {"name": "monochrome", "type": "bool", "default": false}]},
                {"op": "gradient_map", "label": "Gradient Map", "presets": ["bw","sepia","sunset","cyanotype","custom"]},
                {"op": "invert", "label": "Invert"},
                {"op": "posterize", "label": "Posterize", "params": [{"name": "levels", "min": 2, "max": 255, "step": 1, "default": 6}]},
                {"op": "threshold", "label": "Threshold", "params": [{"name": "level", "min": 0, "max": 1, "step": 0.01, "default": 0.5}]}
            ],
            "probes": PROBES.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
        })
    })
}

/// Apply an ordered adjustment stack to the synthetic test photograph.
#[no_mangle]
pub extern "C" fn pc_render(stack_json: *const c_char) -> *mut c_char {
    guard(|| {
        let raw = cstr_to_string(stack_json);
        let v: Json = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => return err(format!("stack JSON: {e}")),
        };
        match render(&v) {
            Ok(out) => out,
            Err(e) => err(e),
        }
    })
}

#[no_mangle]
pub extern "C" fn pc_free_string(s: *mut c_char) {
    if !s.is_null() {
        unsafe {
            let _ = CString::from_raw(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(f: impl FnOnce() -> *mut c_char) -> Json {
        let p = f();
        let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        unsafe { pc_free_string(p) };
        serde_json::from_str(&s).unwrap()
    }

    fn render_json(v: &str) -> Json {
        let c = CString::new(v).unwrap();
        call(|| pc_render(c.as_ptr()))
    }

    #[test]
    fn identity_and_invert() {
        let empty = render_json(r#"{"ops":[]}"#);
        assert_eq!(empty["ok"], true, "{empty}");
        let bstats = &empty["stats"]["before"];
        let astats = &empty["stats"]["after"];
        assert_eq!(bstats["luma_mean"], astats["luma_mean"]);
        assert_eq!(empty["before"].as_array().unwrap().len(), PW * PH);
        let inv = render_json(r#"[{"op":"invert"}]"#);
        assert_eq!(inv["ok"], true, "{inv}");
        // inverted mean ~ 1 - original mean per channel
        for ch in 0..3 {
            let m0 = astats["mean"][ch].as_f64().unwrap();
            let m1 = inv["stats"]["after"]["mean"][ch].as_f64().unwrap();
            assert!((m0 + m1 - 1.0).abs() < 0.02, "ch{ch}: {m0} vs {m1}");
        }
        // probes through adjust_color: black <-> white
        let probe_black = inv["probes"].as_array().unwrap().iter().find(|p| p["name"] == "black").unwrap();
        assert_eq!(probe_black["after"], "#ffffff");
    }

    #[test]
    fn stack_changes_pixels_like_engine_does() {
        let stack = r#"{"ops":[
            {"op":"exposure","exposure":0.5,"offset":0,"gamma":1},
            {"op":"brightness_contrast","brightness":20,"contrast":15,"legacy":false},
            {"op":"vibrance","vibrance":30,"saturation":10,"temperature":0,"tint":0,"use_legacy":true},
            {"op":"hue_saturation","hue":10,"saturation":15,"lightness":0},
            {"op":"photo_filter","preset":"warming85","density":25},
            {"op":"levels","in_black":0.03,"in_white":0.95,"gamma":1.1,"out_black":0.01,"out_white":0.99},
            {"op":"curves","points":[[0,0],[0.5,0.55],[1,1]]},
            {"op":"posterize","levels":8},
            {"op":"gradient_map","preset":"sunset","reverse":false}
        ]}"#;
        let v = render_json(stack);
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["ops"].as_array().unwrap().len(), 9);
        assert_eq!(v["ops"][0]["label"], "Exposure");
        assert_eq!(v["ops"][1]["label"], "Brightness/Contrast");
        assert_eq!(v["ops"][6]["label"], "Curves");
        assert_eq!(v["ops"][8]["label"], "Gradient Map");
        // the stack is not the identity: the preview grids differ
        assert_ne!(v["before"].to_string(), v["after"].to_string());
        assert_eq!(v["stats"]["after"]["hist"].as_array().unwrap().len(), 16);
        // posterize(8) + gradient map leaves a small number of luma levels in the histogram
        let nonzero = v["stats"]["after"]["hist"].as_array().unwrap().iter().filter(|x| x.as_u64().unwrap() > 0).count();
        assert!(nonzero >= 2, "hist bins: {nonzero}");
        // posterize alone collapses the histogram to a handful of luma levels
        let post = render_json(r#"[{"op":"posterize","levels":6}]"#);
        let pn = post["stats"]["after"]["hist"].as_array().unwrap().iter().filter(|x| x.as_u64().unwrap() > 0).count();
        assert!(pn <= 12, "posterize hist bins: {pn}");
    }

    #[test]
    fn modern_vibrance_and_channel_mixer() {
        let v = render_json(r#"[{"op":"vibrance","vibrance":40,"saturation":0,"temperature":0,"tint":0,"use_legacy":false}]"#);
        assert_eq!(v["ok"], true, "{v}");
        assert_ne!(v["stats"]["before"]["saturation"], v["stats"]["after"]["saturation"]);
        let mixed = render_json(r#"[{"op":"channel_mixer","matrix":[[100,0,0,0],[0,100,0,0],[0,0,100,0]],"monochrome":false}]"#);
        assert_eq!(mixed["stats"]["before"]["luma_mean"], mixed["stats"]["after"]["luma_mean"]);
        let mono = render_json(r#"[{"op":"channel_mixer","matrix":[[40,40,20,0],[40,40,20,0],[40,40,20,0]],"monochrome":true}]"#);
        assert_eq!(mono["ok"], true, "{mono}");
        // monochrome mixer equalises channels on the mid grey probe
        let p = mono["probes"].as_array().unwrap().iter().find(|p| p["name"] == "skin").unwrap();
        let rgb = p["after_rgb"].as_array().unwrap();
        assert!(rgb.iter().all(|x| (x.as_f64().unwrap() - rgb[0].as_f64().unwrap()).abs() < 1e-3));
    }

    #[test]
    fn bad_inputs_are_rejected() {
        assert_eq!(render_json(r#"[{"op":"nope"}]"#)["ok"], false);
        assert_eq!(render_json(r#"[{"op":"posterize","levels":1}]"#)["ok"], false);
        assert_eq!(render_json(r#"[{"op":"levels","in_black":0.8,"in_white":0.2}]"#)["ok"], false);
        assert_eq!(render_json(r#"[{"op":"curves","points":[[0.2,0.2]]}]"#)["ok"], false);
        assert_eq!(render_json(r#"{"ops":"x"}"#)["ok"], false);
        assert_eq!(render_json("not json")["ok"], false);
        let many: Vec<&str> = vec![r#"{"op":"invert"}"#; 25];
        let s = format!("[{}]", many.join(","));
        assert_eq!(render_json(&s)["ok"], false);
    }
}
