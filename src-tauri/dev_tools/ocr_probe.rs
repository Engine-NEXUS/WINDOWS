//! OCR probe (T0 of the screen-translate plan): can this laptop read Japanese / Chinese / Korean
//! text from a screenshot, how fast, and how well?
//!
//! Uses the same Windows.Media.Ocr engine NEXUS already uses for "analyse my screen". For every
//! installed OCR language (or the ones you name) it reads the image, repeats the pass a few times
//! for timing, and prints line count, text and the first lines with their boxes. Read-only: it
//! changes no setting and sends nothing anywhere. Text goes to stdout (and --out if given).
//!
//! Usage (from src-tauri):
//!   cargo run --release --example ocr_probe -- --list
//!   cargo run --release --example ocr_probe -- --image C:\path\to\shot.png
//!   ... --image shot.png --lang ja,zh-Hans-CN --repeat 5 --out ../docs/testing/runs/ocr
//!
//! How to get a test image: open a Japanese or Chinese page in the browser, press Win+Shift+S,
//! save the snip as a PNG. Missing language? Install it in Settings > Time & language > Language
//! & region > Add a language (the "Optical character recognition" optional feature).

use std::path::PathBuf;
use std::time::Instant;

use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapDecoder, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn installed() -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(list) = OcrEngine::AvailableRecognizerLanguages() {
        for i in 0..list.Size().unwrap_or(0) {
            if let Ok(l) = list.GetAt(i) {
                out.push((
                    l.LanguageTag().map(|t| t.to_string()).unwrap_or_default(),
                    l.DisplayName().map(|t| t.to_string()).unwrap_or_default(),
                ));
            }
        }
    }
    out
}

fn load_bitmap(bytes: &[u8]) -> Option<SoftwareBitmap> {
    let stream = InMemoryRandomAccessStream::new().ok()?;
    let writer = DataWriter::CreateDataWriter(&stream).ok()?;
    writer.WriteBytes(bytes).ok()?;
    writer.StoreAsync().ok()?.get().ok()?;
    writer.FlushAsync().ok()?.get().ok()?;
    writer.DetachStream().ok()?;
    stream.Seek(0).ok()?;
    let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.get().ok()?;
    decoder.GetSoftwareBitmapAsync().ok()?.get().ok()
}

fn main() {
    unsafe {
        let _ = CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED);
    }
    let args: Vec<String> = std::env::args().collect();
    let langs = installed();
    println!("Installed OCR languages ({}):", langs.len());
    for (tag, name) in &langs {
        println!("  - {tag}  ({name})");
    }
    let wanted_cjk = ["ja", "zh-Hans", "zh-Hant", "ko"];
    for w in wanted_cjk {
        let have = langs.iter().any(|(t, _)| t.to_lowercase().starts_with(&w.to_lowercase()));
        println!("  {} {}", if have { "[ok]     " } else { "[missing]" }, w);
    }
    if args.iter().any(|a| a == "--list") {
        return;
    }

    let Some(image) = arg(&args, "--image") else {
        println!("\nNo --image given. Pass a PNG/JPG screenshot (Win+Shift+S, save).");
        return;
    };
    let repeat: usize = arg(&args, "--repeat").and_then(|s| s.parse().ok()).unwrap_or(3).max(1);
    let out_dir = arg(&args, "--out").map(PathBuf::from);
    let only: Option<Vec<String>> = arg(&args, "--lang").map(|s| s.split(',').map(|x| x.trim().to_lowercase()).collect());

    let bytes = match std::fs::read(&image) {
        Ok(b) => b,
        Err(e) => {
            println!("RESULT: cannot read {image}: {e}");
            std::process::exit(2);
        }
    };
    let Some(bmp) = load_bitmap(&bytes) else {
        println!("RESULT: could not decode {image} as an image");
        std::process::exit(2);
    };
    let (w, h) = (bmp.PixelWidth().unwrap_or(0), bmp.PixelHeight().unwrap_or(0));
    println!("\nImage: {image} ({w}x{h}, {} bytes)", bytes.len());
    if w as u32 > OcrEngine::MaxImageDimension().unwrap_or(10240) || h as u32 > OcrEngine::MaxImageDimension().unwrap_or(10240) {
        println!("WARNING: larger than the OCR engine's max dimension; results will be empty. Crop or scale it.");
    }

    for (tag, _) in &langs {
        if let Some(o) = &only {
            if !o.iter().any(|x| tag.to_lowercase().starts_with(x)) {
                continue;
            }
        }
        let Ok(lang) = Language::CreateLanguage(&windows::core::HSTRING::from(tag.as_str())) else { continue };
        let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) else {
            println!("\n[{tag}] engine could not be created");
            continue;
        };
        let mut times = Vec::new();
        let mut last = None;
        for _ in 0..repeat {
            let t = Instant::now();
            let r = engine.RecognizeAsync(&bmp).and_then(|a| a.get());
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            if let Ok(r) = r {
                last = Some(r);
            }
        }
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = times[times.len() / 2];
        let Some(result) = last else {
            println!("\n[{tag}] recognise failed");
            continue;
        };
        let lines = result.Lines().ok();
        let n = lines.as_ref().and_then(|l| l.Size().ok()).unwrap_or(0);
        let mut text = String::new();
        let mut shown = 0;
        println!("\n[{tag}] lines={n} median={median:.0}ms min={:.0}ms max={:.0}ms", times[0], times[times.len() - 1]);
        if let Some(l) = &lines {
            for i in 0..n {
                let Ok(line) = l.GetAt(i) else { continue };
                let t = line.Text().map(|x| x.to_string()).unwrap_or_default();
                text.push_str(&t);
                text.push('\n');
                if shown < 8 {
                    let mut bx = (i32::MAX, i32::MAX, 0i32, 0i32);
                    if let Ok(words) = line.Words() {
                        for j in 0..words.Size().unwrap_or(0) {
                            if let Ok(b) = words.GetAt(j).and_then(|x| x.BoundingRect()) {
                                bx.0 = bx.0.min(b.X as i32);
                                bx.1 = bx.1.min(b.Y as i32);
                                bx.2 = bx.2.max((b.X + b.Width) as i32);
                                bx.3 = bx.3.max((b.Y + b.Height) as i32);
                            }
                        }
                    }
                    println!("  {:>3}: [{},{} - {},{}] {}", i, bx.0, bx.1, bx.2, bx.3, t);
                    shown += 1;
                }
            }
        }
        if let Some(d) = &out_dir {
            let _ = std::fs::create_dir_all(d);
            let _ = std::fs::write(d.join(format!("ocr_{tag}.txt")), &text);
        }
    }
    println!("\nRead the text above: the right language should give clean lines; wrong ones give garbage or nothing.");
}
