//! Compiles the REAL NEXUS hand modules (by path) so synthetic landmark traces can be driven through the
//! production engine and filter. Run: `cargo run --release` in `scripts/hand-bench`.
#![allow(dead_code)]
#[path = "../../../src-tauri/src/hand/engine.rs"]
pub mod engine;
#[path = "../../../src-tauri/src/hand/filter.rs"]
pub mod filter;
#[path = "../../../src-tauri/src/hand/gesture.rs"]
pub mod gesture;
#[path = "../../../src-tauri/src/hand/pose.rs"]
pub mod pose;
#[path = "../../../src-tauri/src/hand/snap.rs"]
pub mod snap;
