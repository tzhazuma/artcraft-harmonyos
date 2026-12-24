//! C ABI bridge from the OpenHarmony NAPI module to the vendored upstream `cadcraft-geom`
//! crate (upstream storytold/cadcraft v0.22.1): 2D vectors, curves, arcs, splines,
//! intersections, offsets and measurements.
//!
//! Every string returned across the ABI is a heap C string owned by the caller and released
//! with `cad_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

use cadcraft_geom::{Arc, Bounds2, Circle, Line, Polyline, Spline, Vec2};
use serde_json::{json, Value as Json};

pub const UPSTREAM_TAG: &str = "v0.22.1";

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
    let result = catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| {
        json!({"ok": false, "error": "panic inside CADCraft geometry core"})
    });
    to_c(result.to_string())
}

fn parse_num(s: &str) -> Option<f64> {
    let v = s.trim().parse::<f64>().ok()?;
    v.is_finite().then_some(v)
}

fn parse_point(s: &str) -> Option<Vec2> {
    let mut it = s.split(',').map(parse_num);
    let x = it.next()??;
    let y = it.next()??;
    Some(Vec2::new(x, y))
}

fn parse_points(s: &str) -> Option<Vec<Vec2>> {
    let mut pts = Vec::new();
    for part in s.split([';', '\n']) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        pts.push(parse_point(part)?);
    }
    (pts.len() >= 2).then_some(pts)
}

fn parse_line(s: &str) -> Option<Line> {
    let pts: Vec<Vec2> = s
        .split(|c| c == ';' || c == '\n')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(parse_point)
        .collect::<Option<Vec<_>>>()?;
    match pts.as_slice() {
        [a, b] => Some(Line::new(*a, *b)),
        _ => None,
    }
}

fn parse_circle(s: &str) -> Option<Circle> {
    let parts: Vec<f64> = s
        .split(',')
        .map(parse_num)
        .collect::<Option<Vec<_>>>()?;
    match parts.as_slice() {
        [cx, cy, r] => Some(Circle::new(Vec2::new(*cx, *cy), *r)),
        _ => None,
    }
}

fn bounds_json(b: &Bounds2) -> Json {
    if b.is_empty() {
        json!({"empty": true})
    } else {
        json!({
            "min": b.min,
            "max": b.max,
            "width": b.width(),
            "height": b.height(),
        })
    }
}

fn err(msg: &str) -> Json {
    json!({"ok": false, "error": msg})
}

fn version_json() -> Json {
    json!({
        "ok": true,
        "bridge": "cadcraft-ohos-bridge",
        "version": env!("CARGO_PKG_VERSION"),
        "upstream": format!("storytold/cadcraft {UPSTREAM_TAG}"),
        "crates": ["cadcraft-geom"],
        "caps": ["line_line", "line_circle", "circle_circle", "circle_3pt", "arc_3pt", "offset_line", "polyline", "spline"],
    })
}

/// Version / vendored upstream information (JSON).
#[no_mangle]
pub extern "C" fn cad_version() -> *mut c_char {
    guard(version_json)
}

/// Intersection of two segments given as `"x1,y1;x2,y2"`.
#[no_mangle]
pub extern "C" fn cad_line_line(l1: *const c_char, l2: *const c_char) -> *mut c_char {
    let (s1, s2) = (cstr_to_string(l1), cstr_to_string(l2));
    guard(move || {
        let (Some(a), Some(b)) = (parse_line(&s1), parse_line(&s2)) else {
            return err("expected two lines as \"x1,y1;x2,y2\"");
        };
        let seg = cadcraft_geom::line_line(&a, &b);
        let inf = cadcraft_geom::line_line_infinite(a.a, a.b, b.a, b.b);
        let mut out = json!({
            "ok": true,
            "segment_intersection": seg.is_some(),
            "infinite": match &inf {
                Some((p, t, u)) => json!({"x": p.x, "y": p.y, "t": t, "u": u}),
                None => Json::Null,
            },
            "parallel": inf.is_none(),
        });
        if let Some(p) = seg {
            out["point"] = json!({"x": p.x, "y": p.y});
        }
        out
    })
}

/// Intersections of a line (`"x1,y1;x2,y2"`, treated as infinite like DXF) and a circle
/// (`"cx,cy,r"`). Returns the hit points with their line parameters.
#[no_mangle]
pub extern "C" fn cad_line_circle(line: *const c_char, circle: *const c_char) -> *mut c_char {
    let (sl, sc) = (cstr_to_string(line), cstr_to_string(circle));
    guard(move || {
        let (Some(l), Some(c)) = (parse_line(&sl), parse_circle(&sc)) else {
            return err("expected line \"x1,y1;x2,y2\" and circle \"cx,cy,r\"");
        };
        let hits: Vec<Json> = cadcraft_geom::line_circle(&l, &c)
            .into_iter()
            .map(|(p, t)| json!({"x": p.x, "y": p.y, "t": t}))
            .collect();
        json!({"ok": true, "count": hits.len(), "hits": hits, "line_length": l.len()})
    })
}

/// Intersections of two circles (`"cx,cy,r"`).
#[no_mangle]
pub extern "C" fn cad_circle_circle(c1: *const c_char, c2: *const c_char) -> *mut c_char {
    let (s1, s2) = (cstr_to_string(c1), cstr_to_string(c2));
    guard(move || {
        let (Some(a), Some(b)) = (parse_circle(&s1), parse_circle(&s2)) else {
            return err("expected two circles as \"cx,cy,r\"");
        };
        let pts: Vec<Json> = cadcraft_geom::circle_circle(&a, &b)
            .into_iter()
            .map(|p| json!({"x": p.x, "y": p.y}))
            .collect();
        json!({"ok": true, "count": pts.len(), "points": pts, "center_distance": a.center.dist(b.center)})
    })
}

/// Circumcircle through three points (`"x1,y1;x2,y2;x3,y3"`).
#[no_mangle]
pub extern "C" fn cad_circle_3pt(points: *const c_char) -> *mut c_char {
    let s = cstr_to_string(points);
    guard(move || {
        let Some(pts) = parse_points(&s) else {
            return err("expected 3 points as \"x1,y1;x2,y2;x3,y3\"");
        };
        if pts.len() != 3 {
            return err("expected exactly 3 points");
        }
        match Circle::from_3_points(pts[0], pts[1], pts[2]) {
            None => json!({"ok": true, "collinear": true}),
            Some(c) => json!({
                "ok": true,
                "collinear": false,
                "center": c.center,
                "radius": c.radius,
                "bounds": bounds_json(&c.bounds()),
                "traced_sweep_deg": cadcraft_geom::deg(pts[0].angle_to(pts[1]).abs()),
            }),
        }
    })
}

/// Circular arc through three points (`p1 = start`, `p2 = mid`, `p3 = end`).
#[no_mangle]
pub extern "C" fn cad_arc_3pt(points: *const c_char) -> *mut c_char {
    let s = cstr_to_string(points);
    guard(move || {
        let Some(pts) = parse_points(&s) else {
            return err("expected 3 points as \"x1,y1;x2,y2;x3,y3\"");
        };
        if pts.len() != 3 {
            return err("expected exactly 3 points");
        }
        match Arc::from_3_points(pts[0], pts[1], pts[2]) {
            None => json!({"ok": true, "collinear": true}),
            Some(a) => json!({
                "ok": true,
                "collinear": false,
                "center": a.center,
                "radius": a.radius,
                "start_point": a.start_point(),
                "end_point": a.end_point(),
                "mid_point": a.mid_point(),
                "sweep_deg": cadcraft_geom::deg(a.sweep()),
                "length": a.len(),
                "bounds": bounds_json(&a.bounds()),
            }),
        }
    })
}

/// Offsets a line (`"x1,y1;x2,y2"`) to its left by `dist`.
#[no_mangle]
pub extern "C" fn cad_offset_line(line: *const c_char, dist: f64) -> *mut c_char {
    let s = cstr_to_string(line);
    guard(move || {
        let Some(l) = parse_line(&s) else {
            return err("expected line \"x1,y1;x2,y2\"");
        };
        if !dist.is_finite() {
            return err("offset distance must be finite");
        }
        let o = l.offset(dist);
        json!({
            "ok": true,
            "a": o.a,
            "b": o.b,
            "length": o.len(),
            "midpoint": o.mid(),
            "source_midpoint_distance": o.mid().dist(l.mid()),
        })
    })
}

/// Measures a polyline (`"x1,y1;x2,y2;..."`, `closed` 0/1): length, signed area, bounds,
/// centroid, tessellated vertex count and point-in-polygon classification helpers.
#[no_mangle]
pub extern "C" fn cad_polyline(points: *const c_char, closed: i32) -> *mut c_char {
    let s = cstr_to_string(points);
    guard(move || {
        let Some(pts) = parse_points(&s) else {
            return err("expected points as \"x1,y1;x2,y2;...\"");
        };
        let pl = Polyline::from_points(&pts, closed != 0);
        let centroid = pl.centroid();
        let tess = pl.tessellate(0.01);
        json!({
            "ok": true,
            "vertices": pl.vertices.len(),
            "closed": pl.closed,
            "segments": pl.segments().len(),
            "length": pl.len(),
            "signed_area": pl.area(),
            "area": pl.area().abs(),
            "bounds": bounds_json(&pl.bounds()),
            "centroid": match centroid {
                Some(c) => json!({"x": c.x, "y": c.y}),
                None => Json::Null,
            },
            "tessellated_points": tess.len(),
            "shoelace": cadcraft_geom::shoelace(&pts),
            "contains_centroid": centroid.map(|c| pl.contains(c)),
        })
    })
}

/// Fits a cubic B-spline through `points` (`"x1,y1;..."`) with `cadcraft-geom`'s fitter and
/// evaluates it at parameter `t` (clamped to the spline domain).
#[no_mangle]
pub extern "C" fn cad_spline(points: *const c_char, t: f64) -> *mut c_char {
    let s = cstr_to_string(points);
    guard(move || {
        let Some(pts) = parse_points(&s) else {
            return err("expected points as \"x1,y1;x2,y2;...\"");
        };
        if pts.len() < 2 {
            return err("a spline needs at least 2 points");
        }
        let sp = Spline::from_fit_points(&pts);
        let (d0, d1) = sp.domain();
        let tt = if t.is_finite() { t.clamp(d0, d1) } else { (d0 + d1) / 2.0 };
        let p = sp.eval(tt);
        let tess = sp.tessellate(0.01);
        json!({
            "ok": true,
            "point_count": pts.len(),
            "degree": sp.degree,
            "control_points": sp.control.len(),
            "knots": sp.knots.len(),
            "domain": [d0, d1],
            "t": tt,
            "point": {"x": p.x, "y": p.y},
            "bounds": bounds_json(&sp.bounds()),
            "tessellated_points": tess.len(),
        })
    })
}

/// Tangent points from an external point (`"x,y"`) to a circle (`"cx,cy,r"`).
#[no_mangle]
pub extern "C" fn cad_tangent_points(circle: *const c_char, point: *const c_char) -> *mut c_char {
    let (sc, sp) = (cstr_to_string(circle), cstr_to_string(point));
    guard(move || {
        let (Some(c), Some(p)) = (parse_circle(&sc), parse_point(&sp)) else {
            return err("expected circle \"cx,cy,r\" and point \"x,y\"");
        };
        let pts: Vec<Json> = c.tangent_points(p).into_iter().map(|q| json!({"x": q.x, "y": q.y})).collect();
        json!({
            "ok": true,
            "count": pts.len(),
            "points": pts,
            "point_distance": c.center.dist(p),
            "inside": c.center.dist(p) < c.radius,
        })
    })
}

/// Releases a string returned by any `cad_*` function.
#[no_mangle]
pub extern "C" fn cad_free_string(p: *mut c_char) {
    if !p.is_null() {
        unsafe {
            drop(CString::from_raw(p));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value as J;

    fn call(f: extern "C" fn(*const c_char, *const c_char) -> *mut c_char, a: &str, b: &str) -> J {
        let ca = CString::new(a).unwrap();
        let cb = CString::new(b).unwrap();
        let p = f(ca.as_ptr(), cb.as_ptr());
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned();
        cad_free_string(p);
        serde_json::from_str(&s).unwrap()
    }

    #[test]
    fn line_circle_intersections() {
        let r = call(cad_line_circle, "-10,0;10,0", "0,0,5");
        assert_eq!(r["ok"], true);
        assert_eq!(r["count"], 2);
        assert_eq!(r["hits"][0]["x"], -5.0);
        assert_eq!(r["hits"][1]["x"], 5.0);
    }

    #[test]
    fn line_line_and_offset() {
        let r = call(cad_line_line, "0,0;10,10", "0,10;10,0");
        assert_eq!(r["segment_intersection"], true);
        assert_eq!(r["point"]["x"], 5.0);
        let ca = CString::new("0,0;10,0").unwrap();
        let p = cad_offset_line(ca.as_ptr(), 2.0);
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned();
        cad_free_string(p);
        let j: J = serde_json::from_str(&s).unwrap();
        assert_eq!(j["a"]["y"], 2.0);
        assert_eq!(j["b"]["x"], 10.0);
    }

    #[test]
    fn arc_three_points() {
        let c = CString::new("5,0;0,5;-5,0").unwrap();
        let p = cad_arc_3pt(c.as_ptr());
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned();
        cad_free_string(p);
        let j: J = serde_json::from_str(&s).unwrap();
        assert_eq!(j["ok"], true);
        assert!((j["radius"].as_f64().unwrap() - 5.0).abs() < 1e-9);
        assert!((j["sweep_deg"].as_f64().unwrap() - 180.0).abs() < 1e-6);
        assert!((j["length"].as_f64().unwrap() - std::f64::consts::PI * 5.0).abs() < 1e-9);
    }

    #[test]
    fn polyline_metrics_and_spline() {
        let c = CString::new("0,0;10,0;10,5;0,5").unwrap();
        let p = cad_polyline(c.as_ptr(), 1);
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned();
        cad_free_string(p);
        let j: J = serde_json::from_str(&s).unwrap();
        assert_eq!(j["length"], 30.0);
        assert_eq!(j["area"], 50.0);
        assert_eq!(j["closed"], true);

        let c2 = CString::new("0,0;5,10;10,0").unwrap();
        let p2 = cad_spline(c2.as_ptr(), 0.0);
        let s2 = unsafe { CStr::from_ptr(p2) }.to_str().unwrap().to_owned();
        cad_free_string(p2);
        let j2: J = serde_json::from_str(&s2).unwrap();
        assert_eq!(j2["ok"], true);
        assert!(j2["point"]["y"].as_f64().unwrap().abs() < 1e-9);
    }
}
