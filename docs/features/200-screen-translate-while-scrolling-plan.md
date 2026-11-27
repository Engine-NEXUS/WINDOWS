# 200 — "Nexus, translate this to English" (screen translation that keeps working while you scroll)

Status: PLAN ONLY (2026-11-25). Nothing built except the read-only probe `src-tauri/dev_tools/ocr_probe.rs`.
Related: the live meeting-translate plan (loopback probe `loopback_probe.rs`), analyse-my-screen (`ocr.rs`, `screen_tour.rs`).

## 1. What the owner asked

Say "Nexus, translate this to English" while Japanese or Chinese text is on screen. The translation must stay correct while the owner scrolls, like Samsung's phone feature.

## 2. How the phone features work (what is documented vs inferred)

Documented:
- Bixby Vision text translate: camera or screen, tap Text then Translate, needs a data connection (cloud assisted). Samsung support pages.
- Galaxy AI Live Translate (calls, keyboard): on-device model. Samsung Research interview, TechCrunch 2024.
- On Galaxy phones, Circle to Search / Lens are Google's. Google Research blog: whole sentences are translated (not word by word), the translation is re-flowed into lines of similar length, font size is matched.

Inferred (no official write-up of the scroll tracking exists; a generic system-design article describes it):
1. capture frame, 2. detect text boxes, 3. OCR with language detection, 4. group lines into sentences, 5. translate, 6. paint background-coloured mask + translated text in the same box, 7. track the boxes between frames (scroll offset), re-OCR only newly exposed areas, 8. cache source -> translation.

The "feels live while scrolling" part is step 7 plus step 8.

## 3. What NEXUS already has

| Piece | Where | Note |
|---|---|---|
| Screen capture (GDI) | `sidebar_backdrop::capture_region_bgra_public` | region or full monitor |
| OCR with line boxes | `ocr.rs` (`Windows.Media.Ocr`) | `engine()` uses the user's profile languages, else en-US |
| Overlay drawing + click-through | stage window, `TourOverlay.tsx` | hitbox rules from the click-blocking fix apply |
| Capture exclusion for our own overlay | `WDA_EXCLUDEFROMCAPTURE` | needed so OCR never reads our own translation |
| Translation | router (Cerebras -> Groq -> Gemini), keyless Google endpoint | free-BYOK policy kept |
| Browser URL / page text | `browser_url.rs`, UIA | alternative to OCR in browsers |

## 4. Measured so far (this laptop, 2026-11-25)

`ocr_probe --list`: installed OCR languages are **en-GB and en-US only**. Japanese, Chinese (Simplified and Traditional) and Korean are **missing**. So today NEXUS cannot read those scripts from the screen at all. Speed and accuracy on real CJK text are **not measured** (no language, no test image yet).

## 5. Design

Voice intent `TranslateScreen { target }` (also "translate this page", "stop translating"). Owned by a new `ScreenTranslateCenter`.

### 5.1 Text source, in order of preference
1. **Browser DOM/UIA text** when the foreground app is a browser: exact text, no OCR errors, works for any language, fastest. Gives text but not always pixel boxes; boxes come from UIA bounding rects.
2. **OCR** for everything else (PDFs, games, apps, images, video subtitles). Needs the CJK OCR language packs.
3. **Cloud vision** (Gemini, owner's key) as a fallback for pictures of text when OCR fails or the pack is missing. Counts against the free quota; one image per scan, not per frame.

### 5.2 Language detection
Detect script from the characters (kana -> Japanese, Han only -> Chinese, Hangul -> Korean) and pick the OCR engine per region. Windows OCR needs the language chosen up front; run the likely one first, fall back only when the text comes out empty.

### 5.3 Scrolling (the part that matters)
- **V1 (re-scan loop):** every 300-500 ms capture, OCR, diff against a cache keyed by normalised source text. New lines are translated; known lines reuse the cached translation. Boxes are redrawn from the latest OCR rects. Simple; boxes lag during a fast scroll.
- **V2 (motion-tracked):** estimate vertical scroll offset between frames (row-hash / phase correlation on a downscaled strip), move existing overlays by that offset immediately, and OCR only the newly exposed strip. Feels like the phone feature. Add only if V1 lag is judged too visible.
- Pause scanning when the screen is unchanged (hash of a downscaled frame) to keep CPU near zero.
- Sentence grouping: join OCR lines that belong to one paragraph (similar x, small vertical gap) before translating, otherwise CJK lines translate badly.

### 5.4 Drawing
- Translated text drawn in a box over the original (mask colour sampled from the box edge), font size fitted to the box. Fallback: one black capsule listing the visible translated lines when box placement is poor.
- Overlay excluded from capture; click-through except a small close control; Esc and "stop translating" end it.
- Hidden when a protected window (password manager etc.) is foreground, same refusal list as screen analysis.

### 5.5 Budget and limits
- Translation: batch new lines per scan into one request; keyless Google first (no quota), router for quality finals. Hard cap on requests per minute; spoken notice once if throttled.
- RAM: no new model. OCR is the OS engine. Target: no added resident memory beyond the overlay.
- Privacy: screen text goes to the translation service only for new, non-cached lines; nothing stored by default; a setting to force "browser text / local only".

## 6. Phases

| Phase | What | Gate |
|---|---|---|
| T0 | `ocr_probe`: list languages, then OCR a CJK screenshot, median ms per language | owner installs ja / zh-Hans / ko OCR, runs probe on a real screenshot; need readable lines and < 150 ms per pass |
| T1 | One-shot "translate this": scan once, overlay once, stop | reads and translates a page correctly |
| T2 | Scroll V1 re-scan with cache and paragraph grouping | usable while scrolling; CPU idle when still |
| T3 | Browser text path, per-app refusal list, Esc/voice stop, settings switch | full voice flow |
| T4 | Motion tracking (V2) only if lag is a problem | owner judges |

## 7. Risks

- CJK OCR packs are an optional Windows feature (about tens of MB each, per language). Setup must detect a missing pack and say how to add it, not fail silently.
- Windows OCR is weaker on vertical Japanese, stylised fonts and video frames.
- Paragraph grouping errors produce odd translations; browser text avoids this.
- Overlay drawing on a scrolling page can flicker; V1 needs a short fade, not a hard redraw.
- Same pitfalls as the other overlays: hitboxes expire, never leave a full-screen click blocker.

## 8. T0 run instructions (owner)

1. Windows Settings > Time & language > Language & region > Add a language (Japanese, Chinese Simplified, Korean as wanted); keep "Optical character recognition" ticked. No need to make it the display language.
2. Open a Japanese or Chinese page, press Win+Shift+S, save the snip as PNG.
3. From `src-tauri`:
   ```
   cargo run --release --example ocr_probe -- --list
   cargo run --release --example ocr_probe -- --image C:\path\shot.png --lang ja --repeat 5 --out ../docs/testing/runs/ocr
   ```
4. Send the printed block (the text is on your own screen; it is not uploaded anywhere by the probe).

## 9. Not verified

Everything about CJK on this machine: no pack installed, no image tested. All speed numbers and the phone feature's internal method are unverified (inferred from public descriptions).
