//! C ABI bridge from the OpenHarmony NAPI module to upstream FilmCraft crates
//! (storytold/filmcraft v0.21.1): `filmcraft-color` (sRGB / transfer linearisation, Rec.709
//! YCbCr matrix, luma normalisation) and `filmcraft-geom` (Vec2 / Rect / Affine timeline layout).
//!
//! `fc_timeline` edits a clip list (trim / split / transition / ripple delete) and lays clips
//! out with `filmcraft_geom::Rect`, `fc_grade` grades a procedural frame through
//! `filmcraft_color::{srgb_to_linear, rgb_to_ycbcr, ycbcr_to_rgb, linear_to_srgb}`.
//!
//! All returned strings are heap C strings released with `fc_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

use serde_json::{json, Value as Json};

use filmcraft_color::{linear_to_srgb, rgb_to_ycbcr, srgb_to_linear, ycbcr_to_rgb, Matrix, Transfer};
use filmcraft_geom::{Affine, Rect, Vec2};

pub const UPSTREAM_TAG: &str = "v0.21.1";
pub const UPSTREAM_COMMIT: &str = "filmcraft-v0.21.1";

const CRATES: &[&str] = &["filmcraft-color", "filmcraft-geom"];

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

// ---------------------------------------------------------------- timecode

fn timecode(sec: f64, fps: f64) -> String {
    let fps = if fps > 0.0 { fps } else { 30.0 };
    let total_frames = (sec.max(0.0) * fps).round() as i64;
    let f = total_frames % fps.round() as i64;
    let total_secs = total_frames / fps.round() as i64;
    let s = total_secs % 60;
    let m = (total_secs / 60) % 60;
    let h = total_secs / 3600;
    format!("{:02}:{:02}:{:02}:{:02}", h, m, s, f)
}

#[derive(Clone)]
struct Clip {
    name: String,
    start: f64,
    dur: f64,
    transition: f64,
}

impl Clip {
    fn end(&self) -> f64 {
        self.start + self.dur
    }
    fn to_json(&self) -> Json {
        json!({"name": self.name, "start": r3(self.start), "dur": r3(self.dur), "transition": r3(self.transition)})
    }
}

fn parse_clips(v: &Json) -> Vec<Clip> {
    let mut out = Vec::new();
    if let Some(arr) = v.get("clips").and_then(|c| c.as_array()) {
        for (i, c) in arr.iter().enumerate() {
            let name = c.get("name").and_then(|x| x.as_str()).unwrap_or("clip").to_string();
            let start = c.get("start").and_then(|x| x.as_f64()).unwrap_or(0.0).max(0.0);
            let dur = c.get("dur").and_then(|x| x.as_f64()).unwrap_or(1.0).max(0.05);
            let transition = c.get("transition").and_then(|x| x.as_f64()).unwrap_or(0.0).max(0.0);
            out.push(Clip { name: if name.is_empty() { format!("clip{}", i + 1) } else { name }, start, dur, transition });
        }
    }
    if out.is_empty() {
        out = vec![
            Clip { name: "A-roll".into(), start: 0.0, dur: 4.0, transition: 0.5 },
            Clip { name: "B-roll".into(), start: 4.6, dur: 3.2, transition: 0.0 },
        ];
    }
    out
}

fn timeline(args: &Json) -> Json {
    let fps = arg_f(args, "fps", 30.0).clamp(1.0, 120.0);
    let op = arg_s(args, "op", "");
    let index = arg_f(args, "index", 0.0) as usize;
    let mut clips = parse_clips(args);

    let mut message = String::from("idle");
    match op.as_str() {
        "trim" => {
            if index < clips.len() {
                let in_sec = arg_f(args, "in", 0.0).max(0.0);
                let out_sec = arg_f(args, "out", clips[index].dur).max(in_sec + 0.05);
                let c = &mut clips[index];
                c.start += in_sec;
                c.dur = (out_sec - in_sec).max(0.05);
                message = format!("trimmed {} to {:.2}s..{:.2}s", c.name, in_sec, out_sec);
            }
        }
        "split" => {
            if index < clips.len() {
                let at = arg_f(args, "at", clips[index].start + clips[index].dur / 2.0);
                let c = clips[index].clone();
                let at = at.clamp(c.start + 0.05, c.end() - 0.05);
                let left = Clip { name: format!("{}·1", c.name), start: c.start, dur: at - c.start, transition: 0.0 };
                let right = Clip { name: format!("{}·2", c.name), start: at, dur: c.end() - at, transition: c.transition };
                clips[index] = left;
                clips.insert(index + 1, right);
                message = format!("split {} at {}", c.name, timecode(at, fps));
            }
        }
        "transition" => {
            if index < clips.len() {
                let t = arg_f(args, "value", 0.5).clamp(0.0, clips[index].dur);
                clips[index].transition = t;
                message = format!("transition on {} set to {:.2}s", clips[index].name, t);
            }
        }
        "ripple" => {
            if index < clips.len() {
                let removed = clips.remove(index);
                let gap = removed.dur;
                for c in clips.iter_mut().skip(index) {
                    c.start = (c.start - gap).max(0.0);
                }
                message = format!("ripple-deleted {} ({:.2}s)", removed.name, gap);
            }
        }
        "append" => {
            let name = arg_s(args, "name", "clip");
            let dur = arg_f(args, "value", 2.0).clamp(0.1, 600.0);
            let start = clips.iter().map(|c| c.end()).fold(0.0, f64::max);
            clips.push(Clip { name, start, dur, transition: 0.0 });
            message = "appended clip".into();
        }
        _ => {}
    }

    // lay the clips out on a track using filmcraft_geom::Rect + Affine
    let total = clips.iter().map(|c| c.end()).fold(0.05, f64::max);
    let playhead = arg_f(args, "playhead", 0.0).clamp(0.0, total);
    let track = Rect::new(0.0, 0.0, 1.0, 1.0);
    let scale = Affine::scale(1.0 / total, 1.0);
    let playhead_pt = Affine::translate(playhead, 0.0).apply(Vec2::new(0.0, 0.0));

    let mut out_clips = Vec::new();
    let mut overlaps = 0;
    for (i, c) in clips.iter().enumerate() {
        let r = scale.bounds(&Rect::new(c.start, 0.0, c.dur, 1.0));
        let visible = r.intersect(&track).is_some();
        let selected = i == index;
        if c.start < playhead && playhead < c.end() {
            overlaps += 1;
        }
        out_clips.push(json!({
            "index": i,
            "name": c.name,
            "start": r3(c.start),
            "dur": r3(c.dur),
            "end": r3(c.end()),
            "transition": r3(c.transition),
            "tc_in": timecode(c.start, fps),
            "tc_out": timecode(c.end(), fps),
            "rect": {"x": r3(r.x), "y": r3(r.y), "w": r3(r.w), "h": r3(r.h)},
            "visible": visible,
            "selected": selected,
            "under_playhead": c.start <= playhead && playhead <= c.end(),
        }));
    }

    json!({
        "ok": true,
        "op": op,
        "message": message,
        "fps": fps,
        "total": r3(total),
        "total_tc": timecode(total, fps),
        "playhead": r3(playhead),
        "playhead_tc": timecode(playhead, fps),
        "playhead_frame": (playhead * fps).round() as i64,
        "playhead_x": r3(playhead_pt.x),
        "clips": out_clips,
        "clips_state": clips.iter().map(|c| c.to_json()).collect::<Vec<_>>(),
        "tracks": {"hits": overlaps, "track_w": r3(track.w), "track_h": r3(track.h)},
        "via": ["filmcraft_geom::Rect", "filmcraft_geom::Affine", "filmcraft_geom::Vec2"]
    })
}

// ---------------------------------------------------------------- grading

const PW: usize = 48;
const PH: usize = 27;

fn scene(x: usize, y: usize) -> [f64; 3] {
    let u = x as f64 / (PW - 1) as f64;
    let v = y as f64 / (PH - 1) as f64;
    // sky gradient, warm sun disc, grey ramp at the bottom, three colour bars on the right
    if y > PH - 5 {
        let g = (x as f64 / (PW - 1) as f64) * 0.9 + 0.05;
        return [g, g, g];
    }
    if x > PW - 10 && y < PH - 6 {
        let bar = (x - (PW - 10)) / 3;
        return match bar {
            0 => [0.85, 0.12, 0.12],
            1 => [0.12, 0.75, 0.25],
            _ => [0.15, 0.25, 0.9],
        };
    }
    let dx = u - 0.32;
    let dy = v - 0.34;
    let d = (dx * dx + dy * dy).sqrt();
    let sky = [0.25 + 0.55 * v, 0.42 + 0.4 * v, 0.85 - 0.25 * v];
    if d < 0.09 {
        [1.0, 0.92, 0.55]
    } else {
        sky
    }
}

fn grade(args: &Json) -> Json {
    let exposure = arg_f(args, "exposure", 0.0).clamp(-3.0, 3.0);
    let contrast = arg_f(args, "contrast", 1.0).clamp(0.2, 2.5);
    let saturation = arg_f(args, "saturation", 1.0).clamp(0.0, 2.5);
    let temperature = arg_f(args, "temperature", 0.0).clamp(-1.0, 1.0);
    let tint = arg_f(args, "tint", 0.0).clamp(-1.0, 1.0);
    let lift = arg_f(args, "lift", 0.0).clamp(-0.5, 0.5);
    let clip_name = arg_s(args, "clip", "A-roll");

    let gain = 2f64.powf(exposure);
    let tr = 1.0 + 0.25 * temperature;
    let tb = 1.0 - 0.25 * temperature;
    let tg = 1.0 + 0.18 * tint;

    let mut cells: Vec<String> = Vec::with_capacity(PW * PH);
    let mut hist = vec![0f64; 16];
    let mut sum = [0f64; 3];
    let mut luma_sum = 0.0;
    let mut clipped = 0usize;

    for y in 0..PH {
        for x in 0..PW {
            let s = scene(x, y);
            // filmcraft-color: decode sRGB to linear
            let mut lin = [srgb_to_linear(s[0] as f32) as f64, srgb_to_linear(s[1] as f32) as f64, srgb_to_linear(s[2] as f32) as f64];
            for c in lin.iter_mut() {
                *c = (*c * gain * 1.0).max(0.0);
            }
            lin[0] *= tr;
            lin[1] *= tg;
            lin[2] *= tb;
            // filmcraft-color: linear -> gamma (Rec.709 transfer)
            let mut g = [
                linear_to_srgb(lin[0].min(4.0) as f32) as f64,
                linear_to_srgb(lin[1].min(4.0) as f32) as f64,
                linear_to_srgb(lin[2].min(4.0) as f32) as f64,
            ];
            for c in g.iter_mut() {
                *c = ((*c - 0.5) * contrast + 0.5 + lift).clamp(0.0, 1.0);
            }
            // filmcraft-color: Rec.709 YCbCr round trip for saturation
            let [y0, cb, cr] = rgb_to_ycbcr(g[0] as f32, g[1] as f32, g[2] as f32, Matrix::Bt709);
            let y0 = y0 as f64;
            let (cb, cr) = (cb as f64 * saturation, cr as f64 * saturation);
            let rgb = ycbcr_to_rgb(y0 as f32, cb as f32, cr as f32, Matrix::Bt709);
            let g = [
                (rgb[0] as f64).clamp(0.0, 1.0),
                (rgb[1] as f64).clamp(0.0, 1.0),
                (rgb[2] as f64).clamp(0.0, 1.0),
            ];
            if g[0] <= 0.001 || g[0] >= 0.999 || g[1] <= 0.001 || g[1] >= 0.999 || g[2] <= 0.001 || g[2] >= 0.999 {
                clipped += 1;
            }
            for i in 0..3 {
                sum[i] += g[i];
            }
            let luma = 0.2126 * g[0] + 0.7152 * g[1] + 0.0722 * g[2];
            luma_sum += luma;
            hist[((luma * 15.0).round() as usize).min(15)] += 1.0;
            cells.push(format!(
                "#{:02x}{:02x}{:02x}",
                (g[0] * 255.0).round() as u8,
                (g[1] * 255.0).round() as u8,
                (g[2] * 255.0).round() as u8
            ));
        }
    }
    let n = (PW * PH) as f64;
    json!({
        "ok": true,
        "tag": UPSTREAM_TAG,
        "clip": clip_name,
        "width": PW,
        "height": PH,
        "cells": cells,
        "hist": hist,
        "stats": {
            "mean": [r3(sum[0] / n), r3(sum[1] / n), r3(sum[2] / n)],
            "luma_mean": r3(luma_sum / n),
            "clipped_pct": r3(clipped as f64 / n * 100.0),
        },
        "params": {"exposure": exposure, "contrast": contrast, "saturation": saturation,
                   "temperature": temperature, "tint": tint, "lift": lift},
        "transfer_srgb_half": r3(linear_to_srgb(0.5) as f64),
        "transfer_rec709_half": r3(filmcraft_color::from_linear(0.5, Transfer::Rec709) as f64),
        "via": ["filmcraft_color::srgb_to_linear", "filmcraft_color::rgb_to_ycbcr", "filmcraft_color::ycbcr_to_rgb", "filmcraft_color::linear_to_srgb"]
    })
}

#[no_mangle]
pub extern "C" fn fc_version() -> *mut c_char {
    to_c(
        json!({
            "ok": true,
            "bridge": "filmcraft-ohos-bridge",
            "version": env!("CARGO_PKG_VERSION"),
            "upstream_tag": UPSTREAM_TAG,
            "upstream_commit": UPSTREAM_COMMIT,
            "crates": CRATES,
            "core": "filmcraft-color + filmcraft-geom"
        })
        .to_string(),
    )
}

#[no_mangle]
pub extern "C" fn fc_catalog() -> *mut c_char {
    to_c(
        json!({
            "ok": true,
            "clips": ["A-roll", "B-roll", "title", "b-roll 2", "sfx"],
            "fps": [24, 25, 30, 50, 60],
            "ops": ["trim", "split", "transition", "ripple", "append"],
            "grading": {
                "exposure": [-2.0, 2.0, 0.05, 0.0],
                "contrast": [0.4, 2.0, 0.05, 1.0],
                "saturation": [0.0, 2.0, 0.05, 1.0],
                "temperature": [-1.0, 1.0, 0.05, 0.0],
                "tint": [-1.0, 1.0, 0.05, 0.0],
                "lift": [-0.3, 0.3, 0.01, 0.0]
            }
        })
        .to_string(),
    )
}

#[no_mangle]
pub extern "C" fn fc_timeline(args_json: *const c_char) -> *mut c_char {
    let text = cstr_to_string(args_json);
    let out = catch_unwind(AssertUnwindSafe(|| {
        let v: Json = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
        timeline(&v)
    }))
    .unwrap_or_else(|_| json!({"ok": false, "error": "panic in timeline bridge"}));
    to_c(out.to_string())
}

#[no_mangle]
pub extern "C" fn fc_grade(args_json: *const c_char) -> *mut c_char {
    let text = cstr_to_string(args_json);
    let out = catch_unwind(AssertUnwindSafe(|| {
        let v: Json = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
        grade(&v)
    }))
    .unwrap_or_else(|_| json!({"ok": false, "error": "panic in grade bridge"}));
    to_c(out.to_string())
}

#[no_mangle]
pub extern "C" fn fc_free_string(s: *mut c_char) {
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
    fn timecode_formats_frames() {
        assert_eq!(timecode(1.5, 30.0), "00:00:01:15");
        assert_eq!(timecode(3661.0, 25.0), "01:01:01:00");
    }

    #[test]
    fn split_creates_two_clips() {
        let r = timeline(&json!({"clips": [{"name": "a", "start": 0.0, "dur": 4.0}], "op": "split", "index": 0, "at": 1.5, "fps": 30}));
        assert_eq!(r["clips"].as_array().unwrap().len(), 2);
        assert_eq!(r["clips"][0]["dur"].as_f64().unwrap(), 1.5);
        assert_eq!(r["clips"][1]["start"].as_f64().unwrap(), 1.5);
    }

    #[test]
    fn trim_moves_in_point() {
        let r = timeline(&json!({"clips": [{"name": "a", "start": 0.0, "dur": 4.0}], "op": "trim", "index": 0, "in": 1.0, "out": 3.0}));
        assert_eq!(r["clips"][0]["start"].as_f64().unwrap(), 1.0);
        assert_eq!(r["clips"][0]["dur"].as_f64().unwrap(), 2.0);
    }

    #[test]
    fn grade_returns_grid_and_uses_bt709() {
        let r = grade(&json!({"exposure": 0.5, "saturation": 1.2}));
        assert_eq!(r["cells"].as_array().unwrap().len(), PW * PH);
        assert!(r["stats"]["luma_mean"].as_f64().unwrap() > 0.0);
        assert!((r["transfer_srgb_half"].as_f64().unwrap() - 0.735).abs() < 0.01);
    }
}
