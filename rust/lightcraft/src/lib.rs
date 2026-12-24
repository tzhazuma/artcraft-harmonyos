//! C ABI bridge from the OpenHarmony NAPI module to the vendored upstream `lightcraft-film`
//! crate (upstream storytold/lightcraft v0.23.0): film-negative conversion — film base and
//! levels in density space, measured scan analysis (`measure`), film-stock presets, colour
//! models (`Look`), tone profiles (`Tone`), white balance, toning.
//!
//! The bridge synthesises a colour-negative test chart from published film characteristics
//! (the same model the crate's own tests use: `film::transmittance_at`), measures it once with
//! the upstream `measure`, converts every scan pixel through `Converter::convert` and returns
//! the positive preview, histograms and the error against the ground-truth scene.
//!
//! Every string returned across the ABI is a heap C string owned by the caller and released
//! with `lc_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

use lightcraft_film::color::{self, Encoding};
use lightcraft_film::{
    Analysis, Converter, Look, MeasureOptions, Params, Preset, Sliders, Tone, WbPreset, DISPLAY_STOPS, PRESETS,
};
use serde::Deserialize;
use serde_json::{json, Value as Json};

pub const UPSTREAM_TAG: &str = "v0.23.0";
pub const UPSTREAM_COMMIT: &str = "4ddea79fae78d10b3d2b86ac108a26fa9ed01581";

const CRATES: &[&str] = &["lightcraft-film"];

const W: usize = 72;
const H: usize = 48;
const PW: usize = 36;
const PH: usize = 24;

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
        .unwrap_or_else(|_| json!({"ok": false, "error": "panic inside LightCraft film core"}));
    to_c(result.to_string())
}

fn err(msg: impl Into<String>) -> Json {
    json!({"ok": false, "error": msg.into()})
}

fn r3(v: f32) -> f64 {
    ((v as f64) * 1000.0).round() / 1000.0
}

fn r2(v: f32) -> f64 {
    ((v as f64) * 100.0).round() / 100.0
}

fn rgb3(v: [f32; 3]) -> Json {
    json!([r3(v[0]), r3(v[1]), r3(v[2])])
}

fn hex(c: [f32; 3]) -> String {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    format!("#{:02x}{:02x}{:02x}", ch(c[0]), ch(c[1]), ch(c[2]))
}

/// The synthetic colour-negative scan: per pixel the linear transmittance (what `measure`
/// reads) and the sRGB-encoded scan a converter takes, plus the ground-truth positive scene.
struct Scan {
    linear: Vec<[f32; 3]>,
    srgb: Vec<[f32; 3]>,
    scene: Vec<[f32; 3]>,
}

/// Build the negative: a 10% unexposed film-base border around a chart with an exposure ramp
/// down the left half and colour patches + a grey ramp on the right, all recorded through the
/// `Standard` preset film's base and layer gammas (`film::transmittance_at`).
fn synth_scan() -> Scan {
    let film = Preset::default_preset();
    let base = film.base_linear();
    let gamma = film.scan_gamma();
    let border = 5usize;
    let patches: [[f32; 3]; 6] = [
        [0.62, 0.14, 0.10], // red
        [0.80, 0.45, 0.25], // skin / orange
        [0.85, 0.78, 0.12], // yellow
        [0.16, 0.48, 0.18], // green
        [0.12, 0.46, 0.50], // cyan
        [0.14, 0.18, 0.62], // blue
    ];
    let mut s = Scan { linear: Vec::with_capacity(W * H), srgb: Vec::with_capacity(W * H), scene: Vec::with_capacity(W * H) };
    for y in 0..H {
        for x in 0..W {
            let in_border = x < border || y < border || x >= W - border || y >= H - border;
            // scene linear colour and exposure (stops above the base exposure)
            let (colour, stops) = if in_border {
                ([0.0f32; 3], 0.0f32)
            } else {
                let (lx, ly) = ((x - border) as f32 / (W - 2 * border) as f32, (y - border) as f32 / (H - 2 * border) as f32);
                if lx < 0.42 {
                    // exposure ramp: near-black at the bottom to ~6 stops at the top, neutral
                    ([1.0, 1.0, 1.0], ly * 6.0)
                } else {
                    let gx = ((lx - 0.42) / 0.58).clamp(0.0, 0.999);
                    let col = (gx * 6.0) as usize;
                    if ly < 0.68 {
                        // three rows of colour patches, each at a different exposure
                        let row = (ly / 0.34).floor() as usize;
                        let ev = [2.6f32, 3.6, 1.6][row.min(2)];
                        (patches[col.min(5)], ev)
                    } else {
                        // grey ramp
                        let v = 0.04 + (col as f32 / 5.0) * 0.9;
                        ([v, v, v], 3.2)
                    }
                }
            };
            let e_lin = 2.0f32.powf(stops);
            let mut t_lin = [0.0f32; 3];
            let mut scene = [0.0f32; 3];
            for ch in 0..3 {
                let e = (e_lin * colour[ch]).max(1.0);
                t_lin[ch] = lightcraft_film::film::transmittance_at(e, base[ch], gamma[ch]);
                scene[ch] = colour[ch] * (e_lin / 4.0); // ground truth at the mid-key
            }
            let scan = [color::srgb_encode(t_lin[0]), color::srgb_encode(t_lin[1]), color::srgb_encode(t_lin[2])];
            let scene_srgb = [color::srgb_encode(scene[0].min(1.0)), color::srgb_encode(scene[1].min(1.0)), color::srgb_encode(scene[2].min(1.0))];
            s.linear.push(t_lin);
            s.srgb.push(scan);
            s.scene.push(scene_srgb);
        }
    }
    s
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RenderArgs {
    preset: Option<String>,
    exposure: f32,
    brightness: f32,
    contrast: f32,
    temp: f32,
    tint: f32,
    saturation: f32,
    tone: Option<String>,
    look: Option<String>,
    wb: Option<String>,
    monochrome: Option<bool>,
    fade: Option<f32>,
    glow: Option<f32>,
    soft_highs: Option<f32>,
    soft_lows: Option<f32>,
    lights: Option<f32>,
    darks: Option<f32>,
    whites: Option<f32>,
    blacks: Option<f32>,
    range: Option<f32>,
    presat: Option<f32>,
    neutral: Option<bool>,
    source: Option<String>,
    border: Option<f32>,
    balance: Option<[f32; 3]>,
}

fn preset_json(p: &Preset) -> Json {
    json!({
        "name": p.name,
        "tone": p.tone.name(),
        "look": p.look.name(),
        "presat": r2(p.presat),
        "contrast": r2(p.contrast),
        "temp": r2(p.temp),
        "tint": r2(p.tint),
        "saturation": r2(p.saturation),
        "monochrome": p.monochrome,
        "gamma": [r3(p.gamma[0]), r3(p.gamma[1]), r3(p.gamma[2])],
        "base": [r3(p.base[0]), r3(p.base[1]), r3(p.base[2])],
    })
}

fn downsample(px: &[[f32; 3]]) -> Vec<String> {
    let fx = W / PW;
    let fy = H / PH;
    let mut out = Vec::with_capacity(PW * PH);
    for py in 0..PH {
        for px_x in 0..PW {
            let mut acc = [0.0f32; 3];
            for dy in 0..fy {
                for dx in 0..fx {
                    let p = px[(py * fy + dy) * W + px_x * fx + dx];
                    for ch in 0..3 {
                        acc[ch] += p[ch];
                    }
                }
            }
            let n = (fx * fy) as f32;
            out.push(hex([acc[0] / n, acc[1] / n, acc[2] / n]));
        }
    }
    out
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn render(args: &RenderArgs) -> Result<Json, String> {
    let preset = match &args.preset {
        Some(name) if !name.trim().is_empty() => Preset::parse(name).ok_or_else(|| format!("unknown preset: {name}"))?,
        _ => Preset::default_preset(),
    };
    let sliders = Sliders {
        exposure: args.exposure,
        brightness: args.brightness,
        contrast: args.contrast,
        temp: args.temp,
        tint: args.tint,
        saturation: args.saturation,
    };
    let mut params: Params = preset.params(&sliders);
    if let Some(t) = &args.tone {
        params.tone = Tone::parse(t).ok_or_else(|| format!("unknown tone profile: {t}"))?;
    }
    if let Some(l) = &args.look {
        params.look = Look::parse(l).ok_or_else(|| format!("unknown look: {l}"))?;
    }
    if let Some(w) = &args.wb {
        params.wb = WbPreset::parse(w).ok_or_else(|| format!("unknown white balance preset: {w}"))?;
    }
    if let Some(m) = args.monochrome {
        params.monochrome = m;
    }
    if let Some(v) = args.fade {
        params.fade = v;
    }
    if let Some(v) = args.glow {
        params.glow = v;
    }
    if let Some(v) = args.soft_highs {
        params.soft_highs = v;
    }
    if let Some(v) = args.soft_lows {
        params.soft_lows = v;
    }
    if let Some(v) = args.lights {
        params.lights = v;
    }
    if let Some(v) = args.darks {
        params.darks = v;
    }
    if let Some(v) = args.whites {
        params.whites = v;
    }
    if let Some(v) = args.blacks {
        params.blacks = v;
    }
    if let Some(v) = args.range {
        params.range = v.clamp(1.0, 10.0);
    }
    if let Some(v) = args.presat {
        params.presat = v.clamp(1.0, 5.0);
    }
    if let Some(b) = args.balance {
        params.balance = [b[0].clamp(0.4, 2.5), b[1].clamp(0.4, 2.5), b[2].clamp(0.4, 2.5)];
    }

    let scan = synth_scan();
    let source = args.source.as_deref().unwrap_or("measured");
    let border = args.border.unwrap_or(0.10).clamp(0.0, 0.45);
    let neutral = args.neutral.unwrap_or(true);
    let opts = MeasureOptions { border, neutral, ..MeasureOptions::default() };
    let measurement = lightcraft_film::measure::measure(&scan.linear, W, H, &opts);

    let (analysis, src_label): (Analysis, &str) = if source == "base" {
        (Analysis::from_base(preset.base_linear(), preset.scan_gamma()), "base")
    } else {
        match &measurement {
            Ok(m) => match m.analysis(None) {
                Some(a) => (a, "measured"),
                None => (Analysis::from_base(preset.base_linear(), preset.scan_gamma()), "base"),
            },
            Err(_) => (Analysis::from_base(preset.base_linear(), preset.scan_gamma()), "base"),
        }
    };
    let conv = Converter::new(&analysis, &params, Encoding::Srgb, None);
    let mut after: Vec<[f32; 3]> = Vec::with_capacity(W * H);
    let mut mean = [0.0f64; 3];
    let mut luma_mean = 0.0f64;
    let mut clip_black = 0usize;
    let mut clip_white = 0usize;
    let mut err_sum = 0.0f64;
    let mut bias = [0.0f64; 3];
    let mut err_n = 0usize;
    let border_px = 5usize;
    let mut before_mean = [0.0f64; 3];
    for (i, neg) in scan.srgb.iter().enumerate() {
        let out = conv.convert(*neg);
        let c = [out[0].clamp(0.0, 1.0), out[1].clamp(0.0, 1.0), out[2].clamp(0.0, 1.0)];
        after.push(c);
        for ch in 0..3 {
            mean[ch] += c[ch] as f64;
            before_mean[ch] += scan.srgb[i][ch] as f64;
        }
        let y = luma(c);
        luma_mean += y as f64;
        if y < 0.004 {
            clip_black += 1;
        }
        if y > 0.996 {
            clip_white += 1;
        }
        let (x, yy) = (i % W, i / W);
        if x >= border_px && yy >= border_px && x < W - border_px && yy < H - border_px {
            for ch in 0..3 {
                let d = c[ch] - scan.scene[i][ch];
                err_sum += d.abs() as f64;
                bias[ch] += d as f64;
            }
            err_n += 1;
        }
    }
    let n = (W * H) as f64;
    for ch in 0..3 {
        mean[ch] /= n;
        before_mean[ch] /= n;
    }
    luma_mean /= n;
    let mut luma_var = 0.0f64;
    let mut hist = [0usize; 16];
    for c in &after {
        let y = luma(*c);
        luma_var += (y as f64 - luma_mean).powi(2);
        let bin = ((y.clamp(0.0, 1.0) * 16.0) as usize).min(15);
        hist[bin] += 1;
    }
    luma_var /= n;
    let (mae, bias_mean) = if err_n > 0 {
        let b = [bias[0] / err_n as f64, bias[1] / err_n as f64, bias[2] / err_n as f64];
        (err_sum / (err_n as f64 * 3.0) * 255.0, b)
    } else {
        (0.0, [0.0; 3])
    };

    let meas_json = match &measurement {
        Ok(m) => json!({
            "ok": true,
            "base": rgb3(m.base), "black": rgb3(m.black), "white": rgb3(m.white), "balance": rgb3(m.balance),
        }),
        Err(e) => json!({"ok": false, "error": e}),
    };

    Ok(json!({
        "ok": true,
        "tag": UPSTREAM_TAG,
        "preset": preset_json(preset),
        "params": {
            "exposure": r2(params.exposure), "brightness": r2(params.brightness), "contrast": r2(params.contrast),
            "temp": r2(params.temp), "tint": r2(params.tint), "saturation": r2(params.saturation),
            "tone": params.tone.name(), "look": params.look.name(), "wb": format!("{:?}", params.wb),
            "monochrome": params.monochrome,
            "fade": r2(params.fade), "glow": r2(params.glow),
            "soft_highs": r2(params.soft_highs), "soft_lows": r2(params.soft_lows),
            "lights": r2(params.lights), "darks": r2(params.darks),
            "whites": r2(params.whites), "blacks": r2(params.blacks),
            "range": r2(params.range), "presat": r2(params.presat),
            "balance": rgb3(params.balance),
        },
        "analysis": {
            "source": src_label,
            "base": rgb3(analysis.base), "black": rgb3(analysis.black), "white": rgb3(analysis.white),
        },
        "measurement": {"border": r2(border), "neutral": neutral, "result": meas_json},
        "width": W, "height": H, "preview_w": PW, "preview_h": PH,
        "before": downsample(&scan.srgb),
        "after": downsample(&after),
        "stats": {
            "before_mean": [r3(before_mean[0] as f32), r3(before_mean[1] as f32), r3(before_mean[2] as f32)],
            "mean": [r3(mean[0] as f32), r3(mean[1] as f32), r3(mean[2] as f32)],
            "luma_mean": r3(luma_mean as f32),
            "luma_std": r3(luma_var.sqrt() as f32),
            "clip_black": r3(clip_black as f32 / n as f32),
            "clip_white": r3(clip_white as f32 / n as f32),
            "hist": hist.to_vec(),
            "error_vs_scene_255": r2(mae as f32),
            "bias_255": [r2(bias_mean[0] as f32), r2(bias_mean[1] as f32), r2(bias_mean[2] as f32)],
        },
    }))
}

#[no_mangle]
pub extern "C" fn lc_version() -> *mut c_char {
    guard(|| {
        json!({
            "ok": true,
            "bridge": "lightcraft-ohos-bridge",
            "version": env!("CARGO_PKG_VERSION"),
            "upstream": "storytold/lightcraft",
            "upstream_tag": UPSTREAM_TAG,
            "upstream_commit": UPSTREAM_COMMIT,
            "crates": CRATES,
            "negative_gamma": lightcraft_film::NEGATIVE_GAMMA,
            "range_stops": lightcraft_film::RANGE_STOPS,
            "display_stops": DISPLAY_STOPS,
        })
    })
}

/// Presets, tone profiles, looks, white balance presets and slider ranges.
#[no_mangle]
pub extern "C" fn lc_catalog() -> *mut c_char {
    guard(|| {
        let presets: Vec<Json> = PRESETS.iter().map(preset_json).collect();
        let tones: Vec<&str> = Tone::ALL.iter().map(|(_, n)| *n).collect();
        let looks: Vec<&str> = Look::ALL.iter().map(|(_, n)| *n).collect();
        let wb: Vec<&str> = WbPreset::ALL.iter().map(|(_, n)| *n).collect();
        json!({
            "ok": true,
            "presets": presets,
            "tones": tones,
            "looks": looks,
            "wb": wb,
            "sliders": {
                "exposure": {"min": -3.0, "max": 3.0, "step": 0.05, "unit": "stops"},
                "brightness": {"min": -50.0, "max": 50.0, "step": 1.0},
                "contrast": {"min": -50.0, "max": 50.0, "step": 1.0},
                "temp": {"min": -50.0, "max": 50.0, "step": 1.0},
                "tint": {"min": -50.0, "max": 50.0, "step": 1.0},
                "saturation": {"min": -50.0, "max": 50.0, "step": 1.0},
                "fade": {"min": -100.0, "max": 100.0, "step": 1.0},
                "glow": {"min": -100.0, "max": 100.0, "step": 1.0},
                "range": {"min": 1.0, "max": 10.0, "step": 0.5},
            },
        })
    })
}

/// Convert the synthetic colour-negative with the preset + sliders + overrides in `args_json`.
#[no_mangle]
pub extern "C" fn lc_render(args_json: *const c_char) -> *mut c_char {
    guard(|| {
        let raw = cstr_to_string(args_json);
        let args: RenderArgs = if raw.trim().is_empty() {
            RenderArgs::default()
        } else {
            match serde_json::from_str(&raw) {
                Ok(a) => a,
                Err(e) => return err(format!("arguments JSON: {e}")),
            }
        };
        match render(&args) {
            Ok(v) => v,
            Err(e) => err(e),
        }
    })
}

#[no_mangle]
pub extern "C" fn lc_free_string(s: *mut c_char) {
    if !s.is_null() {
        unsafe {
            let _ = CString::from_raw(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string_of(p: *mut c_char) -> String {
        let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        unsafe { lc_free_string(p) };
        s
    }

    fn call(f: impl FnOnce() -> *mut c_char) -> Json {
        serde_json::from_str(&string_of(f())).unwrap()
    }

    fn render_json(args: &str) -> Json {
        let c = CString::new(args).unwrap();
        call(|| lc_render(c.as_ptr()))
    }

    #[test]
    fn default_standard_conversion_recovers_scene() {
        let v = render_json("{}");
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["preset"]["name"], "Standard");
        assert_eq!(v["analysis"]["source"], "measured");
        assert_eq!(v["measurement"]["result"]["ok"], true);
        assert_eq!(v["after"].as_array().unwrap().len(), PW * PH);
        assert_eq!(v["before"].as_array().unwrap().len(), PW * PH);
        // the positive is a plausible image: moderate contrast, not all clipped
        let std = v["stats"]["luma_std"].as_f64().unwrap();
        assert!(std > 0.05, "flat positive: {std}");
        assert!(v["stats"]["clip_white"].as_f64().unwrap() < 0.35, "{v}");
        // measured scan values are consistent with the synthesised film base
        let base = v["measurement"]["result"]["base"].as_array().unwrap();
        assert!(base[0].as_f64().unwrap() > base[1].as_f64().unwrap());
        assert!(base[1].as_f64().unwrap() > base[2].as_f64().unwrap());
    }

    #[test]
    fn exposure_and_contrast_sliders_change_output() {
        let base = render_json("{}");
        let brighter = render_json(r#"{"exposure":1.0,"brightness":10}"#);
        assert_eq!(brighter["ok"], true, "{brighter}");
        assert!(brighter["stats"]["luma_mean"].as_f64().unwrap() > base["stats"]["luma_mean"].as_f64().unwrap() + 0.05);
        let flat = render_json(r#"{"contrast":-40}"#);
        assert!(flat["stats"]["luma_std"].as_f64().unwrap() < base["stats"]["luma_std"].as_f64().unwrap());
    }

    #[test]
    fn presets_and_advanced_overrides_are_real() {
        let mut mono = None;
        for p in PRESETS.iter() {
            if p.monochrome {
                mono = Some(p.name);
                break;
            }
        }
        let mono = mono.expect("a monochrome preset exists");
        let args = format!(r#"{{"preset":"{}"}}"#, mono);
        let v = render_json(&args);
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["preset"]["monochrome"], true);
        let mean = v["stats"]["mean"].as_array().unwrap();
        assert!((mean[0].as_f64().unwrap() - mean[1].as_f64().unwrap()).abs() < 0.45, "monochrome should be near-grey: {v}");
        let base_src = render_json(r#"{"source":"base","tone":"cinematic","look":"print","fade":20,"glow":15}"#);
        assert_eq!(base_src["ok"], true, "{base_src}");
        assert_eq!(base_src["analysis"]["source"], "base");
        assert_eq!(base_src["params"]["tone"], "cinematic");
        assert_eq!(base_src["params"]["look"], "print");
        let bad = render_json(r#"{"preset":"No Such Stock"}"#);
        assert_eq!(bad["ok"], false);
    }
}
