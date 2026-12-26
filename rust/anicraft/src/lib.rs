//! C ABI bridge from the OpenHarmony NAPI module to upstream AniCraft crates
//! (storytold/anicraft v0.3.0, commit e2e8a68d6791d088553fb295d6820f2eb72015b7):
//! `anicraft-doc` (Document model, timelines, keyframes, tweens, symbols, armature rigs,
//! easing curves and `evaluate` -> DisplayList) and `anicraft-geom` (Affine, Path, flattening).
//!
//! `ac_scene` builds / evaluates a document at a frame through `anicraft_doc::evaluate` and
//! returns the flattened display list (polylines in stage space, fills, strokes) as JSON.
//! `ac_easing` evaluates `Easing::apply` for a preset or a CSS cubic-Bezier curve.
//! All returned strings are heap C strings released with `ac_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use anicraft_doc::{
    evaluate, sample, templates, ColorEffect, Document, Easing, Element, ElementId, ElementKind, GradientStop, Keyframe, Layer, LayerId, Paint, Rgba,
    Shape, Stage, Timeline, Tween,
};
use anicraft_geom::{Affine, Decomposed, Path, Vec2};
use serde_json::{json, Value as Json};

pub mod audio;
pub mod gpu;

pub const UPSTREAM_TAG: &str = "v0.3.0";
pub const UPSTREAM_COMMIT: &str = "e2e8a68d6791d088553fb295d6820f2eb72015b7";

const CRATES: &[&str] = &["anicraft-doc", "anicraft-geom", "anicraft-actions", "anicraft-audio", "anicraft-gpu", "anicraft-render"];

pub(crate) fn to_c(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(c) => c.into_raw(),
        Err(_) => CString::new("{\"ok\":false,\"error\":\"interior NUL\"}")
            .map(CString::into_raw)
            .unwrap_or(std::ptr::null_mut()),
    }
}

pub(crate) fn cstr_to_string(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

fn hex6(c: Rgba) -> String {
    let t = |v: f32| -> u8 { (v.clamp(0.0, 1.0) * 255.0).round() as u8 };
    format!("#{:02x}{:02x}{:02x}", t(c.r), t(c.g), t(c.b))
}

fn r1(v: f32) -> f64 {
    ((v as f64) * 10.0).round() / 10.0
}

pub(crate) fn arg_f(v: &Json, key: &str, def: f64) -> f64 {
    v.get(key).and_then(|x| x.as_f64()).unwrap_or(def)
}

pub(crate) fn arg_s(v: &Json, key: &str, def: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or(def).to_string()
}

fn parse_easing(req: &Json) -> Easing {
    if let Some(arr) = req.get("bezier").and_then(|b| b.as_array()) {
        if arr.len() == 4 {
            let g = |i: usize| arr[i].as_f64().unwrap_or(0.0) as f32;
            return Easing::CubicBezier(g(0), g(1), g(2), g(3));
        }
    }
    let name = arg_s(req, "easing", "QuadInOut");
    Easing::from_name(&name).unwrap_or(Easing::QuadInOut)
}

fn stops_json(stops: &[GradientStop], ct: &anicraft_doc::ColorTransform) -> Json {
    let mut out = Vec::new();
    for s in stops {
        let c = ct.apply(s.color);
        out.push(json!({"o": s.offset.clamp(0.0, 1.0), "c": hex6(c), "a": r1(c.a)}));
    }
    Json::Array(out)
}

fn paint_json(p: &Paint, xf: &Affine, ct: &anicraft_doc::ColorTransform) -> Json {
    match p {
        Paint::Solid(c) => {
            let c = ct.apply(*c);
            json!({"kind": "solid", "color": hex6(c), "alpha": r1(c.a)})
        }
        Paint::Linear { start, end, stops, .. } => {
            let s = xf.apply(*start);
            let e = xf.apply(*end);
            json!({"kind": "linear", "x0": r1(s.x), "y0": r1(s.y), "x1": r1(e.x), "y1": r1(e.y), "stops": stops_json(stops, ct)})
        }
        Paint::Radial { center, radius, stops, .. } => {
            let c = xf.apply(*center);
            let r = (*radius * xf.mean_scale()).abs();
            json!({"kind": "radial", "cx": r1(c.x), "cy": r1(c.y), "r": r1(r.max(0.5)), "stops": stops_json(stops, ct)})
        }
        Paint::Bitmap { .. } => json!({"kind": "solid", "color": "#94a3b8", "alpha": 1.0}),
    }
}

fn scene_json(doc: &Document, doc_name: &str, frame: u32, extra: Json) -> Json {
    let frames = doc.frame_count();
    let f = frame.min(frames.saturating_sub(1));
    let dl = evaluate(doc, f);
    let mut items = Vec::new();
    let mut skipped = 0usize;
    for it in &dl.items {
        if it.guide || it.masks.is_some() || it.image.is_some() {
            skipped += 1;
            continue;
        }
        let mut alpha_mul = 1.0f32;
        if let Some(g) = it.group {
            if let Some(gr) = dl.groups.get(g as usize) {
                alpha_mul = gr.alpha.clamp(0.0, 1.0);
            }
        }
        let polys = it.path.flatten(&it.transform, 0.5);
        let mut pj = Vec::new();
        for pl in &polys {
            if pl.points.len() < 2 {
                continue;
            }
            let mut pts = Vec::with_capacity(pl.points.len() * 2);
            for pt in &pl.points {
                pts.push(r1(pt.x));
                pts.push(r1(pt.y));
            }
            pj.push(json!({"pts": pts, "closed": pl.closed}));
        }
        if pj.is_empty() {
            continue;
        }
        let fill = match &it.fill {
            Some(p) => {
                let mut pj = paint_json(p, &it.transform, &it.color);
                if alpha_mul < 1.0 {
                    if let Some(o) = pj.as_object_mut() {
                        if let Some(a) = o.get("alpha").and_then(|x| x.as_f64()) {
                            o.insert("alpha".into(), json!(r1((a as f32) * alpha_mul)));
                        } else if let Some(arr) = o.get_mut("stops").and_then(|s| s.as_array_mut()) {
                            for s in arr.iter_mut() {
                                if let Some(so) = s.as_object_mut() {
                                    if let Some(a) = so.get("a").and_then(|x| x.as_f64()) {
                                        so.insert("a".into(), json!(r1((a as f32) * alpha_mul)));
                                    }
                                }
                            }
                        }
                    }
                }
                pj
            }
            None => Json::Null,
        };
        let stroke = match &it.stroke {
            Some(st) => {
                let c = it.color.apply(st.color);
                json!({"color": hex6(c), "alpha": r1(c.a * alpha_mul), "width": r1(st.width)})
            }
            None => Json::Null,
        };
        items.push(json!({
            "polys": pj,
            "fill": fill,
            "stroke": stroke,
            "layer": it.layer.0,
            "element": it.element.0,
        }));
    }
    let mut layers = Vec::new();
    let tl: &Timeline = doc.timeline(0);
    for l in &tl.layers {
        let mut keys = Vec::new();
        for k in &l.keyframes {
            keys.push(json!({"start": k.start, "end": k.end(), "label": k.label, "tween": k.tween.is_some()}));
        }
        layers.push(json!({
            "name": l.name,
            "color": hex6(l.color),
            "visible": l.visible,
            "locked": l.locked,
            "keys": keys,
        }));
    }
    let bg = hex6(doc.stage.background);
    let mut out = json!({
        "ok": true,
        "doc": doc_name,
        "frame": f,
        "frame_count": frames,
        "fps": doc.stage.fps,
        "stage": {"w": doc.stage.width, "h": doc.stage.height, "background": bg},
        "left_out": dl.left_out,
        "skipped_items": skipped,
        "items": items,
        "layers": layers,
    });
    if let (Some(o), Some(e)) = (out.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            o.insert(k.clone(), v.clone());
        }
    }
    out
}

/// Builds the editable "bounce" document (one ball layer with user-placed keyframes).
fn build_editable(req: &Json) -> Document {
    let mut d = Document { stage: Stage { width: 960, height: 540, fps: 24.0, background: Rgba::hex(0x141a2a) }, ..Document::default() };
    let ease = parse_easing(req);

    // sky (linear gradient)
    let sky_id = d.alloc_id();
    let sky_shape = Shape::filled(
        Path::rect(0.0, 0.0, 960.0, 540.0),
        Paint::linear(
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 540.0),
            vec![GradientStop { offset: 0.0, color: Rgba::hex(0x1e3a8a) }, GradientStop { offset: 0.6, color: Rgba::hex(0x6d28d9) }, GradientStop { offset: 1.0, color: Rgba::hex(0xfb7185) }],
        ),
    );
    let sky_el = Arc::new(Element { id: ElementId(sky_id), name: "sky".into(), transform: Affine::IDENTITY, color: ColorEffect::default(), kind: ElementKind::Shape(sky_shape) });
    let mut sky = Layer::new(LayerId(d.alloc_id()), "Sky");
    sky.color = Rgba::hex(0x7e57c2);
    sky.keyframes = vec![Arc::new(Keyframe { start: 0, duration: 100000, elements: vec![sky_el], ..Keyframe::new(0, 100000) })];

    // floor
    let floor_id = d.alloc_id();
    let floor_shape = Shape::filled(Path::rect(0.0, 440.0, 960.0, 100.0), Paint::linear(Vec2::new(0.0, 440.0), Vec2::new(0.0, 540.0), vec![GradientStop { offset: 0.0, color: Rgba::hex(0x334155) }, GradientStop { offset: 1.0, color: Rgba::hex(0x0f172a) }]));
    let floor_el = Arc::new(Element { id: ElementId(floor_id), name: "floor".into(), transform: Affine::IDENTITY, color: ColorEffect::default(), kind: ElementKind::Shape(floor_shape) });
    let mut floor = Layer::new(LayerId(d.alloc_id()), "Floor");
    floor.color = Rgba::hex(0x64748b);
    floor.keyframes = vec![Arc::new(Keyframe { start: 0, duration: 100000, elements: vec![floor_el], ..Keyframe::new(0, 100000) })];

    // ball keyframes (all one ElementId so the tween interpolates the transform)
    let mut keys: Vec<(u32, f32, f32, f32, f32, f32)> = Vec::new();
    if let Some(arr) = req.get("keys").and_then(|k| k.as_array()) {
        for k in arr {
            let g = |n: &str, dv: f64| k.get(n).and_then(|x| x.as_f64()).unwrap_or(dv) as f32;
            let frame = k.get("frame").and_then(|x| x.as_f64()).unwrap_or(0.0).max(0.0) as u32;
            keys.push((frame, g("x", 160.0), g("y", 380.0), g("sx", 1.0), g("sy", 1.0), g("rot", 0.0)));
        }
    }
    if keys.is_empty() {
        keys.push((0, 160.0, 380.0, 1.0, 1.0, 0.0));
        keys.push((12, 480.0, 350.0, 1.1, 0.9, 30.0));
        keys.push((24, 800.0, 380.0, 1.0, 1.0, 0.0));
    }
    keys.sort_by_key(|k| k.0);
    // dedupe frames, keeping the last entry for a frame
    let mut uniq: Vec<(u32, f32, f32, f32, f32, f32)> = Vec::new();
    for k in keys {
        if let Some(last) = uniq.last_mut() {
            if last.0 == k.0 {
                *last = k;
                continue;
            }
        }
        uniq.push(k);
    }
    keys = uniq;
    let last_frame = keys.last().map(|k| k.0).unwrap_or(0);
    let radius = arg_f(req, "radius", 42.0) as f32;
    let ball_id = d.alloc_id();
    let elem_id = ElementId(d.alloc_id());
    let ball_shape = Shape::filled(
        Path::ellipse(0.0, 0.0, radius, radius),
        Paint::radial(Vec2::new(-radius * 0.35, -radius * 0.4), radius * 1.5, vec![cp(0.0, 0xfff1c4), cp(0.35, 0xff8a3d), cp(1.0, 0xb3261e)]),
    )
    .with_stroke(Rgba::hex(0x5a1410), 3.0);
    let mut kfs: Vec<Arc<Keyframe>> = Vec::new();
    for (i, (f0, x, y, sx, sy, rot)) in keys.iter().enumerate() {
        let next = keys.get(i + 1).map(|k| k.0).unwrap_or(*f0);
        let dur = if i + 1 < keys.len() { (next - *f0).max(1) } else { 1 };
        let tf = Decomposed { tx: *x, ty: *y, sx: *sx, sy: *sy, rotation: rot.to_radians(), skew: 0.0 }.compose();
        let el = Arc::new(Element { id: elem_id, name: "ball".into(), transform: tf, color: ColorEffect::default(), kind: ElementKind::Shape(ball_shape.clone()) });
        let mut kf = Keyframe::new(*f0, dur);
        kf.elements = vec![el];
        if i + 1 < keys.len() {
            kf.tween = Some(Tween { easing: ease.clone(), ..Tween::default() });
        }
        kfs.push(Arc::new(kf));
    }
    let mut ball = Layer::new(LayerId(ball_id), "Ball");
    ball.color = Rgba::hex(0xff6b4a);
    ball.keyframes = kfs;
    d.timeline_mut(0).layers = vec![Arc::new(ball), Arc::new(floor), Arc::new(sky)];
    let _ = last_frame;
    d
}

fn cp(offset: f32, hex: u32) -> GradientStop {
    GradientStop { offset, color: Rgba::hex(hex) }
}

pub(crate) fn build_doc(req: &Json) -> Result<(Document, String), String> {
    let id = arg_s(req, "doc", "demo");
    match id.as_str() {
        "demo" => Ok((sample::demo(), "demo".into())),
        "arm" => Ok((sample::arm(), "arm".into())),
        "interactive" => Ok((sample::interactive(), "interactive".into())),
        "editable" => Ok((build_editable(req), "editable".into())),
        other => {
            if let Some(tid) = other.strip_prefix("template:") {
                let t = templates::find(tid).ok_or_else(|| format!("unknown template {tid}"))?;
                Ok(((t.build)(), other.to_string()))
            } else {
                Err(format!("unknown doc {other}"))
            }
        }
    }
}

fn version_json() -> Json {
    json!({
        "ok": true,
        "bridge": "anicraft-ohos-bridge",
        "version": env!("CARGO_PKG_VERSION"),
        "upstream_tag": UPSTREAM_TAG,
        "upstream_commit": UPSTREAM_COMMIT,
        "crates": CRATES,
        "core": "anicraft_doc::evaluate -> DisplayList; anicraft_geom::Path::flatten; anicraft_doc::easing::Easing::apply",
        "gpu": "anicraft-gpu (wgpu 30 compute tile-binned coverage) headless render-to-texture + readback -> ArkUI PixelMap; ac_gpu_render",
        "audio": "anicraft-audio mix/Voice/Envelope -> 48 kHz stereo S16LE -> NDK OHAudio OnWriteData callback (libohaudio.so); ac_audio_play/pause/resume/stop/status",
        "gpu_abi": "ac_gpu_render(input, &pixels, &len, &w, &h), ac_free_bytes",
    })
}

fn catalog_json() -> Json {
    let mut eases = Vec::new();
    for e in Easing::named() {
        if let Some(n) = e.name() {
            eases.push(json!({"name": n, "label": e.label()}));
        }
    }
    let mut tpl = Vec::new();
    for t in templates::TEMPLATES.iter() {
        tpl.push(json!({"id": t.id, "name": t.name, "category": t.category, "description": t.description}));
    }
    let scenarios = vec![
        json!({"id": "demo", "name": "Bounce demo", "desc": "sample::demo — bouncing ball, spinning star symbol, pulsing sun, gradient hills, 48 frames"}),
        json!({"id": "arm", "name": "Arm rig", "desc": "sample::arm — parented layers (upper arm -> forearm -> hand) with tweens"}),
        json!({"id": "interactive", "name": "Interactive movie", "desc": "sample::interactive — button/spinner symbols, 36 frames"}),
        json!({"id": "editable", "name": "Keyframe lab", "desc": "Editable ball layer: add/move/delete keyframes, choose an easing curve"}),
    ];
    json!({"ok": true, "scenarios": scenarios, "eases": eases, "templates": tpl})
}

pub fn scene_impl(req: &Json) -> Json {
    let (doc, name) = match build_doc(req) {
        Ok(v) => v,
        Err(e) => return json!({"ok": false, "error": e}),
    };
    let frame = arg_f(req, "frame", 0.0).max(0.0) as u32;
    scene_json(&doc, &name, frame, Json::Null)
}

pub fn easing_impl(req: &Json) -> Json {
    let ease = parse_easing(req);
    let n = arg_f(req, "samples", 48.0).clamp(2.0, 256.0) as usize;
    let mut samples = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        samples.push(json!([r1(t * 1000.0) / 1000.0, ((ease.apply(t) as f64) * 10000.0).round() / 10000.0]));
    }
    let t = arg_f(req, "t", 0.5).clamp(0.0, 1.0) as f32;
    json!({
        "ok": true,
        "name": ease.name().unwrap_or_else(|| "cubic-bezier".into()),
        "label": ease.label(),
        "at": ((ease.apply(t) as f64) * 100000.0).round() / 100000.0,
        "samples": samples,
    })
}

#[no_mangle]
pub extern "C" fn ac_version() -> *mut c_char {
    to_c(version_json().to_string())
}

#[no_mangle]
pub extern "C" fn ac_catalog() -> *mut c_char {
    to_c(catalog_json().to_string())
}

#[no_mangle]
pub extern "C" fn ac_scene(input: *const c_char) -> *mut c_char {
    let s = cstr_to_string(input);
    let out = catch_unwind(AssertUnwindSafe(|| {
        let req: Json = serde_json::from_str(&s).unwrap_or_else(|_| json!({}));
        scene_impl(&req).to_string()
    }))
    .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"panic in ac_scene\"}".to_string());
    to_c(out)
}

#[no_mangle]
pub extern "C" fn ac_easing(input: *const c_char) -> *mut c_char {
    let s = cstr_to_string(input);
    let out = catch_unwind(AssertUnwindSafe(|| {
        let req: Json = serde_json::from_str(&s).unwrap_or_else(|_| json!({}));
        easing_impl(&req).to_string()
    }))
    .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"panic in ac_easing\"}".to_string());
    to_c(out)
}

#[no_mangle]
pub extern "C" fn ac_free_string(s: *mut c_char) {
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
    fn demo_evaluates_real_display_items_and_timeline_progresses() {
        let a = scene_impl(&json!({"doc": "demo", "frame": 0}));
        let b = scene_impl(&json!({"doc": "demo", "frame": 18}));
        assert_eq!(a["ok"], true);
        assert_eq!(a["stage"]["w"], 1280);
        assert_eq!(a["frame_count"], 48);
        assert!(a["items"].as_array().unwrap().len() >= 4, "demo must draw multiple shapes");
        assert_ne!(a["items"].to_string(), b["items"].to_string(), "timeline evaluation must move artwork");
        let layers = a["layers"].as_array().unwrap();
        assert!(layers.iter().any(|l| l["name"] == "Ball"));
    }

    #[test]
    fn arm_rig_bends_through_parented_layers() {
        let a = scene_impl(&json!({"doc": "arm", "frame": 0}));
        let b = scene_impl(&json!({"doc": "arm", "frame": 24}));
        assert_eq!(a["ok"], true);
        assert!(a["items"].as_array().unwrap().len() >= 3);
        assert_ne!(a["items"].to_string(), b["items"].to_string());
        let layers = a["layers"].as_array().unwrap();
        assert_eq!(layers.len(), 3);
    }

    #[test]
    fn easing_curves_come_from_upstream_easing_apply() {
        let quad = easing_impl(&json!({"easing": "QuadIn", "t": 0.5}));
        assert_eq!(quad["ok"], true);
        assert!((quad["at"].as_f64().unwrap() - 0.25).abs() < 1e-4, "QuadIn(0.5)=0.25");
        let bez = easing_impl(&json!({"bezier": [0.25, 0.1, 0.25, 1.0], "t": 0.5}));
        assert_eq!(bez["ok"], true);
        let a = bez["at"].as_f64().unwrap();
        assert!(a > 0.5 && a < 1.0);
        let s = quad["samples"].as_array().unwrap();
        assert_eq!(s.len(), 49);
        assert_eq!(s[0][1], 0.0);
        assert_eq!(s[48][1], 1.0);
    }

    #[test]
    fn editable_keyframes_interpolate_and_change_fill_geometry() {
        let keys = json!([
            {"frame": 0, "x": 100.0, "y": 300.0, "sx": 1, "sy": 1, "rot": 0},
            {"frame": 20, "x": 500.0, "y": 300.0, "sx": 1, "sy": 1, "rot": 0}
        ]);
        let r0 = scene_impl(&json!({"doc": "editable", "frame": 0, "easing": "Linear", "keys": keys}));
        let r10 = scene_impl(&json!({"doc": "editable", "frame": 10, "easing": "Linear", "keys": keys}));
        let r20 = scene_impl(&json!({"doc": "editable", "frame": 20, "easing": "Linear", "keys": keys}));
        assert_eq!(r0["ok"], true);
        let cx = |r: &Json| -> f64 {
            let ball = r["items"].as_array().unwrap().iter().find(|it| it["fill"]["kind"] == "radial").expect("ball item");
            let pts = ball["polys"][0]["pts"].as_array().unwrap();
            let mut min = f64::MAX;
            let mut max = f64::MIN;
            let mut i = 0;
            while i + 1 < pts.len() {
                min = min.min(pts[i].as_f64().unwrap());
                max = max.max(pts[i].as_f64().unwrap());
                i += 2;
            }
            (min + max) * 0.5
        };
        let (x0, x10, x20) = (cx(&r0), cx(&r10), cx(&r20));
        assert!((x0 - 100.0).abs() < 4.0, "frame 0 ball centre {x0}");
        assert!((x10 - 300.0).abs() < 6.0, "frame 10 midpoint {x10}");
        assert!((x20 - 500.0).abs() < 4.0, "frame 20 ball centre {x20}");
        // The ball layer is first and has both keyframes with a tween between them
        let ball = &r0["layers"][0];
        assert_eq!(ball["keys"].as_array().unwrap().len(), 2);
        assert_eq!(ball["keys"][0]["tween"], true);
    }

    #[test]
    fn catalog_lists_scenarios_eases_and_templates() {
        let c = catalog_json();
        assert_eq!(c["ok"], true);
        assert!(c["scenarios"].as_array().unwrap().iter().any(|s| s["id"] == "editable"));
        assert!(c["eases"].as_array().unwrap().iter().any(|s| s["name"] == "QuadInOut"));
        assert!(c["templates"].as_array().unwrap().len() >= 6);
    }

    #[test]
    fn c_abi_roundtrip_and_free() {
        let p = ac_version();
        assert!(!p.is_null());
        ac_free_string(p);
        let arg = CString::new("{\"easing\":\"Linear\",\"t\":0.25}").unwrap();
        let q = ac_easing(arg.as_ptr());
        let s = cstr_to_string(q);
        assert!(s.contains("\"ok\":true"));
        ac_free_string(q);
    }
}
