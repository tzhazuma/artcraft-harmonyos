//! C ABI bridge from the OpenHarmony NAPI module to the vendored upstream `soundcraft-dsp`
//! crate (upstream storytold/soundcraft v0.21.0): oscillators, RBJ biquad filters, the
//! built-in plugin registry (EQ, dynamics, reverb, delay, modulation, instruments...),
//! metering (peak / RMS / ITU-R BS.1770 loudness), FFT spectrum and offline processing.
//!
//! Every string returned across the ABI is a heap C string owned by the caller and released
//! with `snd_free_string`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

use serde_json::{json, Value as Json};
use soundcraft_dsp::biquad::{Biquad, FilterType};
use soundcraft_dsp::meter::{LoudnessMeter, PeakMeter, RmsMeter};
use soundcraft_dsp::offline;
use soundcraft_dsp::{create, plugins, spectrum, Waveform};

pub const UPSTREAM_TAG: &str = "v0.21.0";

const FILTER_KINDS: [FilterType; 10] = [
    FilterType::LowPass,
    FilterType::HighPass,
    FilterType::BandPass,
    FilterType::Notch,
    FilterType::Peak,
    FilterType::LowShelf,
    FilterType::HighShelf,
    FilterType::AllPass,
    FilterType::LowPass1,
    FilterType::HighPass1,
];

const FILTER_NAMES: [&str; 10] = [
    "LowPass",
    "HighPass",
    "BandPass",
    "Notch",
    "Peak",
    "LowShelf",
    "HighShelf",
    "AllPass",
    "LowPass1",
    "HighPass1",
];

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
        json!({"ok": false, "error": "panic inside SoundCraft DSP core"})
    });
    to_c(result.to_string())
}

fn err(msg: &str) -> Json {
    json!({"ok": false, "error": msg})
}

struct Signal {
    channels: Vec<Vec<f32>>,
    sample_rate: f32,
    waveform: Waveform,
    freq: f32,
    level_db: f32,
}

fn make_signal(waveform: i32, freq: f64, level_db: f64, sample_rate: f64, frames: i32) -> Result<Signal, Json> {
    let sr = sample_rate as f32;
    if !sr.is_finite() || !(8000.0..=384_000.0).contains(&sr) {
        return Err(err("sample_rate must be 8000..384000 Hz"));
    }
    let frames = frames.clamp(16, 480_000) as usize;
    let level_db = if level_db.is_finite() { level_db.clamp(-96.0, 6.0) as f32 } else { -6.0 };
    let freq = if freq.is_finite() { freq as f32 } else { 440.0 };
    let wave = Waveform::from_index(waveform.clamp(0, 5) as usize);
    let ch = offline::signal_generator(wave, freq, level_db, sr, frames, 2);
    Ok(Signal { channels: ch, sample_rate: sr, waveform: wave, freq, level_db })
}

fn rms_db_of(samples: &[f32], sample_rate: f32) -> f32 {
    let mut meter = RmsMeter::new(sample_rate);
    meter.set_window_ms(1000.0);
    meter.process(samples);
    meter.rms_db()
}

fn zero_crossings(samples: &[f32]) -> usize {
    let mut count = 0usize;
    let mut prev = 0.0f32;
    for &v in samples {
        if (prev < 0.0 && v >= 0.0) || (prev >= 0.0 && v < 0.0) {
            count += 1;
        }
        prev = v;
    }
    count
}

fn dc_offset(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.iter().sum::<f32>() / samples.len() as f32
}

fn level_stats(channels: &[Vec<f32>], sample_rate: f32) -> Json {
    let peak_db = offline::peak_db(channels);
    let mono: Vec<f32> = channels.first().cloned().unwrap_or_default();
    let rms_db = rms_db_of(&mono, sample_rate);
    let mut meter = PeakMeter::new(sample_rate);
    for c in channels {
        meter.process(c);
    }
    json!({
        "peak_db": peak_db,
        "rms_db": rms_db,
        "crest_db": peak_db - rms_db,
        "peak_hold_db": meter.peak_hold_db(),
        "clipped": meter.clipped(),
        "zero_crossings": zero_crossings(&mono),
        "dc_offset": dc_offset(&mono),
        "frames": mono.len(),
    })
}

fn spectrum_stats(samples: &[f32], sample_rate: f32) -> Json {
    let fft_size = samples
        .len()
        .clamp(256, 1 << 16)
        .next_power_of_two()
        .min(1 << 16);
    let mags = spectrum::magnitude_db(samples, fft_size);
    let mut best_k = 1usize;
    let mut best_db = f32::MIN;
    let mut weighted = 0.0f64;
    let mut weight = 0.0f64;
    for (k, &db) in mags.iter().enumerate().skip(1) {
        if db > best_db {
            best_db = db;
            best_k = k;
        }
        let lin = 10f64.powf(db as f64 / 20.0);
        weighted += spectrum::bin_hz(k, fft_size, sample_rate) as f64 * lin;
        weight += lin;
    }
    json!({
        "fft_size": fft_size,
        "peak_hz": spectrum::bin_hz(best_k, fft_size, sample_rate),
        "peak_db": best_db,
        "centroid_hz": if weight > 0.0 { weighted / weight } else { 0.0 },
    })
}

fn version_json() -> Json {
    json!({
        "ok": true,
        "bridge": "soundcraft-ohos-bridge",
        "version": env!("CARGO_PKG_VERSION"),
        "upstream": format!("storytold/soundcraft {UPSTREAM_TAG}"),
        "crates": ["soundcraft-dsp"],
        "plugin_count": plugins().len(),
        "waveforms": (0..6).map(|i| format!("{:?}", Waveform::from_index(i))).collect::<Vec<_>>(),
        "filters": FILTER_NAMES,
    })
}

fn plugins_json() -> Json {
    let list: Vec<Json> = plugins()
        .iter()
        .map(|info| {
            let params: Vec<Json> = info
                .params
                .iter()
                .map(|p| {
                    json!({
                        "id": p.id,
                        "name": p.name,
                        "min": p.min,
                        "max": p.max,
                        "default": p.default,
                        "unit": p.unit,
                        "choices": p.choices,
                    })
                })
                .collect();
            json!({
                "id": info.id,
                "name": info.name,
                "short_name": info.short_name,
                "category": info.category,
                "is_instrument": info.is_instrument,
                "audiosuite": info.audiosuite,
                "params": params,
            })
        })
        .collect();
    json!({"ok": true, "count": list.len(), "plugins": list})
}

fn generate_impl(waveform: i32, freq: f64, level_db: f64, sample_rate: f64, frames: i32) -> Json {
    let Ok(sig) = make_signal(waveform, freq, level_db, sample_rate, frames) else {
        return err("invalid signal parameters");
    };
    let stats = level_stats(&sig.channels, sig.sample_rate);
    json!({
        "ok": true,
        "waveform": format!("{:?}", sig.waveform),
        "freq": sig.freq,
        "level_db": sig.level_db,
        "sample_rate": sig.sample_rate,
        "channels": sig.channels.len(),
        "stats": stats,
    })
}

fn analyze_impl(waveform: i32, freq: f64, level_db: f64, sample_rate: f64, frames: i32) -> Json {
    let Ok(sig) = make_signal(waveform, freq, level_db, sample_rate, frames) else {
        return err("invalid signal parameters");
    };
    let stats = level_stats(&sig.channels, sig.sample_rate);
    let frames_len = sig.channels.first().map(Vec::len).unwrap_or(0);
    let mut loud = LoudnessMeter::new(sig.sample_rate, sig.channels.len());
    loud.process(&sig.channels, frames_len);
    let spec = spectrum_stats(&sig.channels[0], sig.sample_rate);
    json!({
        "ok": true,
        "waveform": format!("{:?}", sig.waveform),
        "freq": sig.freq,
        "sample_rate": sig.sample_rate,
        "stats": stats,
        "loudness": {
            "integrated_lufs": loud.integrated_lufs(),
            "momentary_lufs": loud.momentary_lufs(),
            "short_term_lufs": loud.short_term_lufs(),
            "max_momentary_lufs": loud.max_momentary_lufs(),
            "true_peak_db": loud.true_peak_db(),
        },
        "spectrum": spec,
    })
}

fn filter_impl(
    waveform: i32,
    freq: f64,
    level_db: f64,
    sample_rate: f64,
    frames: i32,
    kind: i32,
    cutoff: f64,
    q: f64,
    gain_db: f64,
) -> Json {
    let Ok(mut sig) = make_signal(waveform, freq, level_db, sample_rate, frames) else {
        return err("invalid signal parameters");
    };
    let kind_idx = kind.clamp(0, FILTER_KINDS.len() as i32 - 1) as usize;
    let ftype = FILTER_KINDS[kind_idx];
    let cutoff = cutoff as f32;
    let q = q as f32;
    let gain_db = gain_db as f32;
    let before = level_stats(&sig.channels, sig.sample_rate);
    let mut bq = Biquad::design(ftype, cutoff, q, gain_db, sig.sample_rate);
    let coeffs = bq.coeffs;
    let response = json!({
        "at_cutoff_db": bq.magnitude_db(cutoff, sig.sample_rate),
        "at_signal_freq_db": bq.magnitude_db(sig.freq, sig.sample_rate),
    });
    for chan in sig.channels.iter_mut() {
        bq.process_block(chan);
    }
    let after = level_stats(&sig.channels, sig.sample_rate);
    json!({
        "ok": true,
        "filter": FILTER_NAMES[kind_idx],
        "cutoff_hz": cutoff,
        "q": q,
        "gain_db": gain_db,
        "signal_freq_hz": sig.freq,
        "coeffs": {"b0": coeffs.b0, "b1": coeffs.b1, "b2": coeffs.b2, "a1": coeffs.a1, "a2": coeffs.a2},
        "response": response,
        "before": before,
        "after": after,
    })
}

fn parse_params(spec: &str) -> Vec<(String, f32)> {
    let mut out = Vec::new();
    for part in spec.split([',', ';', '\n']) {
        let part = part.trim();
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        if let Ok(val) = v.trim().parse::<f32>() {
            if val.is_finite() {
                out.push((k.trim().to_string(), val));
            }
        }
    }
    out
}

fn plugin_impl(
    waveform: i32,
    freq: f64,
    level_db: f64,
    sample_rate: f64,
    frames: i32,
    plugin_id: &str,
    params_spec: &str,
) -> Json {
    let Ok(mut sig) = make_signal(waveform, freq, level_db, sample_rate, frames) else {
        return err("invalid signal parameters");
    };
    let Some(mut plugin) = create(plugin_id.trim()) else {
        return err("unknown plugin id");
    };
    let info = plugin.info();
    let mut applied: Vec<Json> = Vec::new();
    let mut rejected: Vec<String> = Vec::new();
    for (k, v) in parse_params(params_spec) {
        let ok = plugin.set_param(&k, v);
        if ok {
            applied.push(json!({"id": k, "value": v, "effective": plugin.param(&k)}));
        } else {
            rejected.push(k);
        }
    }
    plugin.prepare(sig.sample_rate, 512, sig.channels.len());
    let before = level_stats(&sig.channels, sig.sample_rate);
    let latency = plugin.latency();
    let tail = plugin.tail_samples();
    offline::apply_plugin(&mut sig.channels, plugin.as_mut(), sig.sample_rate);
    let gain_reduction = plugin.gain_reduction_db();
    let after = level_stats(&sig.channels, sig.sample_rate);
    json!({
        "ok": true,
        "plugin": {"id": info.id, "name": info.name, "category": info.category},
        "applied_params": applied,
        "rejected_params": rejected,
        "latency_samples": latency,
        "tail_samples": tail,
        "gain_reduction_db": gain_reduction,
        "before": before,
        "after": after,
    })
}

fn pitch_impl(waveform: i32, freq: f64, level_db: f64, sample_rate: f64, frames: i32, semitones: f64) -> Json {
    let Ok(mut sig) = make_signal(waveform, freq, level_db, sample_rate, frames) else {
        return err("invalid signal parameters");
    };
    let st = if semitones.is_finite() { semitones.clamp(-24.0, 24.0) as f32 } else { 0.0 };
    let before = level_stats(&sig.channels, sig.sample_rate);
    let shifted = offline::pitch_shift(&sig.channels, st, sig.sample_rate);
    let mono = shifted.first().cloned().unwrap_or_default();
    let spec = spectrum_stats(&mono, sig.sample_rate);
    let after = level_stats(&shifted, sig.sample_rate);
    if semitones == 0.0 {
        sig.channels.clear();
    }
    json!({
        "ok": true,
        "semitones": st,
        "input_freq_hz": sig.freq,
        "output_frames": mono.len(),
        "before": before,
        "after": after,
        "spectrum": spec,
    })
}

fn normalize_impl(waveform: i32, freq: f64, level_db: f64, sample_rate: f64, frames: i32, target_db: f64) -> Json {
    let Ok(mut sig) = make_signal(waveform, freq, level_db, sample_rate, frames) else {
        return err("invalid signal parameters");
    };
    let target = if target_db.is_finite() { target_db.clamp(-60.0, 0.0) as f32 } else { -1.0 };
    let before = level_stats(&sig.channels, sig.sample_rate);
    offline::normalize(&mut sig.channels, target, false);
    let after = level_stats(&sig.channels, sig.sample_rate);
    json!({"ok": true, "target_db": target, "before": before, "after": after})
}

/// Version / vendored upstream information (JSON).
#[no_mangle]
pub extern "C" fn snd_version() -> *mut c_char {
    guard(version_json)
}

/// The built-in plugin registry with every parameter's range and defaults.
#[no_mangle]
pub extern "C" fn snd_plugins() -> *mut c_char {
    guard(plugins_json)
}

/// Generates a band-limited waveform (0 Sine, 1 Square, 2 Saw, 3 Triangle, 4 WhiteNoise,
/// 5 PinkNoise) and returns peak/RMS/crest/zero-crossing stats.
#[no_mangle]
pub extern "C" fn snd_generate(waveform: i32, freq: f64, level_db: f64, sample_rate: f64, frames: i32) -> *mut c_char {
    guard(move || generate_impl(waveform, freq, level_db, sample_rate, frames))
}

/// Full signal analysis: levels, ITU-R BS.1770 loudness and FFT spectrum of a generated signal.
#[no_mangle]
pub extern "C" fn snd_analyze(waveform: i32, freq: f64, level_db: f64, sample_rate: f64, frames: i32) -> *mut c_char {
    guard(move || analyze_impl(waveform, freq, level_db, sample_rate, frames))
}

/// Designs an RBJ biquad from the filter kind index (see `snd_version().filters`),
/// reports its magnitude response and processes a generated signal through it.
#[no_mangle]
pub extern "C" fn snd_filter(
    waveform: i32,
    freq: f64,
    level_db: f64,
    sample_rate: f64,
    frames: i32,
    kind: i32,
    cutoff: f64,
    q: f64,
    gain_db: f64,
) -> *mut c_char {
    guard(move || filter_impl(waveform, freq, level_db, sample_rate, frames, kind, cutoff, q, gain_db))
}

/// Instantiates a registry plugin by id, applies `id=value,id=value` parameters and runs it
/// offline over a generated signal, returning before/after metering.
#[no_mangle]
pub extern "C" fn snd_plugin(
    waveform: i32,
    freq: f64,
    level_db: f64,
    sample_rate: f64,
    frames: i32,
    plugin_id: *const c_char,
    params: *const c_char,
) -> *mut c_char {
    let id = cstr_to_string(plugin_id);
    let params = cstr_to_string(params);
    guard(move || plugin_impl(waveform, freq, level_db, sample_rate, frames, &id, &params))
}

/// WSOLA pitch shift of a generated signal; reports output length + spectrum.
#[no_mangle]
pub extern "C" fn snd_pitch(waveform: i32, freq: f64, level_db: f64, sample_rate: f64, frames: i32, semitones: f64) -> *mut c_char {
    guard(move || pitch_impl(waveform, freq, level_db, sample_rate, frames, semitones))
}

/// Peak-normalises a generated signal to `target_db` dBFS.
#[no_mangle]
pub extern "C" fn snd_normalize(waveform: i32, freq: f64, level_db: f64, sample_rate: f64, frames: i32, target_db: f64) -> *mut c_char {
    guard(move || normalize_impl(waveform, freq, level_db, sample_rate, frames, target_db))
}

/// Releases a string returned by any `snd_*` function.
#[no_mangle]
pub extern "C" fn snd_free_string(p: *mut c_char) {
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

    fn parse(p: *mut c_char) -> J {
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned();
        snd_free_string(p);
        serde_json::from_str(&s).unwrap()
    }

    #[test]
    fn plugin_registry_is_exposed() {
        let j = parse(snd_plugins());
        assert_eq!(j["ok"], true);
        assert!(j["count"].as_u64().unwrap() >= 30);
        let ids: Vec<&str> = j["plugins"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap()).collect();
        assert!(ids.contains(&"eq_7band"));
        assert!(ids.contains(&"compressor"));
        assert!(ids.contains(&"room_reverb"));
    }

    #[test]
    fn sine_analysis_measures_level_and_frequency() {
        let j = parse(snd_analyze(0, 1000.0, -6.0, 48000.0, 48000));
        assert_eq!(j["ok"], true);
        let stats = &j["stats"];
        assert!(stats["peak_db"].as_f64().unwrap() < 0.0);
        assert!(stats["peak_db"].as_f64().unwrap() > -6.5);
        assert!(j["spectrum"]["peak_hz"].as_f64().unwrap() > 990.0);
        assert!(j["spectrum"]["peak_hz"].as_f64().unwrap() < 1010.0);
        assert!(j["loudness"]["integrated_lufs"].as_f64().unwrap() < 0.0);
    }

    #[test]
    fn lowpass_attenuates_high_sine() {
        let j = parse(snd_filter(0, 8000.0, -6.0, 48000.0, 24000, 0, 500.0, 0.707, 0.0));
        assert_eq!(j["ok"], true);
        assert_eq!(j["filter"], "LowPass");
        let atten = j["response"]["at_signal_freq_db"].as_f64().unwrap();
        assert!(atten < -30.0, "attenuation {atten}");
        let before = j["before"]["rms_db"].as_f64().unwrap();
        let after = j["after"]["rms_db"].as_f64().unwrap();
        assert!(after < before - 20.0);
    }

    #[test]
    fn compressor_plugin_runs_offline() {
        let id = CString::new("compressor").unwrap();
        let params = CString::new("threshold=-24,ratio=8").unwrap();
        let j = parse(snd_plugin(0, 440.0, -3.0, 48000.0, 24000, id.as_ptr(), params.as_ptr()));
        assert_eq!(j["ok"], true);
        assert_eq!(j["plugin"]["id"], "compressor");
        assert_eq!(j["applied_params"].as_array().unwrap().len(), 2);
        assert_eq!(j["rejected_params"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn normalize_reaches_target_peak() {
        let j = parse(snd_normalize(3, 440.0, -18.0, 48000.0, 12000, -1.0));
        assert_eq!(j["ok"], true);
        let p = j["after"]["peak_db"].as_f64().unwrap();
        assert!((p - (-1.0)).abs() < 0.1, "peak {p}");
    }
}
