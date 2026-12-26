//! Headless GPU stage rendering through upstream `anicraft-gpu` (wgpu 30 compute pipeline:
//! tile-binned analytic coverage). No window surface is needed: the frame is rendered into an
//! offscreen wgpu texture and read back as premultiplied RGBA8, which ArkUI shows as a PixelMap.
//! Every failure is returned as JSON to ArkTS so the page can fall back to the CPU vector path.

use std::ffi::CString;
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, OnceLock, PoisonError};

use anicraft_doc::evaluate;
use anicraft_gpu::{GpuRenderer, Output};
use anicraft_render::View;
use serde_json::{json, Value as Json};

use crate::{arg_f, build_doc, cstr_to_string, to_c};

struct GpuState {
    renderer: Option<GpuRenderer>,
    adapter_note: String,
    init_error: Option<String>,
}

static GPU: OnceLock<Mutex<GpuState>> = OnceLock::new();

fn init_state() -> GpuState {
    match GpuRenderer::new() {
        Ok(r) => GpuState { adapter_note: format!("hardware: {}", r.adapter), renderer: Some(r), init_error: None },
        Err(hw) => match GpuRenderer::software() {
            Ok(r) => GpuState {
                adapter_note: format!("software fallback: {}", r.adapter),
                renderer: Some(r),
                init_error: None,
            },
            Err(sw) => GpuState {
                adapter_note: "unavailable".into(),
                renderer: None,
                init_error: Some(format!("hardware adapter: {hw}; software adapter: {sw}")),
            },
        },
    }
}

fn with_state<R>(f: impl FnOnce(&mut GpuState) -> R) -> R {
    let cell = GPU.get_or_init(|| Mutex::new(init_state()));
    let mut guard = cell.lock().unwrap_or_else(PoisonError::into_inner);
    f(&mut guard)
}

pub fn gpu_render_impl(req: &Json) -> Result<(Json, Vec<u8>), String> {
    let (doc, name) = build_doc(req)?;
    let frames = doc.frame_count();
    let frame = (arg_f(req, "frame", 0.0).max(0.0) as u32).min(frames.saturating_sub(1));
    let scale = arg_f(req, "scale", 0.5).clamp(0.1, 2.0) as f32;

    with_state(|st| {
        let Some(renderer) = st.renderer.as_ref() else {
            return Err(st.init_error.clone().unwrap_or_else(|| "GPU renderer unavailable".into()));
        };
        let dl = evaluate(&doc, frame);
        let view = View::stage(&doc, scale);
        let gpu_frame = renderer.render(&dl, &view, Output::Premul8).map_err(|e| format!("{e}"))?;
        let meta = json!({
            "ok": true,
            "renderer": "anicraft-gpu (wgpu 30 compute, headless readback)",
            "adapter": renderer.adapter,
            "adapter_note": st.adapter_note,
            "shared_device": renderer.shared,
            "doc": name,
            "frame": frame,
            "frame_count": frames,
            "scale": scale,
            "width": gpu_frame.width,
            "height": gpu_frame.height,
            "pixel_format": "RGBA_8888 premultiplied",
            "pixel_bytes": gpu_frame.premul8.len(),
            "entries": gpu_frame.entries,
            "pieces": gpu_frame.pieces,
            "gpu_binned": gpu_frame.gpu_binned,
            "items": gpu_frame.stats.items,
            "drawn": gpu_frame.stats.drawn,
            "culled": gpu_frame.stats.culled,
            "edges": gpu_frame.stats.edges,
            "pixels_touched": gpu_frame.stats.pixels_touched,
            "timings_ms": {
                "prepare": gpu_frame.timings.prepare,
                "bin": gpu_frame.timings.bin,
                "gpu": gpu_frame.timings.gpu,
                "total": gpu_frame.timings.total(),
            },
            "upstream": "anicraft_gpu::GpuRenderer::render(DisplayList, View, Output::Premul8)",
        });
        Ok((meta, gpu_frame.premul8))
    })
}

#[no_mangle]
pub extern "C" fn ac_gpu_render(
    input: *const c_char,
    out_pixels: *mut *mut u8,
    out_len: *mut i32,
    out_w: *mut i32,
    out_h: *mut i32,
) -> *mut c_char {
    if !out_pixels.is_null() {
        unsafe { *out_pixels = std::ptr::null_mut() };
    }
    if !out_len.is_null() {
        unsafe { *out_len = 0 };
    }
    if !out_w.is_null() {
        unsafe { *out_w = 0 };
    }
    if !out_h.is_null() {
        unsafe { *out_h = 0 };
    }
    let s = cstr_to_string(input);
    let result = catch_unwind(AssertUnwindSafe(|| {
        let req: Json = serde_json::from_str(&s).unwrap_or_else(|_| json!({}));
        gpu_render_impl(&req)
    }));
    match result {
        Ok(Ok((meta, pixels))) => {
            let mut boxed = pixels.into_boxed_slice();
            let len = boxed.len();
            let ptr = boxed.as_mut_ptr();
            std::mem::forget(boxed);
            if !out_pixels.is_null() {
                unsafe { *out_pixels = ptr };
            }
            if !out_len.is_null() {
                unsafe { *out_len = len.min(i32::MAX as usize) as i32 };
            }
            if !out_w.is_null() {
                unsafe { *out_w = meta.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as i32 };
            }
            if !out_h.is_null() {
                unsafe { *out_h = meta.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as i32 };
            }
            to_c(meta.to_string())
        }
        Ok(Err(e)) => {
            let msg = json!({
                "ok": false,
                "error": e,
                "renderer": "anicraft-gpu (wgpu 30 compute, headless readback)",
                "fallback": "CPU ArkUI vector DisplayList path",
            });
            // Avoid CString interior-NUL failure: sanitize the error text.
            let safe = msg.to_string().replace('\0', " ");
            to_c(safe)
        }
        Err(_) => to_c("{\"ok\":false,\"error\":\"panic in ac_gpu_render\",\"fallback\":\"CPU ArkUI vector DisplayList path\"}".into()),
    }
}

#[no_mangle]
pub extern "C" fn ac_free_bytes(p: *mut u8, len: i32) {
    if !p.is_null() && len > 0 {
        unsafe {
            let slice = std::ptr::slice_from_raw_parts_mut(p, len as usize);
            drop(Box::from_raw(slice));
        }
    }
}

// Unused import guard for CString on non-test builds (to_c already handles CString).
#[allow(dead_code)]
fn _cstring_marker() -> Option<CString> {
    None
}
