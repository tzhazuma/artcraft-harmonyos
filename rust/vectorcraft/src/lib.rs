//! C ABI bridge from the OpenHarmony NAPI module to the VectorCraft path kernel: the
//! `craft-geom` editable anchor-based path model (shape generators, transforms, bounds,
//! nearest-point hit testing, flattening, SVG path export over kurbo) and `craft-pathops`
//! (curve-preserving booleans, offset, outline stroke, simplify, fill rules), as vendored
//! from storytold/craft-libs at the revision VectorCraft v0.27.0 pins.
//!
//! Every string returned across the ABI is a heap C string owned by the caller and released
//! with `vc_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

use craft_geom::hit::{distance_to_outline, fill_contains};
use craft_geom::{shapes, Affine, FillRule, PathData, Point};
use craft_pathops::{boolean, offset_path, outline_stroke, simplify, BoolOp, Cap, Join};
use serde_json::{json, Value as Json};

pub const UPSTREAM_TAG: &str = "v0.27.0";
pub const UPSTREAM_COMMIT: &str = "afcec8a0331eda50a9f2fd5063b6bf8b846bb099";
pub const CRAFT_LIBS_REV: &str = "98f178f25fc331ed06c91f17f8c5dab3624b22d8";

const CRATES: &[&str] = &["craft-geom", "craft-pathops"];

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
        .unwrap_or_else(|_| json!({"ok": false, "error": "panic inside VectorCraft path kernel"}));
    to_c(result.to_string())
}

fn err(msg: impl Into<String>) -> Json {
    json!({"ok": false, "error": msg.into()})
}

fn r2(v: f64) -> f64 {
    if v.is_finite() {
        (v * 100.0).round() / 100.0
    } else {
        0.0
    }
}

fn num(spec: &Json, key: &str, default: f64) -> f64 {
    spec.get(key).and_then(|v| v.as_f64()).filter(|v| v.is_finite()).unwrap_or(default)
}

fn flag(spec: &Json, key: &str, default: bool) -> bool {
    spec.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

/// Build a `PathData` from a JSON shape description (generator in local space, then the
/// translate / rotate / scale sliders applied through `kurbo::Affine`).
fn build_path(spec: &Json) -> Result<PathData, String> {
    let kind = spec.get("kind").and_then(|v| v.as_str()).unwrap_or("rect");
    let mut path = match kind {
        "rect" => {
            let (x, y, w, h) = (num(spec, "x", 40.0), num(spec, "y", 40.0), num(spec, "w", 160.0), num(spec, "h", 110.0));
            if w <= 0.0 || h <= 0.0 {
                return Err("rect needs positive w and h".into());
            }
            shapes::rectangle(kurbo_rect(x, y, w, h))
        }
        "rounded" => {
            let (x, y, w, h) = (num(spec, "x", 40.0), num(spec, "y", 40.0), num(spec, "w", 160.0), num(spec, "h", 110.0));
            let radius = num(spec, "radius", 24.0).max(0.0);
            if w <= 0.0 || h <= 0.0 {
                return Err("rounded rect needs positive w and h".into());
            }
            shapes::rounded_rectangle(kurbo_rect(x, y, w, h), radius)
        }
        "ellipse" => {
            let (x, y, w, h) = (num(spec, "x", 50.0), num(spec, "y", 45.0), num(spec, "w", 150.0), num(spec, "h", 110.0));
            if w <= 0.0 || h <= 0.0 {
                return Err("ellipse needs positive w and h".into());
            }
            shapes::ellipse(kurbo_rect(x, y, w, h))
        }
        "polygon" => {
            let sides = num(spec, "sides", 6.0).round().clamp(3.0, 32.0) as u32;
            shapes::polygon(
                Point::new(num(spec, "cx", 140.0), num(spec, "cy", 120.0)),
                num(spec, "radius", 80.0).max(1.0),
                sides,
                num(spec, "rotation", 0.0),
            )
        }
        "star" => {
            let points = num(spec, "points", 5.0).round().clamp(3.0, 24.0) as u32;
            let r1 = num(spec, "r1", 90.0).max(1.0);
            let r2 = num(spec, "r2", 42.0).clamp(1.0, r1);
            shapes::star(Point::new(num(spec, "cx", 140.0), num(spec, "cy", 120.0)), r1, r2, points, num(spec, "rotation", 0.0))
        }
        "spiral" => {
            let segments = num(spec, "segments", 48.0).round().clamp(8.0, 120.0) as u32;
            let decay = num(spec, "decay", 12.0).clamp(-80.0, 80.0);
            shapes::spiral(
                Point::new(num(spec, "cx", 140.0), num(spec, "cy", 120.0)),
                num(spec, "radius", 90.0).max(1.0),
                decay,
                segments,
                flag(spec, "clockwise", true),
            )
        }
        "line" => {
            let (x1, y1) = (num(spec, "x1", 40.0), num(spec, "y1", 200.0));
            let (x2, y2) = (num(spec, "x2", 250.0), num(spec, "y2", 50.0));
            shapes::line(Point::new(x1, y1), Point::new(x2, y2))
        }
        other => return Err(format!("unknown shape kind: {other}")),
    };
    // Property sliders: translate, rotate (degrees), uniform/non-uniform scale, around (0,0).
    let (tx, ty) = (num(spec, "tx", 0.0), num(spec, "ty", 0.0));
    let rot = num(spec, "rot", 0.0);
    let (sx, sy) = (num(spec, "sx", 1.0), num(spec, "sy", 1.0));
    if sx.abs() < 1e-3 || sy.abs() < 1e-3 {
        return Err("scale must not be zero".into());
    }
    if tx != 0.0 || ty != 0.0 || rot != 0.0 || sx != 1.0 || sy != 1.0 {
        let pivot = spec.get("pivot").and_then(|v| v.as_array()).filter(|a| a.len() == 2);
        let (px, py) = match pivot {
            Some(a) => (a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0)),
            None => (0.0, 0.0),
        };
        let a = Affine::translate((tx, ty))
            * Affine::translate((px, py))
            * Affine::rotate(rot.to_radians())
            * Affine::scale_non_uniform(sx, sy)
            * Affine::translate((-px, -py));
        path.transform(a);
    }
    Ok(path)
}

fn kurbo_rect(x: f64, y: f64, w: f64, h: f64) -> craft_geom::Rect {
    craft_geom::Rect::new(x, y, x + w, y + h)
}

fn join_of(name: &str) -> Join {
    match name {
        "miter" => Join::Miter,
        "bevel" => Join::Bevel,
        _ => Join::Round,
    }
}

fn cap_of(name: &str) -> Cap {
    match name {
        "square" => Cap::Square,
        "butt" => Cap::Butt,
        _ => Cap::Round,
    }
}

fn op_of(name: &str) -> Result<BoolOp, String> {
    match name {
        "union" => Ok(BoolOp::Union),
        "intersect" | "intersection" => Ok(BoolOp::Intersect),
        "difference" | "subtract" => Ok(BoolOp::Difference),
        "xor" | "exclude" => Ok(BoolOp::Xor),
        other => Err(format!("unknown boolean op: {other}")),
    }
}

/// Serialize a `PathData` for the ArkUI Canvas: flattened polylines, SVG path string,
/// bounds, area, length, anchor and subpath counts.
fn view(path: &PathData, label: &str) -> Json {
    let bez = path.to_bezpath();
    let mut subpaths: Vec<Vec<[f64; 2]>> = Vec::new();
    craft_geom::flatten(bez.iter(), 0.35, |el| match el {
        kurbo_el::MoveTo(p) => {
            if subpaths.len() < 64 {
                subpaths.push(vec![[r2(p.x), r2(p.y)]]);
            }
        }
        kurbo_el::LineTo(p) => {
            if let Some(last) = subpaths.last_mut() {
                if last.len() < 1200 {
                    last.push([r2(p.x), r2(p.y)]);
                }
            }
        }
        kurbo_el::ClosePath => {}
        _ => {}
    });
    let bounds = path.bounds().map(|b| {
        json!({
            "x0": r2(b.x0), "y0": r2(b.y0), "x1": r2(b.x1), "y1": r2(b.y1),
            "width": r2(b.width()), "height": r2(b.height()),
        })
    });
    let anchors: usize = path.subpaths.iter().map(|sp| sp.anchors.len()).sum();
    let area = craft_pathops::try_area(path, FillRule::NonZero).ok().map(r2);
    let flat_points: usize = subpaths.iter().map(|s| s.len()).sum();
    json!({
        "ok": true,
        "label": label,
        "svg": bez.to_svg(),
        "subpaths": subpaths,
        "subpath_count": path.subpaths.len(),
        "closed": path.is_closed(),
        "anchors": anchors,
        "bounds": bounds,
        "area": area,
        "length": r2(path.length()),
        "flattened_points": flat_points,
    })
}

// small wrapper so the flatten match arms read naturally
mod kurbo_el {
    pub use craft_geom::PathEl::{ClosePath, LineTo, MoveTo};
}

fn parse_spec(s: &str) -> Result<Json, String> {
    let v: Json = serde_json::from_str(s).map_err(|e| format!("spec JSON: {e}"))?;
    if !v.is_object() {
        return Err("spec must be a JSON object".into());
    }
    Ok(v)
}

#[no_mangle]
pub extern "C" fn vc_version() -> *mut c_char {
    guard(|| {
        json!({
            "ok": true,
            "bridge": "vectorcraft-ohos-bridge",
            "version": env!("CARGO_PKG_VERSION"),
            "upstream": "storytold/vectorcraft",
            "upstream_tag": UPSTREAM_TAG,
            "upstream_commit": UPSTREAM_COMMIT,
            "craft_libs_rev": CRAFT_LIBS_REV,
            "crates": CRATES,
            "note": "vectorcraft-doc pulls craft-color-ui/craft-i18n desktop crates; this port compiles the VectorCraft path kernel (craft-geom + craft-pathops) the app's vector tools call",
        })
    })
}

/// Shape generators, boolean ops and joins exposed for the ArkUI property editor.
#[no_mangle]
pub extern "C" fn vc_catalog() -> *mut c_char {
    guard(|| {
        json!({
            "ok": true,
            "shapes": [
                {"kind": "rect", "label": "Rectangle", "params": ["x","y","w","h"]},
                {"kind": "rounded", "label": "Rounded rect", "params": ["x","y","w","h","radius"]},
                {"kind": "ellipse", "label": "Ellipse", "params": ["x","y","w","h"]},
                {"kind": "polygon", "label": "Polygon", "params": ["cx","cy","radius","sides","rotation"]},
                {"kind": "star", "label": "Star", "params": ["cx","cy","r1","r2","points","rotation"]},
                {"kind": "spiral", "label": "Spiral", "params": ["cx","cy","radius","decay","segments","clockwise"]},
                {"kind": "line", "label": "Line", "params": ["x1","y1","x2","y2"]},
            ],
            "transforms": ["tx","ty","rot","sx","sy"],
            "booleans": ["union","intersect","difference","xor"],
            "joins": ["round","miter","bevel"],
            "caps": ["round","square","butt"],
        })
    })
}

/// Build a shape and return its flattened outline, SVG path, bounds, area and length.
#[no_mangle]
pub extern "C" fn vc_build(spec_json: *const c_char) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(spec_json);
        let spec = match parse_spec(&s) {
            Ok(v) => v,
            Err(e) => return err(e),
        };
        let kind = spec.get("kind").and_then(|v| v.as_str()).unwrap_or("rect").to_string();
        match build_path(&spec) {
            Ok(p) => view(&p, &kind),
            Err(e) => err(e),
        }
    })
}

/// Boolean of two shapes (each with its own generator and transform sliders) via
/// `craft_pathops::boolean`.
#[no_mangle]
pub extern "C" fn vc_boolean(a_json: *const c_char, b_json: *const c_char, op: *const c_char) -> *mut c_char {
    guard(|| {
        let sa = cstr_to_string(a_json);
        let sb = cstr_to_string(b_json);
        let opname = cstr_to_string(op);
        let a_spec = match parse_spec(&sa) {
            Ok(v) => v,
            Err(e) => return err(e),
        };
        let b_spec = match parse_spec(&sb) {
            Ok(v) => v,
            Err(e) => return err(e),
        };
        let bop = match op_of(&opname) {
            Ok(o) => o,
            Err(e) => return err(e),
        };
        let a = match build_path(&a_spec) {
            Ok(p) => p,
            Err(e) => return err(format!("shape A: {e}")),
        };
        let b = match build_path(&b_spec) {
            Ok(p) => p,
            Err(e) => return err(format!("shape B: {e}")),
        };
        if !a.is_closed() || !b.is_closed() {
            return err("boolean ops need closed shapes (lines/spirals are open)");
        }
        let out = boolean(&a, FillRule::NonZero, &b, FillRule::NonZero, bop);
        if out.is_empty() {
            return err("boolean result is empty");
        }
        view(&out, &format!("boolean:{opname}"))
    })
}

/// Offset a closed shape's outline by `delta` (`craft_pathops::offset_path`).
#[no_mangle]
pub extern "C" fn vc_offset(spec_json: *const c_char, delta: f64, join: *const c_char) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(spec_json);
        let join_name = cstr_to_string(join);
        let spec = match parse_spec(&s) {
            Ok(v) => v,
            Err(e) => return err(e),
        };
        if !delta.is_finite() || delta.abs() > 400.0 {
            return err("offset delta out of range");
        }
        let p = match build_path(&spec) {
            Ok(p) => p,
            Err(e) => return err(e),
        };
        if !p.is_closed() {
            return err("offset needs a closed shape");
        }
        let out = offset_path(&p, delta, join_of(&join_name), 4.0);
        if out.is_empty() {
            return err("offset collapsed the shape");
        }
        view(&out, "offset")
    })
}

/// Outline stroke of a shape at `width` (`craft_pathops::outline_stroke`).
#[no_mangle]
pub extern "C" fn vc_outline(spec_json: *const c_char, width: f64, cap: *const c_char, join: *const c_char) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(spec_json);
        let cap_name = cstr_to_string(cap);
        let join_name = cstr_to_string(join);
        let spec = match parse_spec(&s) {
            Ok(v) => v,
            Err(e) => return err(e),
        };
        if !width.is_finite() || width <= 0.0 || width > 200.0 {
            return err("stroke width must be in (0, 200]");
        }
        let p = match build_path(&spec) {
            Ok(p) => p,
            Err(e) => return err(e),
        };
        let out = outline_stroke(&p, width, cap_of(&cap_name), join_of(&join_name), 4.0);
        if out.is_empty() {
            return err("outline is empty");
        }
        view(&out, "outline")
    })
}

/// Simplify a shape's anchors (`craft_pathops::simplify`).
#[no_mangle]
pub extern "C" fn vc_simplify(spec_json: *const c_char, tolerance: f64) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(spec_json);
        let spec = match parse_spec(&s) {
            Ok(v) => v,
            Err(e) => return err(e),
        };
        if !tolerance.is_finite() || tolerance < 0.0 || tolerance > 100.0 {
            return err("tolerance must be in [0, 100]");
        }
        let p = match build_path(&spec) {
            Ok(p) => p,
            Err(e) => return err(e),
        };
        let out = simplify(&p, tolerance);
        view(&out, "simplify")
    })
}

/// Hit-test a document point against a shape: nearest segment / point on the outline
/// (`PathData::nearest`), fill containment (`fill_contains`) and outline distance.
#[no_mangle]
pub extern "C" fn vc_hit(spec_json: *const c_char, x: f64, y: f64) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(spec_json);
        let spec = match parse_spec(&s) {
            Ok(v) => v,
            Err(e) => return err(e),
        };
        if !x.is_finite() || !y.is_finite() {
            return err("hit point is not finite");
        }
        let p = match build_path(&spec) {
            Ok(p) => p,
            Err(e) => return err(e),
        };
        let pt = Point::new(x, y);
        let bez = p.to_bezpath();
        let nearest = p.nearest(pt);
        let inside = if p.is_closed() { Some(fill_contains(&bez, FillRule::NonZero, pt)) } else { None };
        let outline_distance = if p.is_empty() { None } else { Some(r2(distance_to_outline(&bez, pt))) };
        json!({
            "ok": true,
            "query": [r2(x), r2(y)],
            "nearest": nearest.map(|(sp, seg, t, q, d)| json!({
                "subpath": sp, "segment": seg, "t": (t * 1000.0).round() / 1000.0,
                "point": [r2(q.x), r2(q.y)], "distance": r2(d),
            })),
            "inside": inside,
            "outline_distance": outline_distance,
        })
    })
}

#[no_mangle]
pub extern "C" fn vc_free_string(s: *mut c_char) {
    if !s.is_null() {
        unsafe {
            let _ = CString::from_raw(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call_string(f: impl FnOnce() -> *mut c_char) -> Json {
        let p = f();
        let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        unsafe { vc_free_string(p) };
        serde_json::from_str(&s).unwrap()
    }

    fn cs(s: &str) -> CString {
        CString::new(s).unwrap()
    }

    #[test]
    fn builds_shapes_with_transforms() {
        let spec = cs(r#"{"kind":"rounded","x":40,"y":40,"w":160,"h":110,"radius":24,"rot":15,"tx":10,"ty":-5}"#);
        let v = call_string(|| vc_build(spec.as_ptr()));
        assert_eq!(v["ok"], true, "{v}");
        assert!(v["svg"].as_str().unwrap().starts_with('M'));
        assert_eq!(v["subpath_count"], 1);
        assert_eq!(v["closed"], true);
        assert!(v["anchors"].as_u64().unwrap() >= 4);
        assert!(v["area"].as_f64().unwrap() > 10000.0);
        assert!(v["flattened_points"].as_u64().unwrap() > 4);
        let star = cs(r#"{"kind":"star","cx":140,"cy":120,"r1":90,"r2":42,"points":5}"#);
        let s = call_string(|| vc_build(star.as_ptr()));
        assert_eq!(s["ok"], true);
        assert_eq!(s["anchors"], 10);
        let bad = cs(r#"{"kind":"hexagon"}"#);
        assert_eq!(call_string(|| vc_build(bad.as_ptr()))["ok"], false);
    }

    #[test]
    fn booleans_union_and_difference() {
        let a = cs(r#"{"kind":"rect","x":40,"y":40,"w":100,"h":100}"#);
        let b = cs(r#"{"kind":"ellipse","x":90,"y":60,"w":100,"h":100}"#);
        let op = cs("union");
        let u = call_string(|| vc_boolean(a.as_ptr(), b.as_ptr(), op.as_ptr()));
        assert_eq!(u["ok"], true, "{u}");
        let area_a = call_string(|| vc_build(a.as_ptr()))["area"].as_f64().unwrap();
        let area_b = call_string(|| vc_build(b.as_ptr()))["area"].as_f64().unwrap();
        let ua = u["area"].as_f64().unwrap();
        assert!(ua > area_a.max(area_b) && ua < area_a + area_b, "{ua} vs {area_a} {area_b}");
        let opd = cs("difference");
        let d = call_string(|| vc_boolean(a.as_ptr(), b.as_ptr(), opd.as_ptr()));
        assert_eq!(d["ok"], true, "{d}");
        assert!(d["area"].as_f64().unwrap() < area_a);
        let line = cs(r#"{"kind":"line","x1":0,"y1":0,"x2":100,"y2":100}"#);
        assert_eq!(call_string(|| vc_boolean(a.as_ptr(), line.as_ptr(), op.as_ptr()))["ok"], false);
    }

    #[test]
    fn offset_outline_simplify() {
        let spec = cs(r#"{"kind":"rect","x":60,"y":60,"w":120,"h":90}"#);
        let join = cs("round");
        let o = call_string(|| vc_offset(spec.as_ptr(), 12.0, join.as_ptr()));
        assert_eq!(o["ok"], true, "{o}");
        let base = call_string(|| vc_build(spec.as_ptr()));
        assert!(o["area"].as_f64().unwrap() > base["area"].as_f64().unwrap());
        let cap = cs("round");
        let outline = call_string(|| vc_outline(spec.as_ptr(), 6.0, cap.as_ptr(), join.as_ptr()));
        assert_eq!(outline["ok"], true, "{outline}");
        let spiral = cs(r#"{"kind":"spiral","segments":48,"decay":12}"#);
        let before = call_string(|| vc_build(spiral.as_ptr()));
        let simp = call_string(|| vc_simplify(spiral.as_ptr(), 2.0));
        assert_eq!(simp["ok"], true, "{simp}");
        assert!(simp["anchors"].as_u64().unwrap() <= before["anchors"].as_u64().unwrap());
    }

    #[test]
    fn hit_testing_inside_and_nearest() {
        let spec = cs(r#"{"kind":"rect","x":40,"y":40,"w":160,"h":120}"#);
        let inside = call_string(|| vc_hit(spec.as_ptr(), 100.0, 90.0));
        assert_eq!(inside["ok"], true, "{inside}");
        assert_eq!(inside["inside"], true);
        assert!((inside["outline_distance"].as_f64().unwrap() - 50.0).abs() < 0.01);
        assert_eq!(inside["nearest"]["segment"], 0);
        assert!((inside["nearest"]["point"][1].as_f64().unwrap() - 40.0).abs() < 0.01);
        let outside = call_string(|| vc_hit(spec.as_ptr(), 10.0, 10.0));
        assert_eq!(outside["inside"], false);
        let line = cs(r#"{"kind":"line","x1":0,"y1":0,"x2":100,"y2":0}"#);
        let lh = call_string(|| vc_hit(line.as_ptr(), 50.0, 8.0));
        assert_eq!(lh["ok"], true, "{lh}");
        assert_eq!(lh["inside"], Json::Null);
        assert!((lh["nearest"]["distance"].as_f64().unwrap() - 8.0).abs() < 0.01);
    }
}
