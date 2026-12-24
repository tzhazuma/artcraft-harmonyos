//! C ABI bridge from the OpenHarmony NAPI module to the vendored upstream GridCraft crates
//! (gridcraft-core / formula / functions / numfmt / model / calc, upstream storytold/gridcraft v0.20.0).
//!
//! Every string returned across the ABI is a heap C string owned by the caller and released
//! with `gc_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

use gridcraft_core::{CellRef, DateSystem, Value};
use gridcraft_model::Workbook;
use serde_json::{json, Value as Json};

pub const UPSTREAM_TAG: &str = "v0.20.0";

/// Evaluation context far away from the cells a user normally fills in.
fn eval_at() -> CellRef {
    CellRef::new(99, 25)
}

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
        json!({"ok": false, "error": "panic inside GridCraft core"})
    });
    to_c(result.to_string())
}

/// Builds a workbook with one sheet and fills `A1=10\nB2=hello` style cell inputs through the
/// upstream typed-input parser (`gridcraft_core::parse::parse_input`).
fn workbook_from_cells(cells: &str) -> (Workbook, usize) {
    let mut wb = Workbook::new();
    let mut filled = 0usize;
    let sheet = wb.sheet_mut(0).expect("Workbook::new always has Sheet1");
    for line in cells.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((addr, text)) = line.split_once('=') else {
            continue;
        };
        let Some(cref) = CellRef::parse(addr.trim()) else {
            continue;
        };
        let parsed = gridcraft_core::parse::parse_input(text, DateSystem::D1900);
        sheet.set_value(cref, parsed.value);
        filled += 1;
    }
    (wb, filled)
}

fn value_to_json(v: &Value) -> Json {
    match v {
        Value::Empty => json!({"kind": "empty", "display": ""}),
        Value::Number(n) => json!({"kind": "number", "number": n, "display": v.display()}),
        Value::Text(s) => json!({"kind": "text", "text": s.as_ref(), "display": v.display()}),
        Value::Bool(b) => json!({"kind": "bool", "bool": b, "display": v.display()}),
        Value::Error(e) => json!({"kind": "error", "error": e.as_str(), "display": e.as_str()}),
        Value::Array(a) => {
            let rows: Vec<Vec<Json>> = (0..a.rows)
                .map(|r| {
                    (0..a.cols)
                        .map(|c| {
                            let item = a.data.get(r * a.cols + c).cloned().unwrap_or_default();
                            json!({"display": item.display(), "value": value_to_json(&item)})
                        })
                        .collect()
                })
                .collect();
            json!({"kind": "array", "rows": a.rows, "cols": a.cols, "grid": rows, "display": v.display()})
        }
    }
}

fn eval_impl(cells: &str, formula: &str) -> Json {
    let (wb, filled) = workbook_from_cells(cells);
    let body = formula.trim();
    let body = body.strip_prefix('=').unwrap_or(body);
    if body.is_empty() {
        return json!({"ok": false, "error": "empty formula"});
    }
    match gridcraft_formula::parse(body) {
        Err(e) => json!({
            "ok": false,
            "error": format!("syntax error: {} (at character {})", e.msg, e.pos),
            "cells": filled,
        }),
        Ok(expr) => {
            let value = gridcraft_calc::evaluate_expr(&wb, 0, eval_at(), &expr);
            let mut out = value_to_json(&value);
            let obj = out.as_object_mut().expect("value_to_json returns an object");
            obj.insert("ok".into(), json!(true));
            obj.insert("cells".into(), json!(filled));
            obj.insert("normalized".into(), json!(gridcraft_formula::print(&expr)));
            out
        }
    }
}

fn parse_impl(formula: &str) -> Json {
    let body = formula.trim();
    let body = body.strip_prefix('=').unwrap_or(body);
    match gridcraft_formula::parse(body) {
        Err(e) => json!({"ok": false, "error": format!("{} (at character {})", e.msg, e.pos)}),
        Ok(expr) => {
            let mut nodes = 0usize;
            let mut calls: Vec<String> = Vec::new();
            let mut refs: Vec<String> = Vec::new();
            expr.walk(&mut |node| {
                nodes += 1;
                match node {
                    gridcraft_formula::Expr::Call(name, _) => {
                        if !calls.iter().any(|c| c == name) {
                            calls.push(name.clone());
                        }
                    }
                    gridcraft_formula::Expr::Ref(r) => refs.push(gridcraft_formula::printer::reference_a1(r)),
                    _ => {}
                }
            });
            json!({
                "ok": true,
                "normalized": gridcraft_formula::print(&expr),
                "nodes": nodes,
                "calls": calls,
                "refs": refs,
            })
        }
    }
}

fn format_impl(code: &str, value: f64) -> Json {
    let nf = gridcraft_numfmt::NumberFormat::parse(code);
    let formatted = gridcraft_numfmt::format_value(&Value::number(value), &nf, DateSystem::D1900);
    json!({
        "ok": true,
        "code": nf.code(),
        "text": formatted.text,
        "numeric": formatted.numeric,
        "is_date": nf.is_date(),
    })
}

fn functions_impl(query: &str) -> Json {
    let q = query.trim().to_uppercase();
    let mut items: Vec<Json> = Vec::new();
    let mut total = 0usize;
    for spec in gridcraft_functions::all() {
        total += 1;
        if !q.is_empty() && !spec.name.contains(&q) {
            continue;
        }
        if items.len() >= 300 {
            continue;
        }
        items.push(json!({
            "name": spec.name,
            "signature": spec.signature,
            "description": spec.description,
            "category": format!("{:?}", spec.category),
            "min_args": spec.min_args,
            "max_args": if spec.max_args == usize::MAX { 0 } else { spec.max_args },
        }));
    }
    json!({"ok": true, "total": total, "matches": items})
}

fn version_json() -> Json {
    json!({
        "ok": true,
        "bridge": "gridcraft-ohos-bridge",
        "version": env!("CARGO_PKG_VERSION"),
        "upstream": format!("storytold/gridcraft {UPSTREAM_TAG}"),
        "crates": ["gridcraft-core", "gridcraft-formula", "gridcraft-functions", "gridcraft-numfmt", "gridcraft-model", "gridcraft-math", "gridcraft-calc"],
    })
}

/// Releases a string returned by any `gc_*` function.
#[no_mangle]
pub extern "C" fn gc_free_string(p: *mut c_char) {
    if !p.is_null() {
        unsafe {
            drop(CString::from_raw(p));
        }
    }
}

/// Core/bridge version and vendored crate list (JSON).
#[no_mangle]
pub extern "C" fn gc_version() -> *mut c_char {
    guard(version_json)
}

/// Evaluates `formula` against a workbook whose cells come from `cells`
/// (`A1=10\nB1=2.5\nA2=hello`, newline separated; pass NULL/empty for none).
/// Returns JSON with `kind`, `display`, typed value and the normalized formula.
#[no_mangle]
pub extern "C" fn gc_eval(cells: *const c_char, formula: *const c_char) -> *mut c_char {
    let cells = cstr_to_string(cells);
    let formula = cstr_to_string(formula);
    guard(move || eval_impl(&cells, &formula))
}

/// Parses `formula` with gridcraft-formula, returns the printed canonical form, AST node count,
/// called function names and referenced cells.
#[no_mangle]
pub extern "C" fn gc_parse(formula: *const c_char) -> *mut c_char {
    let formula = cstr_to_string(formula);
    guard(move || parse_impl(&formula))
}

/// Formats `value` with an Excel number-format code through gridcraft-numfmt.
#[no_mangle]
pub extern "C" fn gc_format(code: *const c_char, value: f64) -> *mut c_char {
    let code = cstr_to_string(code);
    guard(move || format_impl(&code, value))
}

/// Searches the worksheet function catalog (`gridcraft_functions::all()`); empty/NULL query
/// returns the first 300 functions.
#[no_mangle]
pub extern "C" fn gc_functions(query: *const c_char) -> *mut c_char {
    let query = cstr_to_string(query);
    guard(move || functions_impl(&query))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value as J;

    fn call_eval(cells: &str, formula: &str) -> J {
        let c = CString::new(cells).unwrap();
        let f = CString::new(formula).unwrap();
        let p = gc_eval(c.as_ptr(), f.as_ptr());
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned();
        gc_free_string(p);
        serde_json::from_str(&s).unwrap()
    }

    #[test]
    fn evaluates_arithmetic_and_functions() {
        let r = call_eval("", "=SUM(1,2,3)*4");
        assert_eq!(r["ok"], true);
        assert_eq!(r["kind"], "number");
        assert_eq!(r["number"], 24.0);
        assert_eq!(r["display"], "24");
        assert_eq!(r["normalized"], "SUM(1,2,3)*4");
    }

    #[test]
    fn evaluates_cell_references_and_text() {
        let r = call_eval("A1=10\nB1=2.5\nA2=hello", "=IF(A1>5, UPPER(A2), \"no\") & \"!\"");
        assert_eq!(r["ok"], true);
        assert_eq!(r["kind"], "text");
        assert_eq!(r["text"], "HELLO!");
        let sum = call_eval("A1=10\nB1=2.5", "=A1+B1");
        assert_eq!(sum["number"], 12.5);
    }

    #[test]
    fn reports_errors() {
        let div = call_eval("", "=1/0");
        assert_eq!(div["kind"], "error");
        assert_eq!(div["error"], "#DIV/0!");
        let bad = call_eval("", "=SUM(");
        assert_eq!(bad["ok"], false);
    }

    #[test]
    fn formats_numbers() {
        let code = CString::new("#,##0.00").unwrap();
        let p = gc_format(code.as_ptr(), 1234567.891);
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned();
        gc_free_string(p);
        let j: J = serde_json::from_str(&s).unwrap();
        assert_eq!(j["text"], "1,234,567.89");
    }

    #[test]
    fn lists_functions() {
        let q = CString::new("vlookup").unwrap();
        let p = gc_functions(q.as_ptr());
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned();
        gc_free_string(p);
        let j: J = serde_json::from_str(&s).unwrap();
        assert_eq!(j["matches"][0]["name"], "VLOOKUP");
    }
}
