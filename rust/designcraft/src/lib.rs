//! C ABI bridge from the OpenHarmony NAPI module to upstream DesignCraft crates
//! (storytold/designcraft v0.23.0): `designcraft-color` (Color::rgb8 / from_hex / to_hex /
//! complement / invert / lerp / to_hsb / from_hsb) and `designcraft-geom` (kurbo Affine, Rect,
//! Point, BezPath, Size re-exported by DesignCraft).
//!
//! `dc_layout` builds a grid/artboard layout (columns, rows, margin, gutter, corner radius,
//! rotation) with `designcraft_geom::Rect`, transforms every card with `Affine` and colours it
//! through `designcraft_color::Color::lerp`; `dc_palette` derives a harmony swatch set.
//!
//! All returned strings are heap C strings released with `dc_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

use serde_json::{json, Value as Json};

use designcraft_color::Color;
use designcraft_geom::{Affine, BezPath, Point, Rect, Shape, Vec2};

pub const UPSTREAM_TAG: &str = "v0.23.0";
pub const UPSTREAM_COMMIT: &str = "designcraft-v0.23.0";

const CRATES: &[&str] = &["designcraft-color", "designcraft-geom"];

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

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn arg_f(v: &Json, key: &str, def: f64) -> f64 {
    v.get(key).and_then(|x| x.as_f64()).unwrap_or(def)
}

fn arg_s(v: &Json, key: &str, def: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or(def).to_string()
}

fn as_u8(c: Color) -> [u8; 3] {
    let [r, g, b, _] = c.to_rgba8(1.0);
    [r, g, b]
}

fn hex_of(c: Color) -> String {
    let [r, g, b] = as_u8(c);
    Color::rgb8(r, g, b).to_hex()
}

fn parse(s: &str) -> Color {
    Color::from_hex(s).unwrap_or_else(|| Color::rgb(0.2, 0.4, 0.9))
}

fn finish(path: &BezPath) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for el in path.elements() {
        match el {
            designcraft_geom::PathEl::MoveTo(p) | designcraft_geom::PathEl::LineTo(p) => out.push([r2(p.x), r2(p.y)]),
            designcraft_geom::PathEl::QuadTo(_, p) | designcraft_geom::PathEl::CurveTo(_, _, p) => out.push([r2(p.x), r2(p.y)]),
            _ => {}
        }
    }
    out
}

fn layout(args: &Json) -> Json {
    let aw = arg_f(args, "artboard_w", 360.0).clamp(120.0, 1600.0);
    let ah = arg_f(args, "artboard_h", 240.0).clamp(120.0, 1600.0);
    let cols = arg_f(args, "cols", 3.0).clamp(1.0, 12.0) as usize;
    let rows = arg_f(args, "rows", 2.0).clamp(1.0, 12.0) as usize;
    let margin = arg_f(args, "margin", 16.0).clamp(0.0, 120.0);
    let gutter = arg_f(args, "gutter", 8.0).clamp(0.0, 80.0);
    let col_span = arg_f(args, "span", 1.0).clamp(1.0, cols as f64) as usize;
    let rotation = arg_f(args, "rotation", 0.0);
    let scale = arg_f(args, "scale", 1.0).clamp(0.3, 2.0);
    let shape = arg_s(args, "shape", "rounded");
    let base_hex = arg_s(args, "color", "#3b82f6");
    let end_hex = arg_s(args, "color_end", "#22d3ee");
    let artboard = arg_s(args, "artboard", "square");

    // artboard crop (square / 4:3 / 16:9) derived from the nominal size
    let (bw, bh) = match artboard.as_str() {
        "wide" => (ah * 16.0 / 9.0, ah),
        "classic" => (ah * 4.0 / 3.0, ah),
        _ => (ah, ah),
    };
    let board = Rect::new(0.0, 0.0, bw, bh);
    let inner = Rect::new(margin, margin, bw - margin, bh - margin);

    let cw = (inner.width() - (cols - 1) as f64 * gutter) / cols as f64;
    let ch = (inner.height() - (rows - 1) as f64 * gutter) / rows as f64;

    let base = parse(&base_hex);
    let end = parse(&end_hex);
    let center = board.center();
    let spin = Affine::translate(Vec2::new(center.x, center.y))
        * Affine::rotate(rotation.to_radians())
        * Affine::scale(scale)
        * Affine::translate(Vec2::new(-center.x, -center.y));

    let mut items = Vec::new();
    let mut total = 0usize;
    let mut cursor = Point::new(inner.x0, inner.y0);
    let mut row = 0usize;
    let mut col = 0usize;
    while row < rows {
        let span = col_span.min(cols - col);
        let w = cw * span as f64 + gutter * (span - 1) as f64;
        let r = Rect::new(cursor.x, cursor.y, cursor.x + w, cursor.y + ch);
        let t = if total == 0 { 0.0 } else { (total as f64) / ((cols * rows).max(1) as f64 - 1.0).max(1.0) };
        let fill = base.lerp(&end, (t as f32).clamp(0.0, 1.0));
        let mut path = BezPath::new();
        let corner = match shape.as_str() {
            "rect" => 0.0,
            "pill" => ch.min(w) / 2.0,
            _ => (ch.min(w) * 0.12).min(10.0),
        };
        let r = spin * r;
        if shape == "ellipse" {
            // 4 cubic segments through the bounding ellipse
            let (cx, cy) = (r.center().x, r.center().y);
            let (rx, ry) = (r.width() / 2.0, r.height() / 2.0);
            let k = 0.5523;
            path.move_to(spin * Point::new(cx, cy - ry));
            path.curve_to(spin * Point::new(cx + rx * k, cy - ry), spin * Point::new(cx + rx, cy - ry * k), spin * Point::new(cx + rx, cy));
            path.curve_to(spin * Point::new(cx + rx, cy + ry * k), spin * Point::new(cx + rx * k, cy + ry), spin * Point::new(cx, cy + ry));
            path.curve_to(spin * Point::new(cx - rx * k, cy + ry), spin * Point::new(cx - rx, cy + ry * k), spin * Point::new(cx - rx, cy));
            path.curve_to(spin * Point::new(cx - rx, cy - ry * k), spin * Point::new(cx - rx * k, cy - ry), spin * Point::new(cx, cy - ry));
            path.close_path();
        } else if corner > 0.0 {
            let c = corner.min(r.width() / 2.0).min(r.height() / 2.0);
            let (x0, y0, x1, y1) = (r.x0, r.y0, r.x1, r.y1);
            let k = 0.5523 * c;
            path.move_to(spin * Point::new(x0 + c, y0));
            path.line_to(spin * Point::new(x1 - c, y0));
            path.curve_to(spin * Point::new(x1 - c + k, y0), spin * Point::new(x1, y0 + c - k), spin * Point::new(x1, y0 + c));
            path.line_to(spin * Point::new(x1, y1 - c));
            path.curve_to(spin * Point::new(x1, y1 - c + k), spin * Point::new(x1 - c + k, y1), spin * Point::new(x1 - c, y1));
            path.line_to(spin * Point::new(x0 + c, y1));
            path.curve_to(spin * Point::new(x0 + c - k, y1), spin * Point::new(x0, y1 - c + k), spin * Point::new(x0, y1 - c));
            path.line_to(spin * Point::new(x0, y0 + c));
            path.curve_to(spin * Point::new(x0, y0 + c - k), spin * Point::new(x0 + c - k, y0), spin * Point::new(x0 + c, y0));
            path.close_path();
        } else {
            path.move_to(spin * Point::new(r.x0, r.y0));
            path.line_to(spin * Point::new(r.x1, r.y0));
            path.line_to(spin * Point::new(r.x1, r.y1));
            path.line_to(spin * Point::new(r.x0, r.y1));
            path.close_path();
        }
        let bbox = path.bounding_box();
        items.push(json!({
            "index": total,
            "row": row,
            "col": col,
            "span": span,
            "rect": {"x": r2(r.x0), "y": r2(r.y0), "w": r2(r.width()), "h": r2(r.height())},
            "bbox": {"x": r2(bbox.x0), "y": r2(bbox.y0), "w": r2(bbox.width()), "h": r2(bbox.height())},
            "outline": finish(&path),
            "fill": hex_of(fill),
            "rgb": as_u8(fill),
            "hsb": {
                "h": r2(fill.to_hsb()[0] as f64),
                "s": r2(fill.to_hsb()[1] as f64),
                "b": r2(fill.to_hsb()[2] as f64)
            }
        }));
        total += 1;
        col += span;
        if col >= cols {
            col = 0;
            row += 1;
            cursor = Point::new(inner.x0, inner.y0 + (ch + gutter) * row as f64);
        } else {
            cursor = Point::new(cursor.x + w + gutter, cursor.y);
        }
    }

    let guides = vec![
        json!({"name": "margin", "x": r2(inner.x0), "y": r2(inner.y0), "w": r2(inner.width()), "h": r2(inner.height())}),
        json!({"name": "center-x", "x": r2(center.x), "y": r2(board.y0), "w": 0.0, "h": r2(board.height())}),
        json!({"name": "center-y", "x": r2(board.x0), "y": r2(center.y), "w": r2(board.width()), "h": 0.0}),
    ];

    json!({
        "ok": true,
        "tag": UPSTREAM_TAG,
        "artboard": {"name": artboard, "w": r2(bw), "h": r2(bh)},
        "grid": {"cols": cols, "rows": rows, "margin": margin, "gutter": gutter, "cell_w": r2(cw), "cell_h": r2(ch), "span": col_span},
        "items": items,
        "guides": guides,
        "bounds": {"x": r2(board.x0), "y": r2(board.y0), "w": r2(board.width()), "h": r2(board.height())},
        "hex": {"base": hex_of(base), "end": hex_of(end), "complement": hex_of(base.complement())},
        "via": ["designcraft_geom::{Rect, Affine, BezPath, Point, Shape::bounding_box}", "designcraft_color::Color::{lerp, to_rgb8_as_rgba, from_hex, to_hex}"]
    })
}

fn palette(args: &Json) -> Json {
    let base = parse(&arg_s(args, "color", "#3b82f6"));
    let count = arg_f(args, "count", 6.0).clamp(2.0, 12.0) as usize;
    let mut swatches = Vec::new();
    let comp = base.complement();
    let inv = base.invert();
    let mut hsb = base.to_hsb();
    for i in 0..count {
        let c = match i % 4 {
            0 => base,
            1 => comp,
            2 => inv,
            _ => {
                hsb[0] = (hsb[0] + 30.0) % 360.0;
                Color::from_hsb(hsb[0], hsb[1], hsb[2])
            }
        };
        swatches.push(json!({
            "index": i,
            "hex": hex_of(c),
            "rgb": as_u8(c),
            "hsb": [r2(c.to_hsb()[0] as f64), r2(c.to_hsb()[1] as f64), r2(c.to_hsb()[2] as f64)],
            "model": c.model_name()
        }));
    }
    json!({
        "ok": true,
        "base": hex_of(base),
        "complement": hex_of(comp),
        "invert": hex_of(inv),
        "swatches": swatches,
        "via": "designcraft_color::Color::{complement, invert, from_hsb, to_hsb, to_hex}"
    })
}

#[no_mangle]
pub extern "C" fn dc_version() -> *mut c_char {
    to_c(
        json!({
            "ok": true,
            "bridge": "designcraft-ohos-bridge",
            "version": env!("CARGO_PKG_VERSION"),
            "upstream_tag": UPSTREAM_TAG,
            "upstream_commit": UPSTREAM_COMMIT,
            "crates": CRATES,
            "core": "designcraft-color + designcraft-geom"
        })
        .to_string(),
    )
}

#[no_mangle]
pub extern "C" fn dc_catalog() -> *mut c_char {
    let swatches: Vec<Json> = ["#3b82f6", "#ef4444", "#10b981", "#f59e0b", "#8b5cf6", "#ec4899", "#0f172a"]
        .iter()
        .map(|h| json!({"hex": hex_of(parse(h)), "rgb": as_u8(parse(h))}))
        .collect();
    to_c(
        json!({
            "ok": true,
            "shapes": ["rounded", "rect", "pill", "ellipse"],
            "artboards": ["square", "classic", "wide"],
            "swatches": swatches,
            "slider_hints": {
                "cols": [1, 8, 1], "rows": [1, 6, 1], "span": [1, 4, 1], "margin": [0, 48, 1],
                "gutter": [0, 24, 1], "rotation": [-45, 45, 1], "scale": [0.5, 1.6, 0.05]
            }
        })
        .to_string(),
    )
}

#[no_mangle]
pub extern "C" fn dc_layout(args_json: *const c_char) -> *mut c_char {
    let text = cstr_to_string(args_json);
    let out = catch_unwind(AssertUnwindSafe(|| {
        let v: Json = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
        layout(&v)
    }))
    .unwrap_or_else(|_| json!({"ok": false, "error": "panic in layout bridge"}));
    to_c(out.to_string())
}

#[no_mangle]
pub extern "C" fn dc_palette(args_json: *const c_char) -> *mut c_char {
    let text = cstr_to_string(args_json);
    let out = catch_unwind(AssertUnwindSafe(|| {
        let v: Json = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
        palette(&v)
    }))
    .unwrap_or_else(|_| json!({"ok": false, "error": "panic in palette bridge"}));
    to_c(out.to_string())
}

#[no_mangle]
pub extern "C" fn dc_free_string(s: *mut c_char) {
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
    fn layout_builds_grid_cards() {
        let r = layout(&json!({"cols": 3, "rows": 2, "artboard": "square", "artboard_h": 240}));
        assert_eq!(r["items"].as_array().unwrap().len(), 6);
        assert_eq!(r["grid"]["cols"].as_u64().unwrap(), 3);
        assert!(r["items"][0]["outline"].as_array().unwrap().len() >= 4);
    }

    #[test]
    fn span_merges_columns() {
        let r = layout(&json!({"cols": 3, "rows": 1, "span": 2}));
        let items = r["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["span"].as_u64().unwrap(), 2);
        assert!(items[0]["rect"]["w"].as_f64().unwrap() > items[1]["rect"]["w"].as_f64().unwrap());
    }

    #[test]
    fn palette_uses_complement_and_invert() {
        let r = palette(&json!({"color": "#3b82f6", "count": 4}));
        assert_eq!(r["swatches"].as_array().unwrap().len(), 4);
        assert_ne!(r["base"], r["complement"]);
        assert_ne!(r["base"], r["invert"]);
    }

    #[test]
    fn rounded_shape_has_curves_and_rotates() {
        let r = layout(&json!({"shape": "rounded", "rotation": 15.0}));
        assert!(r["items"][0]["outline"].as_array().unwrap().len() > 4);
    }
}
