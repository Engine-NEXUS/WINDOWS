//! Read-only AEC3 echo-cancellation probe (Phase V4.1).
//!
//! Supports two modes:
//!   1. `cargo run --example aec_probe -- --self-test`
//!      Runs an offline synthetic echo-cancellation test (16 kHz, 10 ms frames) and prints ERLE (dB).
//!   2. `cargo run --example aec_probe -- --seconds 10`
//!      Captures live Windows mic + WASAPI loopback render audio, runs `sonora` AEC3,
//!      and prints input RMS, cleaned RMS, and echo attenuation (dB). Read-only.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use sonora::config::{EchoCanceller, NoiseSuppression};
use sonora::{AudioProcessing, Config, StreamConfig};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const RATE: u32 = 16_000;
const FRAME: usize = 160; // 10 ms @ 16 kHz

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

fn db_drop(before: f32, after: f32) -> f32 {
    if before <= 1e-6 || after <= 1e-6 {
        return 0.0;
    }
    20.0 * (before / after).log10()
}

fn new_apm() -> AudioProcessing {
    let config = Config {
        echo_canceller: Some(EchoCanceller::default()),
        noise_suppression: Some(NoiseSuppression::default()),
        ..Default::default()
    };
    AudioProcessing::builder()
        .config(config)
        .capture_config(StreamConfig::new(RATE, 1))
        .render_config(StreamConfig::new(RATE, 1))
        .build()
}

fn run_self_test() {
    let mut apm = new_apm();
    let total_frames = 300; // 3.0 s
    let delay_frames = 4; // 40 ms speaker-to-mic propagation delay
    let mut ring: VecDeque<[f32; FRAME]> = VecDeque::new();
    let mut before_sq = 0.0f64;
    let mut after_sq = 0.0f64;
    let mut measured_n = 0usize;

    for f in 0..total_frames {
        let mut far = [0.0f32; FRAME];
        for i in 0..FRAME {
            let t = (f * FRAME + i) as f32 / RATE as f32;
            // Multi-tone speech-like render signal
            far[i] = 0.25 * (2.0 * std::f32::consts::PI * 240.0 * t).sin()
                + 0.15 * (2.0 * std::f32::consts::PI * 520.0 * t).sin();
        }
        let mut far_out = [0.0f32; FRAME];
        apm.process_render_f32(&[&far], &mut [&mut far_out]).expect("render");
        ring.push_back(far);

        let echo = if ring.len() > delay_frames {
            ring.pop_front().unwrap()
        } else {
            [0.0f32; FRAME]
        };
        let mut near = [0.0f32; FRAME];
        for i in 0..FRAME {
            near[i] = 0.45 * echo[i];
        }
        let mut clean = [0.0f32; FRAME];
        apm.process_capture_f32(&[&near], &mut [&mut clean]).expect("capture");

        // Measure after 1.5 s convergence
        if f >= 150 {
            before_sq += near.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>();
            after_sq += clean.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>();
            measured_n += FRAME;
        }
    }

    let in_rms = (before_sq / measured_n as f64).sqrt() as f32;
    let out_rms = (after_sq / measured_n as f64).sqrt() as f32;
    println!(
        "aec_probe self-test: in_rms={in_rms:.5} out_rms={out_rms:.5} attenuation={:.2} dB",
        db_drop(in_rms, out_rms)
    );
}

fn resample_linear(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || x.is_empty() {
        return x.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let n = (x.len() as f64 / ratio) as usize;
    (0..n)
        .map(|i| {
            let p = i as f64 * ratio;
            let k = p as usize;
            let frac = (p - k as f64) as f32;
            let a = x[k.min(x.len() - 1)];
            let b = x[(k + 1).min(x.len() - 1)];
            a + (b - a) * frac
        })
        .collect()
}

fn to_mono_16k(data: &[f32], channels: usize, sr: u32) -> Vec<f32> {
    let mono: Vec<f32> = if channels <= 1 {
        data.to_vec()
    } else {
        data.chunks_exact(channels)
            .map(|c| c.iter().sum::<f32>() / channels as f32)
            .collect()
    };
    resample_linear(&mono, sr, RATE)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--self-test") {
        run_self_test();
        return;
    }

    let seconds: u64 = args
        .iter()
        .position(|a| a == "--seconds")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);

    let host = cpal::default_host();
    let Some(mic_dev) = host.default_input_device() else {
        eprintln!("aec_probe: no input device found (run with --self-test for offline check)");
        return;
    };
    let Some(spk_dev) = host.default_output_device() else {
        eprintln!("aec_probe: no output device found");
        return;
    };

    let mic_cfg = match mic_dev.default_input_config() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("aec_probe: mic config unavailable ({e})");
            return;
        }
    };
    let spk_cfg = match spk_dev.default_output_config() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("aec_probe: loopback config unavailable ({e})");
            return;
        }
    };
    let mic_ch = mic_cfg.channels() as usize;
    let mic_sr = mic_cfg.sample_rate().0;
    let spk_ch = spk_cfg.channels() as usize;
    let spk_sr = spk_cfg.sample_rate().0;

    let mic_q = Arc::new(Mutex::new(VecDeque::<f32>::new()));
    let spk_q = Arc::new(Mutex::new(VecDeque::<f32>::new()));
    let mic_q2 = mic_q.clone();
    let spk_q2 = spk_q.clone();

    let mic_stream = match mic_cfg.sample_format() {
        SampleFormat::F32 => mic_dev.build_input_stream(
            &mic_cfg.config(),
            move |d: &[f32], _| {
                if let Ok(mut q) = mic_q2.lock() {
                    q.extend(to_mono_16k(d, mic_ch, mic_sr));
                }
            },
            |e| eprintln!("mic error: {e}"),
            None,
        ),
        _ => {
            eprintln!("aec_probe: only f32 mic format supported in probe");
            return;
        }
    }
    .expect("mic stream");

    let spk_stream = match spk_cfg.sample_format() {
        SampleFormat::F32 => spk_dev.build_input_stream(
            &spk_cfg.config(),
            move |d: &[f32], _| {
                if let Ok(mut q) = spk_q2.lock() {
                    q.extend(to_mono_16k(d, spk_ch, spk_sr));
                }
            },
            |e| eprintln!("loopback error: {e}"),
            None,
        ),
        _ => {
            eprintln!("aec_probe: only f32 loopback format supported in probe");
            return;
        }
    }
    .expect("loopback stream");

    mic_stream.play().expect("mic play");
    spk_stream.play().expect("spk play");
    println!("aec_probe: capturing for {seconds}s — play TTS or audio on speakers...");

    let mut apm = new_apm();
    let mut in_buf = Vec::new();
    let mut out_buf = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(seconds);
    while std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        let mut far = [0.0f32; FRAME];
        let mut near = [0.0f32; FRAME];
        let mut far_out = [0.0f32; FRAME];
        let mut clean = [0.0f32; FRAME];
        loop {
            let have_far = {
                let mut q = spk_q.lock().unwrap();
                if q.len() >= FRAME {
                    for s in &mut far {
                        *s = q.pop_front().unwrap();
                    }
                    true
                } else {
                    false
                }
            };
            let have_near = {
                let mut q = mic_q.lock().unwrap();
                if q.len() >= FRAME {
                    for s in &mut near {
                        *s = q.pop_front().unwrap();
                    }
                    true
                } else {
                    false
                }
            };
            if !have_far && !have_near {
                break;
            }
            if have_far {
                let _ = apm.process_render_f32(&[&far], &mut [&mut far_out]);
            }
            if have_near {
                let _ = apm.process_capture_f32(&[&near], &mut [&mut clean]);
                in_buf.extend_from_slice(&near);
                out_buf.extend_from_slice(&clean);
            }
        }
    }
    let in_r = rms(&in_buf);
    let out_r = rms(&out_buf);
    println!(
        "aec_probe live: samples={} in_rms={in_r:.5} out_rms={out_r:.5} attenuation={:.2} dB",
        in_buf.len(),
        db_drop(in_r, out_r)
    );
}
