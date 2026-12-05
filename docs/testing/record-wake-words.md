# Recording wake words for NEXUS

500 short takes of **"nexus"**, **"hey nexus"** and **"okay nexus"** ("ok nexus" is the same words). Allow about an hour; you can stop and carry on later.

## Get it (Windows)
You need Git and Python 3.10 or newer.

```powershell
git clone --depth 1 --single-branch -b record https://github.com/Engine-NEXUS/WINDOWS nexus-record
```

```powershell
cd nexus-record
```

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\record-wake-friend.ps1
```

You do not need to build or install NEXUS. If NEXUS is running on this computer, quit it first.

## Each take
1. The screen shows the words, how far to sit, how loud to speak and whether a TV should be on.
2. Press Enter and say the words **straight away**. You have 2.5 seconds.
3. Press Enter again to keep it. If it says `PROBLEM`, Enter records it again. `r` repeats, `s` skips.

| Setting on screen | What to do |
|---|---|
| 30 cm / 150 cm | normal laptop distance / about two big steps away |
| whisper, normal, loud | speak that way |
| quiet / tv | silent room / a TV or video playing at normal volume |

Speak the way you normally would. Do not act or slow down.

## Sending it
The script writes `wake-friend1.zip` in the folder. Send that file directly (drive or chat). **Do not commit or push recordings**: this repository is public.

By sending it you agree that your voice recordings are used to test and improve NEXUS's wake word. Ask for them to be deleted at any time.

## For the owner
Unzip into a folder outside git and score it from `src-tauri` with `cargo run --release --example wake_replay -- --manifest <folder>/manifest.jsonl --split test` (use the manifest: the `master48k` folders hold the untouched 48 kHz takes and are not part of the score). Decide whether this speaker is used for testing or for training, never both.
