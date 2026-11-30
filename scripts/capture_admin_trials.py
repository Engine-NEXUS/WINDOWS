"""Record YOUR OWN face and voice, together, for the Administrator voice+face measurements.

Why: the false-accept / false-reject rates of the face and voice checks can only be measured on real
captures from your laptop camera and microphone, in the rooms you actually use. The server has no camera.
Each "trial" is one short take: ~3 s of camera frames AND the microphone at the same time, while you say
"Nexus, it's me" - the same moment the real ceremony will check.

Kinds of take (run each in several rooms and lighting conditions):
  enroll   15 takes, head turned a little differently each time (the app enrols from takes like these)
  genuine  20 takes, you, normally, as you would use it day to day (measures false rejects)
  attack   takes where something ELSE is shown to the camera/mic (measures false accepts):
             --attack photo-screen   a photo of you on a phone or screen held to the camera
             --attack video-screen   a video of you speaking, played on a phone held to the camera
             --attack voice-replay   your recorded voice played from a speaker while your face is NOT there
             --attack print          a printed photo of you
           Only use your OWN photos/videos/voice. Nobody else is recorded by this tool.

PRIVACY: this records your face and voice. It asks you to type a consent phrase, writes only inside
admin_trials/ (git-ignored), never uploads anything and never touches the network. Raw faces are
biometric data: keep the folder local; copy it to the training server only if you choose to.

Usage:
  python scripts/capture_admin_trials.py --kind enroll  --room desk-bright  --lighting bright
  python scripts/capture_admin_trials.py --kind genuine --room desk-bright  --lighting bright --count 20
  python scripts/capture_admin_trials.py --kind attack --attack video-screen --room desk-bright --lighting bright --count 10
  python scripts/capture_admin_trials.py --list
  python scripts/capture_admin_trials.py --selftest      # no camera/mic: checks the file layout only

Window controls: SPACE starts the next take, S skips, ESC stops. A take is discarded if the camera
delivers fewer than 15 frames or the microphone stays silent.

Requires: pip install opencv-python sounddevice numpy scipy
"""
from __future__ import annotations

import argparse
import datetime
import json
import sys
import tempfile
import time
import wave
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
OUT_DEFAULT = ROOT / "admin_trials"
SR = 16000
TAKE_SECONDS = 3.0
FPS_TARGET = 10
MIN_FRAMES = 15
CONSENT = "i am recording my own face and voice"
HEAD_HINTS = ["straight at the camera", "turn slightly left", "turn slightly right", "chin up a little", "chin down a little",
              "tilt head left", "tilt head right", "straight, smile", "straight, neutral", "lean back a bit",
              "lean closer", "look just above the camera", "look just below the camera", "straight, glasses off/on", "straight"]
KINDS = ("enroll", "genuine", "attack")
ATTACKS = ("photo-screen", "video-screen", "voice-replay", "print")


class Camera:
    """OpenCV camera."""

    def __init__(self, index: int):
        import cv2
        self.cv2 = cv2
        self.cap = cv2.VideoCapture(index, cv2.CAP_DSHOW if sys.platform == "win32" else 0)
        if not self.cap.isOpened():
            raise SystemExit(f"Camera {index} did not open (is another app using it?).")
        self.name = f"camera-{index}"

    def read(self):
        ok, frame = self.cap.read()
        return frame if ok else None

    def close(self):
        self.cap.release()


class Mic:
    """sounddevice microphone at 16 kHz mono."""

    def __init__(self):
        import sounddevice as sd
        self.sd = sd
        try:
            self.name = sd.query_devices(kind="input")["name"]
        except Exception:
            self.name = "default-input"

    def start(self, seconds: float):
        self.buf = self.sd.rec(int(seconds * SR), samplerate=SR, channels=1, dtype="float32")

    def finish(self) -> np.ndarray:
        self.sd.wait()
        return self.buf.reshape(-1)


class FakeCamera:
    name = "fake-camera"

    def read(self):
        return (np.random.rand(240, 320, 3) * 255).astype(np.uint8)

    def close(self):
        pass


class FakeMic:
    name = "fake-mic"

    def start(self, seconds: float):
        t = np.arange(int(seconds * SR)) / SR
        self.buf = (0.2 * np.sin(2 * np.pi * 220 * t)).astype(np.float32)
        time.sleep(seconds)

    def finish(self) -> np.ndarray:
        return self.buf


def save_wav(path: Path, x: np.ndarray) -> None:
    pcm = (np.clip(x, -1, 1) * 32767).astype("<i2")
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(pcm.tobytes())


def next_id(session: Path) -> int:
    ids = [int(p.name.split("_")[1]) for p in session.glob("trial_*") if p.name.split("_")[1].isdigit()]
    return max(ids, default=0) + 1


def record_take(cam, mic, show, hint: str):
    """Capture frames and audio at the same time. Returns (frames, audio, seconds)."""
    mic.start(TAKE_SECONDS)
    frames, t0, gap = [], time.perf_counter(), 1.0 / FPS_TARGET
    nxt = t0
    while time.perf_counter() - t0 < TAKE_SECONDS:
        f = cam.read()
        now = time.perf_counter()
        if f is not None and now >= nxt:
            frames.append(f)
            nxt += gap
            show(f, f"SAY: Nexus, it's me   ({hint})")
    return frames, mic.finish(), time.perf_counter() - t0


def validate(frames, audio) -> str | None:
    if len(frames) < MIN_FRAMES:
        return f"only {len(frames)} frames from the camera (need {MIN_FRAMES})"
    if float(np.sqrt(np.mean(audio ** 2))) < 0.002:
        return "microphone was silent"
    return None


def save_take(session: Path, frames, audio, meta: dict, write_jpg) -> Path:
    d = session / f"trial_{meta['trial']:04d}"
    (d / "frames").mkdir(parents=True)
    for i, f in enumerate(frames):
        write_jpg(d / "frames" / f"{i:02d}.jpg", f)
    save_wav(d / "audio.wav", audio)
    (d / "meta.json").write_text(json.dumps(meta, indent=2), encoding="utf8")
    with (session.parent / "manifest.jsonl").open("a", encoding="utf8") as m:
        m.write(json.dumps(meta) + "\n")
    return d


def run(args, cam, mic, show, key, write_jpg) -> int:
    session = args.out / f"{args.room}"
    session.mkdir(parents=True, exist_ok=True)
    count = args.count or {"enroll": 15, "genuine": 20, "attack": 10}[args.kind]
    kept = 0
    for n in range(count):
        hint = HEAD_HINTS[n % len(HEAD_HINTS)] if args.kind == "enroll" else (args.attack or "normal")
        show(None, f"take {n + 1}/{count}: {hint}. SPACE = start, S = skip, ESC = stop")
        k = key(wait=True)
        if k == "esc":
            break
        if k == "s":
            continue
        for c in (3, 2, 1):
            show(None, str(c))
            time.sleep(0.6)
        frames, audio, secs = record_take(cam, mic, show, hint)
        problem = validate(frames, audio)
        if problem:
            show(None, "discarded: " + problem)
            print(f"  take {n + 1} discarded: {problem}")
            time.sleep(1.2)
            continue
        meta = {"trial": next_id(session), "kind": args.kind, "attack": args.attack if args.kind == "attack" else None,
                "room": args.room, "lighting": args.lighting, "hint": hint, "frames": len(frames),
                "fps": round(len(frames) / secs, 2), "seconds": round(secs, 2), "sample_rate": SR,
                "camera": cam.name, "microphone": mic.name,
                "frame_size": [int(frames[0].shape[1]), int(frames[0].shape[0])],
                "captured_at": datetime.datetime.now().isoformat(timespec="seconds"), "consent": CONSENT}
        d = save_take(session, frames, audio, meta, write_jpg)
        kept += 1
        print(f"  saved {d.relative_to(args.out)}  ({len(frames)} frames, {secs:.1f}s)")
    print(f"done: {kept} takes kept in {session}")
    return kept


def list_all(out: Path) -> None:
    mf = out / "manifest.jsonl"
    if not mf.exists():
        print("nothing recorded yet")
        return
    from collections import Counter
    c = Counter()
    for line in mf.read_text(encoding="utf8").splitlines():
        r = json.loads(line)
        c[(r["room"], r["lighting"], r["kind"] + (":" + r["attack"] if r.get("attack") else ""))] += 1
    for (room, light, kind), n in sorted(c.items()):
        print(f"{room:<20} {light:<8} {kind:<22} {n}")


def selftest() -> None:
    import cv2
    out = Path(tempfile.mkdtemp(prefix="admin_trials_selftest_"))
    ns = argparse.Namespace(out=out, room="selftest-room", lighting="bright", kind="enroll", attack=None, count=2)
    keys = iter(["space", "space"])
    n = run(ns, FakeCamera(), FakeMic(), lambda f, t: None, lambda wait=False: next(keys),
            lambda p, f: cv2.imwrite(str(p), f))
    rows = [json.loads(x) for x in (out / "manifest.jsonl").read_text(encoding="utf8").splitlines()]
    assert n == 2 and len(rows) == 2, (n, rows)
    d = out / "selftest-room" / "trial_0001"
    assert len(list((d / "frames").glob("*.jpg"))) >= MIN_FRAMES and (d / "audio.wav").exists() and (d / "meta.json").exists()
    with wave.open(str(d / "audio.wav")) as w:
        assert w.getframerate() == SR and w.getnchannels() == 1 and w.getnframes() > SR * 2.5
    assert validate([], np.zeros(10)) and validate([1] * 20, np.zeros(SR)) == "microphone was silent"
    ns2 = argparse.Namespace(**{**vars(ns), "kind": "attack", "attack": "video-screen", "count": 1})
    run(ns2, FakeCamera(), FakeMic(), lambda f, t: None, lambda wait=False: "space", lambda p, f: cv2.imwrite(str(p), f))
    assert [json.loads(x)["trial"] for x in (out / "manifest.jsonl").read_text(encoding="utf8").splitlines()] == [1, 2, 3]
    print("selftest ok:", out)


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--kind", choices=KINDS)
    ap.add_argument("--attack", choices=ATTACKS)
    ap.add_argument("--room")
    ap.add_argument("--lighting", choices=["bright", "dim", "backlit", "mixed"], default="bright")
    ap.add_argument("--count", type=int)
    ap.add_argument("--camera", type=int, default=0)
    ap.add_argument("--out", type=Path, default=OUT_DEFAULT)
    ap.add_argument("--list", action="store_true")
    ap.add_argument("--selftest", action="store_true")
    a = ap.parse_args()
    if a.selftest:
        return selftest()
    if a.list:
        return list_all(a.out)
    if not a.kind or not a.room:
        ap.error("--kind and --room are required")
    if a.kind == "attack" and not a.attack:
        ap.error("--attack is required for --kind attack")
    if a.kind != "attack" and a.attack:
        ap.error("--attack only goes with --kind attack")
    print(__doc__.split("Usage:")[0])
    if input(f'Type exactly "{CONSENT}" to continue: ').strip().lower() != CONSENT:
        raise SystemExit("Consent phrase not typed. Nothing recorded.")
    import cv2
    cam, mic = Camera(a.camera), Mic()
    win = "NEXUS admin trials"

    def show(frame, text):
        img = frame.copy() if frame is not None else np.zeros((360, 640, 3), np.uint8)
        cv2.putText(img, text, (12, 30), cv2.FONT_HERSHEY_SIMPLEX, 0.7, (255, 255, 255), 2, cv2.LINE_AA)
        cv2.imshow(win, img)
        cv2.waitKey(1)

    def key(wait=False):
        while True:
            k = cv2.waitKey(50) & 0xFF
            if k == 27:
                return "esc"
            if k in (ord("s"), ord("S")):
                return "s"
            if k == 32:
                return "space"

    try:
        run(a, cam, mic, show, key, lambda p, f: cv2.imwrite(str(p), f, [cv2.IMWRITE_JPEG_QUALITY, 90]))
    finally:
        cam.close()
        cv2.destroyAllWindows()


if __name__ == "__main__":
    main()
