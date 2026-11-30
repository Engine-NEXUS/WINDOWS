//! Voice Lock speaker embedding: WeSpeaker ResNet34 trained on VoxCeleb, run on ONNX Runtime.
//!
//! Replaces the openWakeWord speech embedding, which is built to ignore who is speaking and
//! accepted 99-100% of 2,000 other people (docs/testing/runs/speaker-probe-20261119.md). The
//! model and its front end (Kaldi-compatible 80-bin log mel filterbank, per-utterance mean
//! removal) must match what it was trained with; `scripts/speaker_model_compare.py` is the
//! Python reference this file is tested against.
//!
//! Model: wespeaker_en_voxceleb_resnet34.onnx (sherpa-onnx release "speaker-recongition-models"),
//! code Apache-2.0, weights CC BY 4.0 (follow the VoxCeleb licence). Credited in THIRD_PARTY_NOTICES.md.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Stored in every voice profile; a profile made with another model is refused.
pub const MODEL_ID: &str = "wespeaker-voxceleb-resnet34";
pub const MODEL_FILE: &str = "wespeaker_en_voxceleb_resnet34.onnx";
/// SHA-256 of the shipped model file; any other file is refused before loading.
pub const MODEL_SHA256: &str = "5ef208a9da1453335308a6b6f4e6dfbd7e183a38b604de0a57664f45d257fe94";
pub const DIM: usize = 256;

const SR: usize = 16_000;
const FRAME: usize = 400; // 25 ms
const SHIFT: usize = 160; // 10 ms
const NFFT: usize = 512;
const NBINS: usize = 80;
/// Shortest audio worth judging (0.5 s) and the longest window used (8 s, most energetic part).
pub const MIN_SAMPLES: usize = SR / 2;
pub const MAX_SAMPLES: usize = SR * 8;

/// Where the model lives inside the app's resource folder.
pub fn model_path(resource_dir: &Path) -> PathBuf {
    resource_dir.join("speaker").join(MODEL_FILE)
}

/// The most energetic stretch of at most 8 s. `None` for empty, too short, non-finite or
/// out-of-range audio, so a broken capture is never judged.
pub fn speech_window(audio: &[f32]) -> Option<&[f32]> {
    if audio.len() < MIN_SAMPLES || audio.iter().any(|s| !s.is_finite() || s.abs() > 1.0) {
        return None;
    }
    let width = audio.len().min(MAX_SAMPLES);
    let sq = |s: f32| f64::from(s) * f64::from(s);
    let mut energy: f64 = audio[..width].iter().map(|&s| sq(s)).sum();
    let (mut best, mut start) = (energy, 0);
    for end in width..audio.len() {
        energy += sq(audio[end]) - sq(audio[end - width]);
        if energy > best {
            best = energy;
            start = end + 1 - width;
        }
    }
    (best > 0.0).then_some(&audio[start..start + width])
}

struct Tables {
    window: Vec<f64>,
    banks: Vec<[f64; NFFT / 2]>,
}

fn tables() -> &'static Tables {
    static T: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let window = (0..FRAME)
            .map(|n| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * n as f64 / (FRAME - 1) as f64).cos()).powf(0.85))
            .collect();
        let mel = |f: f64| 1127.0 * (1.0 + f / 700.0).ln();
        let (lo, hi) = (mel(20.0), mel(SR as f64 / 2.0));
        let centers: Vec<f64> = (0..NBINS + 2).map(|i| lo + (hi - lo) * i as f64 / (NBINS + 1) as f64).collect();
        let banks = (0..NBINS)
            .map(|b| {
                let (l, c, r) = (centers[b], centers[b + 1], centers[b + 2]);
                let mut row = [0f64; NFFT / 2];
                for (k, w) in row.iter_mut().enumerate() {
                    let f = mel(k as f64 * SR as f64 / NFFT as f64);
                    *w = ((f - l) / (c - l)).min((r - f) / (r - c)).max(0.0);
                }
                row
            })
            .collect();
        Tables { window, banks }
    })
}

/// In-place iterative radix-2 FFT (length a power of two).
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f64::consts::PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (wr, wi) = ((ang * k as f64).cos(), (ang * k as f64).sin());
                let (a, b) = (start + k, start + k + len / 2);
                let (xr, xi) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                re[b] = re[a] - xr;
                im[b] = im[a] - xi;
                re[a] += xr;
                im[a] += xi;
            }
        }
        len <<= 1;
    }
}

/// Kaldi-compatible log mel filterbank (no dither, snip edges) with per-utterance mean removal.
/// Input: 16 kHz mono in [-1, 1]. Output: frames x 80, row-major, and the frame count.
pub fn fbank(samples: &[f32]) -> (Vec<f32>, usize) {
    let t = tables();
    let mut x: Vec<f64> = samples.iter().map(|&s| f64::from(s) * 32768.0).collect();
    if x.len() < FRAME {
        x.resize(FRAME, 0.0);
    }
    let frames = 1 + (x.len() - FRAME) / SHIFT;
    let mut out = vec![0f64; frames * NBINS];
    let (mut re, mut im) = (vec![0f64; NFFT], vec![0f64; NFFT]);
    for f in 0..frames {
        let seg = &x[f * SHIFT..f * SHIFT + FRAME];
        let mean = seg.iter().sum::<f64>() / FRAME as f64;
        re.iter_mut().for_each(|v| *v = 0.0);
        im.iter_mut().for_each(|v| *v = 0.0);
        let mut prev = seg[0] - mean;
        for n in 0..FRAME {
            let cur = seg[n] - mean;
            let pre = if n == 0 { cur - 0.97 * cur } else { cur - 0.97 * prev };
            re[n] = pre * t.window[n];
            prev = cur;
        }
        fft(&mut re, &mut im);
        let row = &mut out[f * NBINS..(f + 1) * NBINS];
        for (b, bank) in t.banks.iter().enumerate() {
            let e: f64 = (0..NFFT / 2).map(|k| bank[k] * (re[k] * re[k] + im[k] * im[k])).sum();
            row[b] = e.max(f64::from(f32::EPSILON)).ln();
        }
    }
    for b in 0..NBINS {
        let mean = (0..frames).map(|f| out[f * NBINS + b]).sum::<f64>() / frames as f64;
        (0..frames).for_each(|f| out[f * NBINS + b] -= mean);
    }
    (out.into_iter().map(|v| v as f32).collect(), frames)
}

/// Unit-length copy, or `None` for a zero or non-finite vector.
pub fn normalize(v: &[f32]) -> Option<Vec<f32>> {
    let n = v.iter().map(|x| f64::from(*x) * f64::from(*x)).sum::<f64>().sqrt();
    (n.is_finite() && n > 1e-9 && v.iter().all(|x| x.is_finite())).then(|| v.iter().map(|x| (f64::from(*x) / n) as f32).collect())
}

fn file_sha256(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path)?;
    Ok(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

pub struct SpeakerModel {
    session: Mutex<ort::session::Session>,
}

impl SpeakerModel {
    /// Load the model after checking its SHA-256; a different or damaged file is refused.
    pub fn load(path: &Path) -> Result<Self, String> {
        let hash = file_sha256(path).map_err(|e| format!("speaker model missing ({}): {e}", path.display()))?;
        if hash != MODEL_SHA256 {
            return Err(format!("speaker model checksum mismatch ({})", path.display()));
        }
        let session = ort::session::Session::builder()
            .map_err(|e| format!("speaker model: session builder: {e}"))?
            .with_intra_threads(2)
            .map_err(|e| format!("speaker model: threads: {e}"))?
            .commit_from_file(path)
            .map_err(|e| format!("speaker model: load failed: {e}"))?;
        Ok(Self { session: Mutex::new(session) })
    }

    /// Unit-length 256-dim embedding of the most energetic part of `audio` (16 kHz mono).
    /// `None` when the audio is unusable or the model fails: the caller treats that as unknown.
    pub fn embed(&self, audio: &[f32]) -> Option<Vec<f32>> {
        let window = speech_window(audio)?;
        let (feats, frames) = fbank(window);
        let input = ort::value::Tensor::<f32>::from_array(([1usize, frames, NBINS], feats.into_boxed_slice())).ok()?;
        let mut session = self.session.lock().ok()?;
        let outputs = session.run(ort::inputs!["feats" => input]).ok()?;
        let (_, data) = outputs[0].try_extract_tensor::<f32>().ok()?;
        if data.len() != DIM {
            return None;
        }
        normalize(data)
    }
}

/// One loaded model for the whole app (about 25 MB file), loaded on first use.
pub fn shared(resource_dir: &Path) -> Result<&'static SpeakerModel, String> {
    static MODEL: std::sync::OnceLock<SpeakerModel> = std::sync::OnceLock::new();
    if let Some(m) = MODEL.get() {
        return Ok(m);
    }
    let m = SpeakerModel::load(&model_path(resource_dir))?;
    Ok(MODEL.get_or_init(|| m))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rising sweep with changing loudness; the same formula is used for the Python reference.
    fn tone(n: usize) -> Vec<f32> {
        use std::f64::consts::PI;
        (0..n)
            .map(|i| {
                let t = i as f64 / SR as f64;
                (0.3 * (2.0 * PI * (200.0 + 300.0 * t) * t).sin() * (0.5 + 0.5 * (2.0 * PI * 3.0 * t).sin())
                    + 0.05 * (2.0 * PI * 1700.0 * t).sin()) as f32
            })
            .collect()
    }

    #[test]
    fn fft_matches_a_plain_dft() {
        let sig: Vec<f64> = (0..NFFT).map(|i| ((i * 7919) % 97) as f64 / 97.0 - 0.5).collect();
        let (mut re, mut im) = (sig.clone(), vec![0f64; NFFT]);
        fft(&mut re, &mut im);
        for k in [0, 1, 5, 100, 255, 256, 511] {
            let (mut r, mut i) = (0.0, 0.0);
            for (n, &x) in sig.iter().enumerate() {
                let a = -2.0 * std::f64::consts::PI * (k * n) as f64 / NFFT as f64;
                r += x * a.cos();
                i += x * a.sin();
            }
            assert!((re[k] - r).abs() < 1e-8 && (im[k] - i).abs() < 1e-8, "bin {k}");
        }
    }

    #[test]
    fn fbank_shape_and_mean_removal() {
        let (f, frames) = fbank(&tone(SR));
        assert_eq!(frames, 1 + (SR - FRAME) / SHIFT);
        assert_eq!(f.len(), frames * NBINS);
        for b in 0..NBINS {
            let mean: f32 = (0..frames).map(|t| f[t * NBINS + b]).sum::<f32>() / frames as f32;
            assert!(mean.abs() < 1e-3, "bin {b} mean {mean}");
        }
    }

    /// Values from scripts/speaker_model_compare.py `fbank` on the same tone (the Python reference).
    #[test]
    fn fbank_matches_the_python_reference() {
        let (f, _) = fbank(&tone(SR));
        for &(t, b, want) in REFERENCE {
            let got = f[t * NBINS + b];
            // Log energies: the Python side sums in float32, so near-empty bands differ by a few 1e-3.
            assert!((got - want).abs() < 1e-2, "frame {t} bin {b}: {got} vs {want}");
        }
    }

    pub(super) const REFERENCE: &[(usize, usize, f32)] = &[
        (0, 0, 0.61581), (0, 10, 2.0706), (3, 40, -0.00047779), (10, 5, 6.1514), (50, 79, 0.5449),
        (97, 20, 2.4942), (60, 60, -0.11024), (25, 33, -0.01534), (80, 12, -4.4956), (40, 70, 0.69647),
    ];

    /// Python (onnxruntime) embedding of `tone(2 s)` at these dimensions.
    const EMBED_REFERENCE: &[(usize, f32)] = &[
        (0, -0.115097), (1, -0.0384529), (2, -0.00773545), (3, -0.0503797), (50, 0.0132543),
        (100, 0.0413665), (150, 0.0750128), (200, -0.0116463), (255, 0.0217127),
    ];

    #[test]
    fn speech_window_refuses_broken_audio() {
        assert!(speech_window(&[]).is_none());
        assert!(speech_window(&tone(MIN_SAMPLES - 1)).is_none());
        assert!(speech_window(&vec![0.0; SR]).is_none(), "silence");
        let mut bad = tone(SR);
        bad[10] = f32::NAN;
        assert!(speech_window(&bad).is_none());
        bad[10] = 1.5;
        assert!(speech_window(&bad).is_none());
        assert_eq!(speech_window(&tone(SR)).unwrap().len(), SR);
    }

    #[test]
    fn speech_window_picks_the_loud_part_of_a_long_clip() {
        let mut a = vec![0.0f32; SR * 12];
        let loud = tone(SR * 3);
        a[SR * 7..SR * 10].copy_from_slice(&loud);
        let w = speech_window(&a).unwrap();
        assert_eq!(w.len(), MAX_SAMPLES);
        let start = w.as_ptr() as usize - a.as_ptr() as usize;
        let start = start / std::mem::size_of::<f32>();
        assert!(start <= SR * 7 && start + MAX_SAMPLES >= SR * 10, "window must cover the speech");
    }

    #[test]
    fn a_wrong_model_file_is_refused_before_loading() {
        let dir = std::env::temp_dir().join("nexus_speaker_model_test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(MODEL_FILE);
        std::fs::write(&p, b"not a model").unwrap();
        let err = SpeakerModel::load(&p).err().unwrap();
        assert!(err.contains("checksum"), "{err}");
        assert!(SpeakerModel::load(&dir.join("missing.onnx")).err().unwrap().contains("missing"));
    }

    #[test]
    fn normalize_rejects_zero_and_nan() {
        assert!(normalize(&[0.0; 4]).is_none());
        assert!(normalize(&[1.0, f32::NAN]).is_none());
        let n = normalize(&[3.0, 4.0]).unwrap();
        assert!((n[0] - 0.6).abs() < 1e-6 && (n[1] - 0.8).abs() < 1e-6);
    }

    /// The shipped model gives the same embedding as the Python reference for the same audio.
    #[test]
    fn shipped_model_loads_and_embeds() {
        let res = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources");
        let m = SpeakerModel::load(&model_path(&res)).expect("model in resources/speaker");
        let e = m.embed(&tone(SR * 2)).expect("embedding");
        assert_eq!(e.len(), DIM);
        let norm: f32 = e.iter().map(|x| x * x).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-4);
        for &(i, want) in EMBED_REFERENCE {
            assert!((e[i] - want).abs() < 2e-3, "dim {i}: {} vs {want}", e[i]);
        }
        assert!(m.embed(&vec![0.0; SR]).is_none(), "silence gives no embedding");
    }
}
