//! `cargo run --release --example hand_replay -- <trace.jsonl> [options]`
//!
//! Replays a Hand Mode landmark trace (settings `handTrace: true` writes `hand_trace.jsonl` in the app data folder)
//! through the real pointer engine and prints clicks, jitter and false-click rates. See `hand_eval.rs`.
//!
//! Options:
//!   --screen 1920x1080      screen size the engine maps to (default 1920x1080)
//!   --segments file.json    [{"name","start_ms","end_ms","epoch","kind"}]  (else the trace's own marks, else one segment)
//!   --truth file.json       [{"t_ms","x","y","epoch"}]  intended clicks, to score accuracy
//!   --json out.json         also write the report as JSON
//!   --unarmed               do not start armed (replay the arming gesture too)
//!   --gestures              enable the tab / window gestures
//!   --tol 10                hit tolerance in pixels
use nexus_lib::hand_eval::{parse_trace, render, replay, Options, Segment, Truth};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first().filter(|a| !a.starts_with("--")) else {
        eprintln!("usage: hand_replay <trace.jsonl> [--screen WxH] [--segments f.json] [--truth f.json] [--json out.json] [--unarmed] [--gestures] [--tol px]");
        std::process::exit(2);
    };
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("cannot read {path}: {e}");
        std::process::exit(2);
    });
    let frames = parse_trace(&text).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2);
    });
    let screen = arg(&args, "--screen")
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?))
        })
        .unwrap_or((1920.0, 1080.0));
    let mut opts = Options::new(screen);
    opts.armed = !args.iter().any(|a| a == "--unarmed");
    opts.gestures = args.iter().any(|a| a == "--gestures");
    if let Some(t) = arg(&args, "--tol").and_then(|s| s.parse::<f64>().ok()) {
        opts.hit_tol_px = t;
    }
    if let Some(f) = arg(&args, "--segments") {
        opts.segments = serde_json::from_str::<Vec<Segment>>(&std::fs::read_to_string(&f).expect("segments file")).expect("segments json");
    }
    if let Some(f) = arg(&args, "--truth") {
        opts.truth = serde_json::from_str::<Vec<Truth>>(&std::fs::read_to_string(&f).expect("truth file")).expect("truth json");
    }
    let report = replay(&frames, &opts);
    print!("{}", render(&report));
    if let Some(out) = arg(&args, "--json") {
        std::fs::write(&out, serde_json::to_string_pretty(&report).unwrap()).expect("write json");
        println!("report written to {out}");
    }
}
