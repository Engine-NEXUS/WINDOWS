"""Compare speaker-verification ONNX models on the owner's clips vs real other people.

Same trial design as the Rust speaker probe (src-tauri/dev_tools/speaker_probe.rs):
owner clips from wake_word_data/manifest.jsonl (speaker_id "owner"), grouped by recording
session; for each session with 10+ clips, enroll the first 5 and score the owner's clips from
the OTHER sessions and one Speech Commands clip from each of N real people.

Features: Kaldi-compatible 80-bin log mel filterbank (25 ms / 10 ms, povey window, 0.97
pre-emphasis, no dither) with per-utterance mean removal, the front end these models were
trained with. This script is for CHOOSING a model; the shipped number must come from the Rust
probe once the model is wired into the app.

    python scripts/speaker_model_compare.py --models wake_word_data/speaker_models \
        --speech-commands wake_word_data/public/raw/speech-commands --max-people 2000 \
        --json docs/testing/runs/speaker-model-compare-20261119.json

Read-only: audio stays on this machine; only --json (scores, no audio) is written.
"""
from __future__ import annotations

import argparse
import json
import time
import wave
from pathlib import Path

import numpy as np
import onnxruntime as ort

SR = 16000


def read_wav(path: Path) -> np.ndarray:
    with wave.open(str(path), "rb") as w:
        sr, ch, width, n = w.getframerate(), w.getnchannels(), w.getsampwidth(), w.getnframes()
        raw = w.readframes(n)
    if width == 2:
        x = np.frombuffer(raw, dtype="<i2").astype(np.float32) / 32768.0
    elif width == 4:
        x = np.frombuffer(raw, dtype="<i4").astype(np.float32) / 2147483648.0
    elif width == 1:
        x = (np.frombuffer(raw, dtype=np.uint8).astype(np.float32) - 128.0) / 128.0
    else:
        raise ValueError(f"{path}: {width}-byte samples")
    if ch > 1:
        x = x.reshape(-1, ch).mean(axis=1)
    if sr != SR:
        t = np.arange(int(len(x) * SR / sr)) * (sr / SR)
        x = np.interp(t, np.arange(len(x)), x).astype(np.float32)
    return x


def _mel_banks(num_bins: int = 80, n_fft: int = 512, low: float = 20.0, high: float = SR / 2) -> np.ndarray:
    mel = lambda f: 1127.0 * np.log(1.0 + f / 700.0)  # noqa: E731
    lo, hi = mel(low), mel(high)
    centers = lo + (hi - lo) * np.arange(num_bins + 2) / (num_bins + 1)
    freqs = mel(np.arange(n_fft // 2) * SR / n_fft)
    banks = np.zeros((num_bins, n_fft // 2), dtype=np.float32)
    for b in range(num_bins):
        l, c, r = centers[b], centers[b + 1], centers[b + 2]
        up = (freqs - l) / (c - l)
        down = (r - freqs) / (r - c)
        banks[b] = np.maximum(0.0, np.minimum(up, down))
    return banks


BANKS = _mel_banks()
N = 400
WINDOW = ((0.5 - 0.5 * np.cos(2 * np.pi * np.arange(N) / (N - 1))) ** 0.85).astype(np.float32)


def fbank(x: np.ndarray) -> np.ndarray:
    x = x * 32768.0
    if len(x) < N:
        x = np.pad(x, (0, N - len(x)))
    frames = 1 + (len(x) - N) // 160
    idx = np.arange(N)[None, :] + 160 * np.arange(frames)[:, None]
    f = x[idx].astype(np.float32)
    f = f - f.mean(axis=1, keepdims=True)
    f = np.concatenate([f[:, :1] - 0.97 * f[:, :1], f[:, 1:] - 0.97 * f[:, :-1]], axis=1)
    f = f * WINDOW
    spec = np.abs(np.fft.rfft(f, n=512, axis=1)[:, :256]) ** 2
    feats = np.log(np.maximum(spec @ BANKS.T, np.finfo(np.float32).eps))
    return (feats - feats.mean(axis=0, keepdims=True)).astype(np.float32)


class Model:
    def __init__(self, path: Path):
        opts = ort.SessionOptions()
        opts.intra_op_num_threads = 2
        self.s = ort.InferenceSession(str(path), opts, providers=["CPUExecutionProvider"])
        self.inp = self.s.get_inputs()[0].name
        self.name = path.stem
        self.meta = self.s.get_modelmeta().custom_metadata_map
        self.ms: list[float] = []

    def embed(self, x: np.ndarray) -> np.ndarray:
        feats = fbank(x)[None]
        t = time.perf_counter()
        e = self.s.run(None, {self.inp: feats})[0].reshape(-1)
        self.ms.append((time.perf_counter() - t) * 1000)
        return e / (np.linalg.norm(e) + 1e-9)


def owner_clips(manifest: Path) -> list[tuple[Path, str, str]]:
    root = manifest.parent
    out = []
    for line in manifest.read_text(encoding="utf8").splitlines():
        try:
            r = json.loads(line)
        except json.JSONDecodeError:
            continue
        if r.get("origin") == "human" and r.get("speaker_id") == "owner":
            p = root / r["audio"]
            if p.exists():
                out.append((p, r.get("session_id", ""), r.get("label", "")))
    return out


def speech_command_people(d: Path, max_people: int) -> list[Path]:
    """Same selection as the Rust probe: words sorted, files sorted, round robin, one clip per person."""
    words = sorted(p for p in d.iterdir() if p.is_dir() and not p.name.startswith("_"))
    lists = [sorted(w.glob("*.wav")) for w in words]
    seen, out, rnd = set(), [], 0
    while len(out) < max_people and any(rnd < len(l) for l in lists):
        for l in lists:
            if len(out) >= max_people:
                break
            if rnd >= len(l):
                continue
            spk = l[rnd].name.split("_nohash")[0]
            if spk not in seen:
                seen.add(spk)
                out.append(l[rnd])
        rnd += 1
    return out


def eer(own: np.ndarray, oth: np.ndarray) -> tuple[float, float]:
    best = (9.0, 0.0, 0.0)
    for t in np.linspace(-1, 1, 801):
        frr, far = float((own < t).mean()), float((oth >= t).mean())
        if abs(frr - far) < best[0]:
            best = (abs(frr - far), (frr + far) / 2, float(t))
    return best[1], best[2]


def at_far(own: np.ndarray, oth: np.ndarray, far: float) -> tuple[float, float]:
    t = float(np.quantile(oth, 1 - far))
    return float((own < t).mean()), t


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--models", type=Path, required=True)
    ap.add_argument("--manifest", type=Path, default=Path("wake_word_data/manifest.jsonl"))
    ap.add_argument("--speech-commands", type=Path, required=True)
    ap.add_argument("--max-people", type=int, default=2000)
    ap.add_argument("--json", type=Path)
    a = ap.parse_args()

    owners = owner_clips(a.manifest)
    people = speech_command_people(a.speech_commands, a.max_people)
    print(f"owner clips {len(owners)}, other people {len(people)}")
    own_audio = [read_wav(p) for p, _, _ in owners]
    oth_audio = [read_wav(p) for p in people]

    report = {"owner_clips": len(owners), "other_people": len(people), "models": []}
    for mp in sorted(a.models.glob("*.onnx")):
        m = Model(mp)
        oe = np.stack([m.embed(x) for x in own_audio])
        xe = np.stack([m.embed(x) for x in oth_audio])
        sessions: dict[str, list[int]] = {}
        for i, (_, s, lab) in enumerate(owners):
            if lab == "positive":
                sessions.setdefault(s, []).append(i)
        own_s, oth_s, per = [], [], []
        for s, idx in sorted(sessions.items()):
            if len(idx) < 10:
                continue
            centroid = oe[idx[:5]].mean(axis=0)
            centroid /= np.linalg.norm(centroid)
            others = [i for i, (_, ss, _) in enumerate(owners) if ss != s]
            o = oe[others] @ centroid
            x = xe @ centroid
            own_s.append(o)
            oth_s.append(x)
            e, _ = eer(o, x)
            per.append({"session": s, "eer": e})
        own_all, oth_all = np.concatenate(own_s), np.concatenate(oth_s)
        e, t = eer(own_all, oth_all)
        frr1, t1 = at_far(own_all, oth_all, 0.01)
        frr01, t01 = at_far(own_all, oth_all, 0.001)
        row = {
            "model": m.name, "size_mb": round(mp.stat().st_size / 1048576, 1), "dim": int(oe.shape[1]),
            "pooled_eer": e, "eer_threshold": t, "frr_at_far_1pct": frr1, "threshold_far_1pct": t1,
            "frr_at_far_0_1pct": frr01, "threshold_far_0_1pct": t01,
            "median_owner": float(np.median(own_all)), "median_other": float(np.median(oth_all)),
            "median_ms_per_clip": float(np.median(m.ms)), "sessions": per,
            "metadata": {k: v for k, v in m.meta.items() if len(v) < 200},
        }
        report["models"].append(row)
        print(f"{m.name:<52} EER {e*100:5.2f}%  FRR@FAR1% {frr1*100:5.1f}%  FRR@FAR0.1% {frr01*100:5.1f}%  "
              f"owner {row['median_owner']:.2f} other {row['median_other']:.2f}  {row['median_ms_per_clip']:.0f} ms")
    if a.json:
        a.json.write_text(json.dumps(report, indent=2), encoding="utf8")
        print("wrote", a.json)


if __name__ == "__main__":
    main()
