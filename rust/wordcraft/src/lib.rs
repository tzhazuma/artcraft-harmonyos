//! C ABI bridge from the OpenHarmony NAPI module to the vendored upstream `wordcraft-doc`
//! crate (upstream storytold/wordcraft v0.22.0): the document model (stories, blocks,
//! paragraphs, runs, tables, styles) plus its edit primitives (insert/remove block, format
//! ranges, paragraph formatting) and word/character counters.
//!
//! The ArkUI page keeps the serialized document (JSON) as its state; every call parses it,
//! runs real upstream model/edit code and returns the new document plus an outline view.
//! Every string returned across the ABI is a heap C string owned by the caller and released
//! with `wc_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use serde_json::{json, Value as Json};
use wordcraft_doc::{
    count_chars, count_chars_no_spaces, count_words, para_block, Align, Block, CharProps, Document, Paragraph, Path, Pos, StoryRef, Table,
};

pub const UPSTREAM_TAG: &str = "v0.22.0";
pub const UPSTREAM_COMMIT: &str = "e059dd7ec2d5477a367195d7789ad085a39a8368";

const CRATES: &[&str] = &["wordcraft-doc", "wordcraft-geom", "craft-codepage", "craft-zip"];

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
        .unwrap_or_else(|_| json!({"ok": false, "error": "panic inside WordCraft document core"}));
    to_c(result.to_string())
}

fn floor_boundary(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn err(msg: impl Into<String>) -> Json {
    json!({"ok": false, "error": msg.into()})
}

fn parse_doc(s: &str) -> Result<Document, String> {
    let mut d: Document = serde_json::from_str(s).map_err(|e| format!("document JSON: {e}"))?;
    d.normalize_runs();
    Ok(d)
}

fn style_name(doc: &Document, id: Option<&str>) -> String {
    match id {
        None => "Normal".to_string(),
        Some(s) => doc.styles.get(s).map(|st| st.name.clone()).unwrap_or_else(|| s.to_string()),
    }
}

fn is_heading_style(id: &str) -> bool {
    id == "Title" || id.starts_with("Heading")
}

fn heading_level(id: &str) -> i64 {
    if id == "Title" {
        return 0;
    }
    id.strip_prefix("Heading").and_then(|n| n.parse::<i64>().ok()).unwrap_or(0)
}

/// First run's direct character properties (true/false only when explicitly set).
fn para_run_summary(p: &Paragraph) -> (i64, i64, i64, i64) {
    // returns (runs, bold(0 unset,1 on,2 off), italic, underline)
    let mut bold = 0i64;
    let mut italic = 0i64;
    let mut underline = 0i64;
    if let Some(r) = p.runs.first() {
        bold = match r.props.bold {
            Some(true) => 1,
            Some(false) => 2,
            None => 0,
        };
        italic = match r.props.italic {
            Some(true) => 1,
            Some(false) => 2,
            None => 0,
        };
        underline = match r.props.underline {
            Some(wordcraft_doc::props::Underline::None) | None => 0,
            Some(_) => 1,
        };
    }
    (p.runs.len() as i64, bold, italic, underline)
}

fn align_name(a: Option<Align>) -> &'static str {
    match a.unwrap_or_default() {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
        Align::Justify => "justify",
        Align::Distribute => "distribute",
    }
}

/// Outline view: one entry per top-level body block plus document statistics computed by the
/// upstream model (`Document::word_count`, `count_chars`, `count_chars_no_spaces`).
fn outline(doc: &Document) -> Json {
    let mut items: Vec<Json> = Vec::new();
    for (i, b) in doc.body.iter().enumerate() {
        match &**b {
            Block::Para(p) => {
                let sid = p.props.style.as_deref();
                let style = sid.unwrap_or("Normal");
                let (runs, bold, italic, underline) = para_run_summary(p);
                let text = p.plain_text();
                items.push(json!({
                    "index": i,
                    "kind": "para",
                    "style": style,
                    "style_name": style_name(doc, sid),
                    "align": align_name(p.props.align),
                    "text": text,
                    "words": count_words(&text),
                    "chars": count_chars(&text),
                    "runs": runs,
                    "bold": bold,
                    "italic": italic,
                    "underline": underline,
                    "heading": is_heading_style(style),
                    "level": heading_level(style),
                }));
            }
            Block::Table(t) => {
                let mut rows: Vec<Json> = Vec::new();
                for r in &t.rows {
                    let cells: Vec<Json> = r
                        .cells
                        .iter()
                        .map(|c| {
                            let txt: Vec<String> = c
                                .blocks
                                .iter()
                                .filter_map(|cb| cb.as_para().map(|p| p.plain_text()))
                                .collect();
                            json!(txt.join("\n"))
                        })
                        .collect();
                    rows.push(Json::Array(cells));
                }
                let text: Vec<String> = t
                    .rows
                    .iter()
                    .map(|r| {
                        r.cells
                            .iter()
                            .map(|c| {
                                c.blocks
                                    .iter()
                                    .filter_map(|cb| cb.as_para().map(|p| p.plain_text()))
                                    .collect::<Vec<_>>()
                                    .join(" ")
                            })
                            .collect::<Vec<_>>()
                            .join(" | ")
                    })
                    .collect();
                let joined = text.join("\n");
                items.push(json!({
                    "index": i,
                    "kind": "table",
                    "style": "TableGrid",
                    "style_name": style_name(doc, Some("TableGrid")),
                    "align": "left",
                    "text": joined,
                    "words": count_words(&joined),
                    "chars": count_chars(&joined),
                    "runs": 0,
                    "bold": 0,
                    "italic": 0,
                    "underline": 0,
                    "heading": false,
                    "level": 0,
                    "rows": rows,
                    "cols": t.rows.first().map(|r| r.cells.len()).unwrap_or(0),
                    "row_count": t.rows.len(),
                }));
            }
        }
    }

    let plain = doc.plain_text(StoryRef::Body);
    let mut style_counts: Vec<(String, i64)> = Vec::new();
    for it in &items {
        let s = it.get("style").and_then(|v| v.as_str()).unwrap_or("Normal").to_string();
        if let Some(e) = style_counts.iter_mut().find(|(k, _)| *k == s) {
            e.1 += 1;
        } else {
            style_counts.push((s, 1));
        }
    }
    let styles: Vec<Json> = style_counts
        .iter()
        .map(|(k, v)| json!({"id": k, "name": style_name(doc, Some(k)), "count": v}))
        .collect();
    let gallery: Vec<Json> = ["Normal", "Title", "Subtitle", "Heading1", "Heading2", "Heading3", "Quote", "IntenseQuote"]
        .iter()
        .filter_map(|id| doc.styles.get(id).map(|s| json!({"id": s.id, "name": s.name})))
        .collect();

    json!({
        "blocks": items,
        "block_count": doc.body.len(),
        "paragraph_count": doc.paragraph_count(),
        "word_count": doc.word_count(),
        "chars": count_chars(&plain),
        "chars_no_spaces": count_chars_no_spaces(&plain),
        "styles": styles,
        "gallery": gallery,
        "plain_text": plain,
        "has_revisions": !doc.revisions.is_empty(),
    })
}

fn reply(doc: &Document) -> Json {
    let doc_json = serde_json::to_string(doc).unwrap_or_else(|_| "{}".to_string());
    json!({"ok": true, "doc": doc_json, "outline": outline(doc)})
}

fn sample_doc() -> Document {
    let mut doc = Document::new();
    doc.body.clear();
    let mut push = |doc: &mut Document, text: &str, style: Option<&str>| {
        let mut p = Paragraph::with_text(text, CharProps::default());
        if let Some(s) = style {
            p.props.style = Some(s.to_string());
        }
        doc.body.push(para_block(p));
    };
    push(&mut doc, "WordCraft on HarmonyOS", Some("Title"));
    push(&mut doc, "A document model driven by the real Rust core", Some("Subtitle"));
    push(&mut doc, "Batch 2 · ArkUI + NAPI + cross-compiled wordcraft-doc", Some("Quote"));
    push(&mut doc, "Tap a block to format it, insert new blocks, and search the document. The outline, word counts and character counts are computed by wordcraft-doc.", Some("Heading1"));
    push(&mut doc, "The document model holds stories, paragraphs, runs, tables, styles, numbering, fields, notes, comments and revisions. Every edit here calls the upstream edit primitives (insert_block, remove_block, format_range, format_paragraphs).", None);
    push(&mut doc, "Formatting and statistics", Some("Heading2"));
    push(&mut doc, "Toggle bold, italic and underline on a paragraph, switch its paragraph style, or change its alignment. The run list is re-split by the core when a character format changes.", None);
    push(&mut doc, "Tables", Some("Heading2"));
    let table = Table {
        props: Default::default(),
        grid: vec![200.0, 200.0],
        rows: vec![
            wordcraft_doc::table::Row {
                props: Default::default(),
                cells: vec![
                    wordcraft_doc::table::Cell::with_text("Feature"),
                    wordcraft_doc::table::Cell::with_text("Upstream API"),
                ],
                controls: Default::default(),
            },
            wordcraft_doc::table::Row {
                props: Default::default(),
                cells: vec![
                    wordcraft_doc::table::Cell::with_text("Outline"),
                    wordcraft_doc::table::Cell::with_text("Document::para_paths"),
                ],
                controls: Default::default(),
            },
            wordcraft_doc::table::Row {
                props: Default::default(),
                cells: vec![
                    wordcraft_doc::table::Cell::with_text("Search"),
                    wordcraft_doc::table::Cell::with_text("Paragraph::plain_text"),
                ],
                controls: Default::default(),
            },
        ],
        controls: Default::default(),
    };
    doc.body.push(Arc::new(Block::Table(table)));
    doc.ensure_nonempty();
    doc
}

// ---------------------------------------------------------------------------------------------
// C ABI

#[no_mangle]
pub extern "C" fn wc_version() -> *mut c_char {
    guard(|| {
        json!({
            "ok": true,
            "bridge": "wordcraft-ohos-bridge",
            "version": env!("CARGO_PKG_VERSION"),
            "upstream": "storytold/wordcraft",
            "upstream_tag": UPSTREAM_TAG,
            "upstream_commit": UPSTREAM_COMMIT,
            "crates": CRATES,
            "styles": ["Normal", "Title", "Subtitle", "Heading1", "Heading2", "Heading3", "Quote", "IntenseQuote"],
            "aligns": ["left", "center", "right", "justify", "distribute"],
        })
    })
}

/// Create the sample document and return `{doc, outline}`.
#[no_mangle]
pub extern "C" fn wc_new_doc() -> *mut c_char {
    guard(|| reply(&sample_doc()))
}

/// Parse `doc_json` and return `{doc, outline}` (normalises runs / repairs the model).
#[no_mangle]
pub extern "C" fn wc_outline(doc_json: *const c_char) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(doc_json);
        match parse_doc(&s) {
            Ok(doc) => reply(&doc),
            Err(e) => err(e),
        }
    })
}

/// Set the paragraph style of the block at `index` (validated against the document style sheet).
#[no_mangle]
pub extern "C" fn wc_set_style(doc_json: *const c_char, index: i32, style_id: *const c_char) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(doc_json);
        let style = cstr_to_string(style_id);
        let mut doc = match parse_doc(&s) {
            Ok(d) => d,
            Err(e) => return err(e),
        };
        if doc.styles.get(&style).is_none() {
            return err(format!("unknown style id: {style}"));
        }
        let i = index.max(0) as usize;
        let Some(block) = doc.body.get(i).cloned() else {
            return err(format!("no block at index {i}"));
        };
        match &*block {
            Block::Para(p) => {
                let mut p = p.clone();
                p.props.style = Some(style);
                p.touch();
                doc.body[i] = para_block(p);
            }
            Block::Table(_) => {
                if style != "TableGrid" {
                    return err("only a paragraph style can be applied to a table");
                }
            }
        }
        reply(&doc)
    })
}

/// Toggle character formatting across the whole paragraph at `index` through
/// `Document::format_range`. Each flag: -1 = leave, 0 = off, 1 = on.
#[no_mangle]
pub extern "C" fn wc_format(
    doc_json: *const c_char,
    index: i32,
    bold: i32,
    italic: i32,
    underline: i32,
) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(doc_json);
        let mut doc = match parse_doc(&s) {
            Ok(d) => d,
            Err(e) => return err(e),
        };
        let i = index.max(0) as usize;
        let Some(block) = doc.body.get(i).cloned() else {
            return err(format!("no block at index {i}"));
        };
        let Block::Para(p) = &*block else {
            return err("character formatting applies to paragraphs");
        };
        let len = p.len();
        let a = Pos::body(i, 0);
        let b = Pos::body(i, len);
        let res = doc.format_range(&a, &b, &|cp: &mut CharProps| {
            if bold >= 0 {
                cp.bold = Some(bold == 1);
            }
            if italic >= 0 {
                cp.italic = Some(italic == 1);
            }
            if underline >= 0 {
                cp.underline = Some(if underline == 1 {
                    wordcraft_doc::props::Underline::Single
                } else {
                    wordcraft_doc::props::Underline::None
                });
            }
        });
        if let Err(e) = res {
            return err(format!("format_range: {e}"));
        }
        doc.normalize_runs();
        reply(&doc)
    })
}

/// Set paragraph alignment at `index` through `Document::format_paragraphs`.
#[no_mangle]
pub extern "C" fn wc_align(doc_json: *const c_char, index: i32, align: *const c_char) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(doc_json);
        let a = cstr_to_string(align).to_ascii_lowercase();
        let al = match a.as_str() {
            "left" => Align::Left,
            "center" => Align::Center,
            "right" => Align::Right,
            "justify" => Align::Justify,
            "distribute" => Align::Distribute,
            _ => return err(format!("unknown alignment: {a}")),
        };
        let mut doc = match parse_doc(&s) {
            Ok(d) => d,
            Err(e) => return err(e),
        };
        let i = index.max(0) as usize;
        let Some(block) = doc.body.get(i).cloned() else {
            return err(format!("no block at index {i}"));
        };
        let Block::Para(p) = &*block else {
            return err("alignment applies to paragraphs");
        };
        let len = p.len();
        let from = Pos::body(i, 0);
        let to = Pos::body(i, len);
        if let Err(e) = doc.format_paragraphs(&from, &to, &|pp: &mut wordcraft_doc::ParaProps| {
            pp.align = Some(al);
        }) {
            return err(format!("format_paragraphs: {e}"));
        }
        reply(&doc)
    })
}

/// Insert a new block before `at` via `Document::insert_block`.
/// `kind` is one of: para, heading1, heading2, heading3, title, subtitle, quote, table.
#[no_mangle]
pub extern "C" fn wc_insert(doc_json: *const c_char, at: i32, kind: *const c_char, text: *const c_char) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(doc_json);
        let kind = cstr_to_string(kind).to_ascii_lowercase();
        let text = cstr_to_string(text);
        let mut doc = match parse_doc(&s) {
            Ok(d) => d,
            Err(e) => return err(e),
        };
        let i = (at.max(0) as usize).min(doc.body.len());
        let block: Block = match kind.as_str() {
            "para" | "paragraph" | "body" => {
                let mut p = Paragraph::with_text(&text, CharProps::default());
                p.props.style = Some("Normal".into());
                Block::Para(p)
            }
            "heading1" | "heading2" | "heading3" | "title" | "subtitle" | "quote" | "intensequote" => {
                let sid = match kind.as_str() {
                    "heading1" => "Heading1",
                    "heading2" => "Heading2",
                    "heading3" => "Heading3",
                    "title" => "Title",
                    "subtitle" => "Subtitle",
                    "quote" => "Quote",
                    _ => "IntenseQuote",
                };
                if doc.styles.get(sid).is_none() {
                    return err(format!("style {sid} missing from style sheet"));
                }
                let mut p = Paragraph::with_text(&text, CharProps::default());
                p.props.style = Some(sid.to_string());
                Block::Para(p)
            }
            "table" => {
                // text is "a|b;c|d" -> rows separated by ';', cells by '|'
                let rows: Vec<wordcraft_doc::table::Row> = text
                    .split(';')
                    .filter(|r| !r.trim().is_empty())
                    .map(|r| wordcraft_doc::table::Row {
                        props: Default::default(),
                        cells: r
                            .split('|')
                            .map(|c| wordcraft_doc::table::Cell::with_text(c.trim()))
                            .collect(),
                        controls: Default::default(),
                    })
                    .collect();
                if rows.is_empty() {
                    return err("table text is empty (want rows 'a|b;c|d')");
                }
                let cols = rows.iter().map(|r| r.cells.len()).max().unwrap_or(1);
                if cols > 8 || rows.len() > 12 {
                    return err("table too large for this demo (max 8 cols, 12 rows)");
                }
                Block::Table(Table {
                    props: Default::default(),
                    grid: vec![300.0; cols],
                    rows,
                    controls: Default::default(),
                })
            }
            _ => return err(format!("unknown block kind: {kind}")),
        };
        if let Err(e) = doc.insert_block(StoryRef::Body, &Path::top(i), block) {
            return err(format!("insert_block: {e}"));
        }
        reply(&doc)
    })
}

/// Remove the block at `index` via `Document::remove_block` (the model keeps at least one
/// paragraph in the story).
#[no_mangle]
pub extern "C" fn wc_delete(doc_json: *const c_char, index: i32) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(doc_json);
        let mut doc = match parse_doc(&s) {
            Ok(d) => d,
            Err(e) => return err(e),
        };
        let i = index.max(0) as usize;
        if i >= doc.body.len() {
            return err(format!("no block at index {i}"));
        }
        if let Err(e) = doc.remove_block(StoryRef::Body, &Path::top(i)) {
            return err(format!("remove_block: {e}"));
        }
        reply(&doc)
    })
}

/// Case-insensitive search over the body paragraphs; returns match positions (byte offsets in
/// the paragraph's UTF-8 text) so the ArkUI page can highlight them.
#[no_mangle]
pub extern "C" fn wc_search(doc_json: *const c_char, query: *const c_char) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(doc_json);
        let q = cstr_to_string(query);
        let doc = match parse_doc(&s) {
            Ok(d) => d,
            Err(e) => return err(e),
        };
        if q.is_empty() {
            return json!({"ok": true, "query": "", "matches": [], "count": 0});
        }
        let needle = q.to_lowercase();
        let mut matches: Vec<Json> = Vec::new();
        for (i, b) in doc.body.iter().enumerate() {
            if let Block::Para(p) = &**b {
                let text = p.plain_text();
                // lowercased haystack with a byte-offset map back into the original text
                let mut hay = String::new();
                let mut map: Vec<(usize, usize)> = Vec::new();
                for (bi, ch) in text.char_indices() {
                    for lc in ch.to_lowercase() {
                        let start = hay.len();
                        hay.push(lc);
                        map.push((start, bi));
                    }
                }
                let mut from = 0usize;
                while let Some(pos) = hay[from..].find(&needle) {
                    let hstart = from + pos;
                    let hend = hstart + needle.len();
                    let bstart = map.get(hstart).map(|m| m.1).unwrap_or(text.len());
                    let bend = if hend < map.len() { map[hend].1 } else { text.len() };
                    // clamp to char boundaries
                    let bstart = floor_boundary(&text, bstart);
                    let bend = floor_boundary(&text, bend);
                    matches.push(json!({
                        "block": i,
                        "start": bstart,
                        "end": bend,
                        "text": &text[bstart..bend],
                        "word_index": count_words(&text[..bstart]),
                    }));
                    from = hend.max(hstart + 1).min(hay.len());
                    if from >= hay.len() {
                        break;
                    }
                    while from < hay.len() && !hay.is_char_boundary(from) {
                        from += 1;
                    }
                }
            }
        }
        json!({"ok": true, "query": q, "count": matches.len(), "matches": matches})
    })
}

/// Save the serialized document to a file (the ArkUI page passes `context.filesDir + name`).
#[no_mangle]
pub extern "C" fn wc_save(doc_json: *const c_char, path: *const c_char) -> *mut c_char {
    guard(|| {
        let s = cstr_to_string(doc_json);
        let path = cstr_to_string(path);
        let doc = match parse_doc(&s) {
            Ok(d) => d,
            Err(e) => return err(e),
        };
        match serde_json::to_string(&doc) {
            Ok(out) => match std::fs::write(&path, out.as_bytes()) {
                Ok(()) => json!({"ok": true, "path": path, "bytes": out.len(), "words": doc.word_count()}),
                Err(e) => err(format!("write {path}: {e}")),
            },
            Err(e) => err(format!("serialize: {e}")),
        }
    })
}

/// Load a saved document from `path` and return `{doc, outline}`.
#[no_mangle]
pub extern "C" fn wc_load(path: *const c_char) -> *mut c_char {
    guard(|| {
        let path = cstr_to_string(path);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => return err(format!("read {path}: {e}")),
        };
        match parse_doc(&text) {
            Ok(doc) => reply(&doc),
            Err(e) => err(e),
        }
    })
}

/// Release a string returned by any `wc_*` function.
#[no_mangle]
pub extern "C" fn wc_free_string(s: *mut c_char) {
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
        let p = catch_unwind(AssertUnwindSafe(f)).unwrap();
        let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        unsafe { wc_free_string(p) };
        serde_json::from_str(&s).unwrap()
    }

    fn doc_of(v: &Json) -> String {
        v["doc"].as_str().unwrap().to_string()
    }

    #[test]
    fn sample_document_word_count_and_outline() {
        let v = call(|| wc_new_doc());
        assert_eq!(v["ok"], true);
        let o = &v["outline"];
        assert!(o["paragraph_count"].as_u64().unwrap() >= 6);
        assert_eq!(o["blocks"][0]["style"], "Title");
        assert_eq!(o["blocks"][0]["heading"], true);
        assert_eq!(o["blocks"][0]["level"], 0);
        assert_eq!(o["blocks"][3]["level"], 1);
        assert!(o["word_count"].as_u64().unwrap() > 50);
        let blocks = o["blocks"].as_array().unwrap();
        let table = blocks.iter().find(|b| b["kind"] == "table").expect("sample has a table block");
        assert_eq!(table["row_count"], 3);
        assert_eq!(table["cols"], 2);
        // the model keeps a trailing paragraph after a table
        assert_eq!(blocks.last().unwrap()["kind"], "para");
    }

    #[test]
    fn insert_style_and_delete_roundtrip() {
        let v = call(|| wc_new_doc());
        let doc = doc_of(&v);
        let n = v["outline"]["block_count"].as_u64().unwrap();
        let cdoc = CString::new(doc.clone()).unwrap();
        let ckind = CString::new("heading2").unwrap();
        let ctext = CString::new("Inserted by the Rust core").unwrap();
        let v2 = call(|| wc_insert(cdoc.as_ptr(), 1, ckind.as_ptr(), ctext.as_ptr()));
        assert_eq!(v2["ok"], true, "{v2}");
        assert_eq!(v2["outline"]["block_count"].as_u64().unwrap(), n + 1);
        assert_eq!(v2["outline"]["blocks"][1]["text"], "Inserted by the Rust core");
        assert_eq!(v2["outline"]["blocks"][1]["style"], "Heading2");
        let doc2 = doc_of(&v2);
        let cdoc2 = CString::new(doc2).unwrap();
        let cstyle = CString::new("Quote").unwrap();
        let v3 = call(|| wc_set_style(cdoc2.as_ptr(), 1, cstyle.as_ptr()));
        assert_eq!(v3["outline"]["blocks"][1]["style"], "Quote");
        let doc3 = doc_of(&v3);
        let cdoc3 = CString::new(doc3).unwrap();
        let v4 = call(|| wc_delete(cdoc3.as_ptr(), 1));
        assert_eq!(v4["outline"]["block_count"].as_u64().unwrap(), n);
    }

    #[test]
    fn format_and_align_use_edit_primitives() {
        let v = call(|| wc_new_doc());
        let doc = CString::new(doc_of(&v)).unwrap();
        // bold + italic on block 4 (a Normal paragraph)
        let v2 = call(|| wc_format(doc.as_ptr(), 4, 1, 1, -1));
        assert_eq!(v2["ok"], true, "{v2}");
        assert_eq!(v2["outline"]["blocks"][4]["bold"], 1);
        assert_eq!(v2["outline"]["blocks"][4]["italic"], 1);
        assert!(v2["outline"]["blocks"][4]["runs"].as_u64().unwrap() >= 1);
        let doc2 = CString::new(doc_of(&v2)).unwrap();
        let c = CString::new("center").unwrap();
        let v3 = call(|| wc_align(doc2.as_ptr(), 4, c.as_ptr()));
        assert_eq!(v3["outline"]["blocks"][4]["align"], "center");
        let doc3 = CString::new(doc_of(&v3)).unwrap();
        let v4 = call(|| wc_format(doc3.as_ptr(), 4, 2, 2, 0));
        assert_eq!(v4["outline"]["blocks"][4]["bold"], 2);
        assert_eq!(v4["outline"]["blocks"][4]["italic"], 2);
        assert_eq!(v4["outline"]["blocks"][4]["underline"], 0);
    }

    #[test]
    fn search_finds_all_occurrences() {
        let v = call(|| wc_new_doc());
        let doc = CString::new(doc_of(&v)).unwrap();
        let q = CString::new("document").unwrap();
        let r = call(|| wc_search(doc.as_ptr(), q.as_ptr()));
        assert_eq!(r["ok"], true);
        assert!(r["count"].as_u64().unwrap() >= 3, "{r}");
        for m in r["matches"].as_array().unwrap() {
            assert_eq!(m["text"].as_str().unwrap().to_lowercase(), "document");
        }
    }

    #[test]
    fn table_insert_and_bad_inputs() {
        let v = call(|| wc_new_doc());
        let doc = CString::new(doc_of(&v)).unwrap();
        let k = CString::new("table").unwrap();
        let t = CString::new("A|B;C|D").unwrap();
        let v2 = call(|| wc_insert(doc.as_ptr(), 0, k.as_ptr(), t.as_ptr()));
        assert_eq!(v2["ok"], true, "{v2}");
        assert_eq!(v2["outline"]["blocks"][0]["kind"], "table");
        assert_eq!(v2["outline"]["blocks"][0]["row_count"], 2);
        let cstyle = CString::new("Nope").unwrap();
        let v3 = call(|| wc_set_style(doc.as_ptr(), 1, cstyle.as_ptr()));
        assert_eq!(v3["ok"], false);
    }
}
