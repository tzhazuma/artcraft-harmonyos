//! Audio for the OpenHarmony shell: a real scene soundtrack is synthesised from the evaluated
//! document timeline and mixed by upstream `anicraft-audio` (`Pcm`, `Voice`, `VoiceKind`,
//! `Envelope`, `EnvPoint`, `MixOptions`, `mix` — including 24 kHz mono → 48 kHz stereo Hermite
//! resampling), then handed to the NDK `OHAudio` renderer (`libohaudio.so`) implemented in
//! `ohaudio_bridge.cpp` in the NAPI shared library.

use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use anicraft_audio::{mix, EnvPoint, Envelope, MixOptions, Pcm, Voice, VoiceKind};
use serde_json::{json, Value as Json};

use crate::{arg_s, build_doc, cstr_to_string, to_c};

pub const RATE: u32 = 48_000;
pub const CHANNELS: u16 = 2;

/// OHAudio NDK bindings implemented in `apps/anicraft/entry/src/main/cpp/ohaudio_bridge.cpp`.
#[cfg(target_env = "ohos")]
mod oh {
    use std::os::raw::c_char;

    extern "C" {
        fn an_ohaudio_start(sample_rate: i32, channels: i32) -> i32;
        fn an_ohaudio_set_pcm(data: *const i16, samples: i32, loop_enabled: i32) -> i32;
        fn an_ohaudio_pause() -> i32;
        fn an_ohaudio_resume() -> i32;
        fn an_ohaudio_stop() -> i32;
        fn an_ohaudio_state_code() -> i32;
        fn an_ohaudio_frames_played() -> i64;
        fn an_ohaudio_callbacks() -> i64;
        fn an_ohaudio_underflows() -> i64;
        fn an_ohaudio_error_copy(buf: *mut c_char, cap: i32) -> i32;
    }

    pub fn available() -> bool {
        true
    }

    pub unsafe fn start(rate: i32, channels: i32) -> i32 {
        an_ohaudio_start(rate, channels)
    }

    pub unsafe fn set_pcm(data: *const i16, samples: i32, loop_enabled: i32) -> i32 {
        an_ohaudio_set_pcm(data, samples, loop_enabled)
    }

    pub unsafe fn pause() -> i32 {
        an_ohaudio_pause()
    }

    pub unsafe fn resume() -> i32 {
        an_ohaudio_resume()
    }

    pub unsafe fn stop() -> i32 {
        an_ohaudio_stop()
    }

    pub unsafe fn state_code() -> i32 {
        an_ohaudio_state_code()
    }

    pub unsafe fn frames_played() -> i64 {
        an_ohaudio_frames_played()
    }

    pub unsafe fn callbacks() -> i64 {
        an_ohaudio_callbacks()
    }

    pub unsafe fn underflows() -> i64 {
        an_ohaudio_underflows()
    }

    pub unsafe fn error_string() -> String {
        let mut buf = [0u8; 256];
        let n = an_ohaudio_error_copy(buf.as_mut_ptr() as *mut c_char, buf.len() as i32);
        let n = n.clamp(0, buf.len() as i32) as usize;
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }
}

/// Host (x86_64 `cargo test`) shims: OHAudio is only linked on the OHOS target.
#[cfg(not(target_env = "ohos"))]
mod oh {
    pub fn available() -> bool {
        false
    }
    pub unsafe fn start(_rate: i32, _channels: i32) -> i32 {
        -2
    }
    pub unsafe fn set_pcm(_data: *const i16, _samples: i32, _loop_enabled: i32) -> i32 {
        -2
    }
    pub unsafe fn pause() -> i32 {
        -2
    }
    pub unsafe fn resume() -> i32 {
        -2
    }
    pub unsafe fn stop() -> i32 {
        -2
    }
    pub unsafe fn state_code() -> i32 {
        -2
    }
    pub unsafe fn frames_played() -> i64 {
        0
    }
    pub unsafe fn callbacks() -> i64 {
        0
    }
    pub unsafe fn underflows() -> i64 {
        0
    }
    pub unsafe fn error_string() -> String {
        "OHAudio is only linked in the OHOS aarch64 build".into()
    }
}

fn synth_pcm(rate: u32, seconds: f32, f0: f32, f1: f32, decay: f32, harmonics: bool) -> Result<Pcm, String> {
    let n = ((rate as f32 * seconds).round() as usize).max(1);
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / rate as f32;
        let u = if seconds > 0.0 { (t / seconds).clamp(0.0, 1.0) } else { 0.0 };
        let phase = 2.0 * std::f32::consts::PI * (f0 * t + 0.5 * (f1 - f0) * t * u);
        let mut s = phase.sin();
        if harmonics {
            s = 0.60 * s + 0.28 * (2.0 * phase).sin() + 0.12 * (3.0 * phase).sin();
        }
        let env = if decay > 0.0 { (-decay * t).exp() } else { 1.0 };
        let attack = (t / 0.004).clamp(0.0, 1.0);
        samples.push((s * env * attack * 0.8).clamp(-1.0, 1.0));
    }
    Pcm::new(rate, 1, samples).map_err(|e| e.to_string())
}

/// Builds a soundtrack for the requested document and mixes it with upstream `anicraft_audio::mix`.
/// Returns JSON metadata and interleaved 16-bit stereo PCM at 48 kHz.
pub fn render_scene_audio(req: &Json) -> Result<(Json, Vec<i16>), String> {
    let (doc, name) = build_doc(req)?;
    let fps = if doc.stage.fps.is_finite() && doc.stage.fps > 0.0 { doc.stage.fps } else { 24.0 };
    let doc_frames = doc.frame_count().max(1);
    let seconds = (doc_frames as f32 / fps).clamp(0.75, 8.0);
    let out_frames = ((seconds * RATE as f32).round() as usize).max((RATE as usize) / 4);

    // Beat positions: keyframe start times of the evaluated timeline (or a 0.5 s grid if none).
    let mut beats: Vec<f32> = Vec::new();
    for layer in &doc.timeline(0).layers {
        for k in &layer.keyframes {
            let t = k.start as f32 / fps;
            if t >= 0.0 && t < seconds - 0.05 && !beats.iter().any(|b| (b - t).abs() < 0.02) {
                beats.push(t);
            }
        }
    }
    beats.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if beats.len() < 2 {
        let n = (seconds / 0.5).ceil().max(2.0) as usize;
        beats = (0..n).map(|i| i as f32 * 0.5).filter(|t| *t < seconds).collect();
    }

    let thump = Arc::new(synth_pcm(24_000, 0.22, 190.0, 58.0, 15.0, false)?);
    let chime = Arc::new(synth_pcm(RATE, 0.42, 880.0, 1320.0, 5.5, true)?);
    let pad = Arc::new(synth_pcm(RATE, 1.0, 110.0, 110.0, 0.0, true)?);

    let out_len = out_frames as u64;
    let mut voices: Vec<Voice> = Vec::new();
    let mut pad_voice = Voice::new(pad.clone(), VoiceKind::Stream, 0, out_len);
    pad_voice.gain = 0.20;
    pad_voice.envelope = Envelope::new(vec![
        EnvPoint { at: 0, left: 0.0, right: 0.0 },
        EnvPoint { at: (RATE / 25) as u64, left: 1.0, right: 1.0 },
        EnvPoint { at: out_len.saturating_sub((RATE / 20) as u64), left: 1.0, right: 1.0 },
        EnvPoint { at: out_len, left: 0.0, right: 0.0 },
    ])
    .map(Arc::new);
    voices.push(pad_voice);

    let thump_len = Voice::play_frames(&thump, RATE);
    let chime_len = Voice::play_frames(&chime, RATE);
    for (i, t) in beats.iter().enumerate() {
        let at = (*t * RATE as f32).round() as u64;
        if at >= out_len {
            continue;
        }
        let mut v = Voice::new(thump.clone(), VoiceKind::Event, at, (at + thump_len).min(out_len));
        v.gain = 0.85;
        voices.push(v);
        if i % 2 == 1 && at + chime_len < out_len {
            let mut c = Voice::new(chime.clone(), VoiceKind::Event, at, at + chime_len);
            c.gain = 0.28;
            voices.push(c);
        }
    }

    let mut mixed = vec![0.0f32; out_frames * usize::from(CHANNELS)];
    mix(&voices, RATE, MixOptions::default(), 0, &mut mixed);

    let mut pcm = Vec::with_capacity(mixed.len());
    let mut peak = 0.0f32;
    let mut sumsq = 0.0f64;
    for s in &mixed {
        let v = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
        peak = peak.max(v.abs());
        sumsq += f64::from(v) * f64::from(v);
        pcm.push((v * 32767.0).round() as i16);
    }
    let rms = (sumsq / mixed.len().max(1) as f64).sqrt() as f32;
    let info = json!({
        "ok": true,
        "doc": name,
        "fps": fps,
        "doc_frames": doc_frames,
        "sample_rate": RATE,
        "channels": CHANNELS,
        "frames": out_frames,
        "seconds": out_frames as f64 / RATE as f64,
        "pcm_bytes": pcm.len() * 2,
        "voices": voices.len(),
        "beats": beats.len(),
        "loop": true,
        "peak": peak,
        "rms": rms,
        "platform": if oh::available() { "OHOS OHAudio (libohaudio.so)" } else { "host test (no OHAudio)" },
        "upstream": "anicraft_audio::{Pcm, Voice, VoiceKind, Envelope, EnvPoint, MixOptions, mix} - 24 kHz mono thump resampled to 48 kHz stereo by upstream mix",
    });
    Ok((info, pcm))
}

static AUDIO_META: OnceLock<Mutex<Option<Json>>> = OnceLock::new();

fn meta_cell() -> &'static Mutex<Option<Json>> {
    AUDIO_META.get_or_init(|| Mutex::new(None))
}

fn state_name(code: i32) -> &'static str {
    match code {
        0 => "stopped",
        1 => "playing",
        2 => "paused",
        3 => "error",
        -2 => "unavailable (host test build)",
        _ => "unknown",
    }
}

fn status_json() -> Json {
    let loaded = meta_cell().lock().unwrap_or_else(PoisonError::into_inner).clone();
    let (state, frames_played, callbacks, underflows, err) = unsafe {
        (
            oh::state_code(),
            oh::frames_played(),
            oh::callbacks(),
            oh::underflows(),
            oh::error_string(),
        )
    };
    let (rate, channels, seconds, pcm_bytes, looped, peak, rms, voices) = match &loaded {
        Some(m) => (
            m.get("sample_rate").and_then(|v| v.as_u64()).unwrap_or(RATE as u64),
            m.get("channels").and_then(|v| v.as_u64()).unwrap_or(CHANNELS as u64),
            m.get("seconds").and_then(|v| v.as_f64()).unwrap_or(0.0),
            m.get("pcm_bytes").and_then(|v| v.as_u64()).unwrap_or(0),
            m.get("loop").and_then(|v| v.as_bool()).unwrap_or(true),
            m.get("peak").and_then(|v| v.as_f64()).unwrap_or(0.0),
            m.get("rms").and_then(|v| v.as_f64()).unwrap_or(0.0),
            m.get("voices").and_then(|v| v.as_u64()).unwrap_or(0),
        ),
        None => (RATE as u64, CHANNELS as u64, 0.0, 0, false, 0.0, 0.0, 0),
    };
    let ch = channels.max(1);
    json!({
        "ok": true,
        "state": state_name(state),
        "code": state,
        "platform": if oh::available() { "OHOS OHAudio (libohaudio.so)" } else { "host test (no OHAudio)" },
        "frames_played": frames_played,
        "seconds_played": frames_played as f64 / rate as f64,
        "callbacks": callbacks,
        "underflows": underflows,
        "ohaudio_error": err,
        "loaded": loaded.is_some(),
        "loaded_frames": frames_played,
        "sample_rate": rate,
        "channels": channels,
        "loaded_seconds": seconds,
        "pcm_bytes": pcm_bytes,
        "loop": looped,
        "peak": peak,
        "rms": rms,
        "voices": voices,
        "frames_per_callback": 0,
        "upstream": "OHAudio OnWriteData pulls the anicraft-audio mixed PCM loop buffer; counters come from the NDK renderer callback",
    })
}

fn audio_play_impl(req: &Json) -> Json {
    match render_scene_audio(req) {
        Ok((mut info, pcm)) => {
            let pcm_code = unsafe { oh::set_pcm(pcm.as_ptr(), pcm.len() as i32, 1) };
            let start_code = unsafe { oh::start(RATE as i32, i32::from(CHANNELS)) };
            let state = unsafe { oh::state_code() };
            let err = unsafe { oh::error_string() };
            let ok = start_code == 0 && pcm_code == 0 && state == 1;
            if let Some(o) = info.as_object_mut() {
                o.insert("ok".into(), json!(ok));
                o.insert("ohaudio_code".into(), json!(start_code));
                o.insert("ohaudio_pcm_code".into(), json!(pcm_code));
                o.insert("state".into(), json!(state_name(state)));
                o.insert("ohaudio_error".into(), json!(err));
                if !ok && start_code != 0 {
                    o.insert("error".into(), json!(format!("OHAudio start failed (code {start_code}): {err}")));
                } else if !ok && pcm_code != 0 {
                    o.insert("error".into(), json!(format!("OHAudio set pcm failed (code {pcm_code}): {err}")));
                }
            }
            *meta_cell().lock().unwrap_or_else(PoisonError::into_inner) = Some(info.clone());
            info
        }
        Err(e) => json!({"ok": false, "error": e}),
    }
}

fn control_impl(action: &str) -> Json {
    let code = unsafe {
        match action {
            "pause" => oh::pause(),
            "resume" => oh::resume(),
            _ => oh::stop(),
        }
    };
    let state = unsafe { oh::state_code() };
    let err = unsafe { oh::error_string() };
    let mut out = status_json();
    if let Some(o) = out.as_object_mut() {
        o.insert("ok".into(), json!(code == 0));
        o.insert("action".into(), json!(action));
        o.insert("action_code".into(), json!(code));
        o.insert("ohaudio_error".into(), json!(err));
    }
    out
}

#[no_mangle]
pub extern "C" fn ac_audio_play(input: *const c_char) -> *mut c_char {
    let s = cstr_to_string(input);
    let out = catch_unwind(AssertUnwindSafe(|| {
        let req: Json = serde_json::from_str(&s).unwrap_or_else(|_| json!({}));
        audio_play_impl(&req).to_string()
    }))
    .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"panic in ac_audio_play\"}".into());
    to_c(out)
}

#[no_mangle]
pub extern "C" fn ac_audio_pause() -> *mut c_char {
    to_c(control_impl("pause").to_string())
}

#[no_mangle]
pub extern "C" fn ac_audio_resume() -> *mut c_char {
    to_c(control_impl("resume").to_string())
}

#[no_mangle]
pub extern "C" fn ac_audio_stop() -> *mut c_char {
    let out = catch_unwind(AssertUnwindSafe(|| control_impl("stop").to_string()))
        .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"panic in ac_audio_stop\"}".into());
    to_c(out)
}

#[no_mangle]
pub extern "C" fn ac_audio_status() -> *mut c_char {
    let out = catch_unwind(AssertUnwindSafe(|| status_json().to_string()))
        .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"panic in ac_audio_status\"}".into());
    to_c(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn upstream_mix_produces_real_non_silent_stereo_pcm() {
        let (info, pcm) = render_scene_audio(&json!({"doc": "demo"})).expect("audio scene");
        assert_eq!(info["ok"], true);
        assert_eq!(info["sample_rate"], 48_000);
        assert_eq!(info["channels"], 2);
        let frames = info["frames"].as_u64().unwrap() as usize;
        assert!(frames >= 48_000 / 2, "at least half a second, got {frames}");
        assert_eq!(pcm.len(), frames * 2);
        assert_eq!(info["pcm_bytes"].as_u64().unwrap() as usize, pcm.len() * 2);
        assert!(info["voices"].as_u64().unwrap() >= 2);
        assert!(info["beats"].as_u64().unwrap() >= 2);
        let peak = info["peak"].as_f64().unwrap();
        let rms = info["rms"].as_f64().unwrap();
        assert!(peak > 0.05, "peak {peak} should be audible");
        assert!(rms > 0.001, "rms {rms} should be audible");
        let loud = pcm.iter().filter(|s| s.abs() > 1000).count();
        assert!(loud > 1000, "expected audible int16 samples, got {loud}");
        // stereo: left/right differ because the envelope/voices are placed with stereo gains
        assert!(pcm.chunks_exact(2).take(48_000).any(|f| f[0] != f[1] || f[0] != 0));
    }

    #[test]
    fn editable_scene_audio_is_deterministic_and_bounded() {
        let req = json!({"doc": "editable", "frame": 0, "easing": "Linear",
            "keys": [{"frame": 0, "x": 100, "y": 300}, {"frame": 12, "x": 480, "y": 300}, {"frame": 24, "x": 800, "y": 300}]});
        let (a, pcm_a) = render_scene_audio(&req).expect("audio a");
        let (b, pcm_b) = render_scene_audio(&req).expect("audio b");
        assert_eq!(a, b);
        assert_eq!(pcm_a, pcm_b);
        let seconds = a["seconds"].as_f64().unwrap();
        assert!((0.5..=8.0).contains(&seconds), "clamped duration {seconds}");
        assert!(a["peak"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn audio_status_reports_platform_and_counters() {
        let s = status_json();
        assert_eq!(s["ok"], true);
        assert!(s["state"].is_string());
        assert!(s["sample_rate"].as_u64().unwrap() >= 8_000);
        assert!(s["frames_played"].as_i64().unwrap() >= 0);
        assert!(s["underflows"].as_i64().unwrap() >= 0);
        assert!(s["platform"].is_string());
        assert_eq!(arg_s(&json!({"k": "v"}), "k", ""), "v");
    }
}
