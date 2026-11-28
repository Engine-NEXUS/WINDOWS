//! Loopback probe (T0 of the live-translate plan): can NEXUS hear what the computer is playing?
//!
//! Opens the default OUTPUT device as a WASAPI loopback capture (cpal does this when an input
//! stream is built on an output device), records N seconds, and reports per-second level,
//! silence share and clipping, then writes a 16 kHz mono WAV ready for STT.
//! Read-only: it plays nothing and changes no setting. Audio stays in the output folder.
//!
//! Usage (from src-tauri), with speech playing on the default output:
//!   cargo run --release --example loopback_probe -- --seconds 60 --out ../docs/testing/runs/loopback
//!   ... -- --list    (only list output devices)

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn write_wav(path: &PathBuf, samples: &[f32], rate: u32) -> std::io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    let data_len = (samples.len() * 2) as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data_len).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&rate.to_le_bytes())?;
    f.write_all(&(rate * 2).to_le_bytes())?;
    f.write_all(&2u16.to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&data_len.to_le_bytes())?;
    for s in samples {
        f.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
    }
    Ok(())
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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seconds: u64 = arg(&args, "--seconds").and_then(|s| s.parse().ok()).unwrap_or(60);
    let out_dir = PathBuf::from(arg(&args, "--out").unwrap_or_else(|| ".".into()));
    let host = cpal::default_host();

    println!("Output devices:");
    if let Ok(devs) = host.output_devices() {
        for d in devs {
            let name = d.name().unwrap_or_default();
            let cfg = d.default_output_config().map(|c| format!("{} Hz, {} ch, {:?}", c.sample_rate().0, c.channels(), c.sample_format())).unwrap_or_else(|e| format!("no config ({e})"));
            println!("  - {name}  [{cfg}]");
        }
    }
    if args.iter().any(|a| a == "--list") {
        return;
    }

    let Some(dev) = host.default_output_device() else {
        println!("RESULT: no default output device");
        std::process::exit(2);
    };
    let name = dev.name().unwrap_or_default();
    let cfg = match dev.default_output_config() {
        Ok(c) => c,
        Err(e) => {
            println!("RESULT: no output config: {e}");
            std::process::exit(2);
        }
    };
    let rate = cfg.sample_rate().0;
    let ch = cfg.channels() as usize;
    let fmt = cfg.sample_format();
    println!("\nCapturing loopback of: {name} ({rate} Hz, {ch} ch, {fmt:?}) for {seconds}s");

    let buf: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(rate as usize * seconds as usize)));
    let callbacks = Arc::new(Mutex::new(0u64));
    let err_fn = |e| eprintln!("stream error: {e}");
    let config: cpal::StreamConfig = cfg.clone().into();
    let b2 = buf.clone();
    let c2 = callbacks.clone();

    let mono = move |data: &[f32], store: &Arc<Mutex<Vec<f32>>>, ch: usize| {
        let mut g = store.lock().unwrap();
        for frame in data.chunks(ch.max(1)) {
            g.push(frame.iter().sum::<f32>() / frame.len() as f32);
        }
    };

    let stream = match fmt {
        SampleFormat::F32 => dev.build_input_stream(
            &config,
            move |d: &[f32], _| {
                *c2.lock().unwrap() += 1;
                mono(d, &b2, ch)
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => dev.build_input_stream(
            &config,
            move |d: &[i16], _| {
                *c2.lock().unwrap() += 1;
                let f: Vec<f32> = d.iter().map(|s| *s as f32 / 32768.0).collect();
                mono(&f, &b2, ch)
            },
            err_fn,
            None,
        ),
        other => {
            println!("RESULT: unsupported sample format {other:?}");
            std::process::exit(2);
        }
    };
    let stream = match stream {
        Ok(s) => s,
        Err(e) => {
            println!("RESULT: could not open loopback on the output device: {e}");
            std::process::exit(2);
        }
    };
    stream.play().expect("play");

    let start = Instant::now();
    let mut last_report = 0usize;
    while start.elapsed() < Duration::from_secs(seconds) {
        std::thread::sleep(Duration::from_millis(500));
        let g = buf.lock().unwrap();
        let sec = g.len() / rate as usize;
        if sec > last_report {
            let w = &g[(sec - 1) * rate as usize..sec * rate as usize];
            let rms = (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt();
            println!("  t={sec:>3}s  rms={rms:.4}");
            last_report = sec;
        }
    }
    drop(stream);

    let samples = buf.lock().unwrap().clone();
    let cb = *callbacks.lock().unwrap();
    let secs = samples.len() as f32 / rate as f32;
    let mut loud = 0;
    let mut silent = 0;
    let mut clipped = 0usize;
    let mut max_rms = 0f32;
    let whole = samples.len() / rate as usize;
    for s in 0..whole {
        let w = &samples[s * rate as usize..(s + 1) * rate as usize];
        let rms = (w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt();
        max_rms = max_rms.max(rms);
        if rms < 0.001 {
            silent += 1;
        }
        if rms > 0.01 {
            loud += 1;
        }
    }
    for x in &samples {
        if x.abs() >= 0.999 {
            clipped += 1;
        }
    }
    let _ = std::fs::create_dir_all(&out_dir);
    let wav = out_dir.join("loopback_16k_mono.wav");
    let r16 = resample_linear(&samples, rate, 16000);
    let wrote = write_wav(&wav, &r16, 16000).is_ok();

    println!("\n=== RESULT ===");
    println!("device={name} native={rate}Hz/{ch}ch/{fmt:?}");
    println!("captured={secs:.1}s callbacks={cb} (callbacks/s={:.1})", cb as f32 / secs.max(0.1));
    println!("seconds_with_audio(rms>0.01)={loud}/{whole}  silent_seconds(rms<0.001)={silent}/{whole}  max_second_rms={max_rms:.4}");
    println!("clipped_samples={clipped}");
    println!("wav_written={wrote} path={}", wav.display());
}
