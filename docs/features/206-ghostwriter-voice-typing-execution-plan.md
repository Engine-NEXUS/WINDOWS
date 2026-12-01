# 206 — Ghostwriter: voice typing into any app (execution plan, 2026-11-29)

Plan only. No source was changed, nothing was built or run. It builds on the first-pass analysis in `docs/features/205-ghostwriter-as-voice-typing-plan.md`, checks it against the code, and goes further.

**Status (same day):** G1 and G5 are built and tested offline, not run live (`docs/changes/215-ghostwriter-is-voice-typing.md`). G2 to G4 and G6 to G8 are not built. §1 describes the code as it was before.

**How the claims are marked**

- **[code]**: read in the code today, with the file and line numbers.
- **[log]**: seen in `%APPDATA%\com.nexus.assistant.contributor\logs\nexus*.log`. Only counts and reasons are given; none of the owner's words are quoted.
- **[source]**: from a public page, linked in §7. "Second-hand" means a review or directory, not the vendor or the project itself.
- **[assumed]**: not checked. This includes every estimate and every target number.

Nothing here has been measured live. No typing run has its own log line in either current log file: there are no `[TYPE]` or `[DICT]` lines **[log]**.

**Review note (same day, second reader).** Checked in the code: S1 to S3, M2's one-line guess, M4, M5, M11, M13's text-only clipboard and M14. The log holds a shortened echo of the prompt ("Transcribe this English audio."), so G1's echo guard must catch partial echoes; the 28.6 % figure applies to the full prompt only. Not re-checked: the other items. **One change to G1:** do not make an unreadable password flag mean "continue". Loosen only the offscreen, enabled and runtime-id reads; when the password flag cannot be read, refuse, say so and keep the text in the chip. **Order:** run G5's phrase switch straight after G1.

---

## 1. Verdict on the current state

### 1.1 The defects you suspected

| # | Suspected defect | Verdict | Evidence |
|---|---|---|---|
| S1 | The command hallucination filter also runs on dictated text | **Confirmed** | Both typing paths call `stt::transcribe_samples` (`wakeword_oww.rs:4662` hands-free, `:4694` hold), which runs `filter_transcript_counted` → `evaluate_transcript` (`stt.rs:535`, `:809-812`, `:1039`) **[code]** |
| S1a | …it drops any sentence with a non-ASCII letter | **Confirmed** | `is_english_compatible_text` returns false unless every letter is `a-z`/`A-Z` (`stt.rs:998-1004`), so the whole sentence is rejected (`:1041-1043`). "café", "naïve", "Zoë" and "Müller" all lose the entire sentence **[code]**. The log shows 2 drops for this reason **[log]** |
| S1b | …it drops a lone "thank you", "you", "bye" | **Confirmed**, wider than you listed | The whole-utterance list at `stt.rs:1065-1071` also covers "thanks", "oh", "out", "it's a", "in the", "on the", "and then", "and the" and others. Saying "Thanks." into a chat is never typed **[code]**. 25 drops in the log **[log]** |
| S1c | …it drops sentences of 3+ words where under 30 % are common English words | **Confirmed** | `stt.rs:1130-1134`. The only escape is "the parser knows it as a command" (`is_known_command`). That escape is the wrong test for dictation: names, code terms and other languages are dropped **[code]**. The dictionary-ratio gate is the most frequent reason in the log (26) **[log]** |
| S1d | …it drops repetitions | **Confirmed** | `is_repetition_loop` (`stt.rs:1081-1085`) drops "I'm sorry. I'm sorry." and any other repeated block of two or more words. `without_repeated_ending` (`:1086-1095`) drops the whole sentence unless the rest is a known command **[code]**. 19 drops in the log **[log]** |
| S2 | `typing::sentence` returns silently on empty text | **Confirmed**, and the hold path is worse | Hands-free: `typing.rs:347-349` returns with no word said. Hold: `deliver_held` only logs "nothing heard" (`typing.rs:149-151`). Every hold outcome is silent too: `Refused(why)` is logged as "refused" and never spoken (`typing.rs:158-160`). An STT error in the hold path is only logged (`wakeword_oww.rs:4706-4710`) **[code]** |
| S3 | `dictation.rs` hides every insertion error behind one line | **Confirmed** | `dictation.rs:288-295` throws away the `Err(String)` and returns the fixed sentence "The target changed or typing failed…" **[code]** |
| S4 | Speech-to-text is fixed to English with a neutral prompt; no names are given | **Confirmed**, and the prompt is itself a defect | `STT_LANGUAGE = "en"` (`stt_groq.rs:81`). The dictation turns get `NEUTRAL_DECODER_PROMPT` = "Transcribe this English audio exactly as spoken." (`:76`) from `decoder_bias_for_turn` (`:105-115`) **[code]**. Groq's documentation says the prompt guides "style and context, not specific actions" (224 tokens) **[source: Groq STT]**. So an *instruction* is the wrong content. Whisper has echoed this prompt back as the transcript on silence: about 6 events in the old log (20 log lines) **[log]**. That echo is blocked today only because the dictionary-ratio gate happens to catch it: the full prompt has 2 of 7 words in the list, 28.6 % against a 30 % threshold **[code]**. A slightly different echo would pass the gate and be typed into the user's document **[assumed]** |

### 1.2 Defects you missed (ordered by harm)

**Typing or deleting in the wrong place**

- **M1. Undo can delete text in a different window.** Undo history is keyed by window *title* only (`dictation.rs:93-99`), and it presses Backspace N times into whatever window is in front (`:251-256`). Two windows titled "Untitled - Notepad", or two browser tabs with the same title, pass the check. Nothing verifies that the last N characters are still the inserted ones: if the user clicked elsewhere in the text, "scratch that" deletes their own words **[code]**.
- **M2. A line break can send a message early, or run a command in a terminal.** Spoken "new line" / "new paragraph" becomes `\n` unless the target is "single-line" (`dictation_text.rs:437-447`). Single-line is guessed from the process or title: WhatsApp, Telegram, Discord, Slack, or a title containing "search" (`dictation.rs:54-63`). Slack, Teams or Discord *in a browser*, Gmail chat and LinkedIn messages are not on that list, and there Enter usually sends. `\n` reaches the app as Enter or as a pasted newline (`keyboard.rs:33-40`), and which one depends on the text length **[code]**. How enigo types `\n` is **[assumed]** (that it sends Return).
- **M3. Two input paths for dictation.** While `DICTATION_ACTIVE` is set, any transcript that reaches the orchestrator is typed by `orchestrator.rs:1522-1557`. That path does not use typing.rs's window binding (`typing_block`) or its text-box check, and it runs on an async task, so it can interleave with the stream's own sentences. Nothing reviewed suppresses the ambient wake word during hands-free typing: the only `typing::active()` uses are at `hotkey.rs:136`, `orchestrator.rs:285` and `wakeword_oww.rs:1760` **[code]**. Whether a wake-word turn really reaches line 1522 during a stream is **[assumed]**; check it live.

**Words lost or altered**

- **M4. All capitals the speech engine produced are destroyed.** `words_of` lowercases every word (`dictation_text.rs:61`). `finish_word` restores only sentence starts, "I", weekdays and months (`:475-495`). So "John", "GitHub", "NASA", "iPhone", "Paris" come out as "john", "github", "nasa", "iphone", "paris". Leading and trailing symbols are also stripped (`:47-58`), so "C++" becomes "c", and "#tag" or "@name" lose the symbol **[code]**.
- **M5. The last sentence is lost when hands-free typing ends.** If the stream ends while a sentence is still being transcribed (Ctrl+Space at `hotkey.rs:136`, idle end, a meeting), that sentence is discarded (`wakeword_oww.rs:4665-4667`). In the hold path, a new capture starting during the cloud call (for example a wake word) makes the held text "stale" and it is silently dropped (`:4697-4699`) **[code]**.
- **M6. A sentence longer than 30 s is cut.** Hands-free captures end at 375 chunks, i.e. 30 s (`wakeword_oww.rs:3213`, `:3218-3220`). The two halves are transcribed separately, so the word at the cut can be garbled, and the second half starts capitalised **[code]**. The garbling is **[assumed]**.
- **M7. No audio padding at either end.** Hold and typing captures use the unseeded `start_stt_capture` (`wakeword_oww.rs:3225-3249`); only wake captures get a seed (`:3525`). The capture also ends on "the next audio chunk" after key-up (`:3263-3276`). A syllable spoken right at key-down, or still being finished at key-up, can be clipped **[code]** (the clipping itself is **[assumed]**).
- **M8. Quiet speech is never sent.** An RMS pre-gate below 0.005 returns `""` (`stt.rs:483-487`), and a phantom guard drops low-voice buffers (`wakeword_oww.rs:4530-4561`). Both paths are silent for typing (`:4544-4546`) **[code]**. For soft speakers this looks exactly like "it ignored me".
- **M9. Consecutive holds glue together.** A one-shot hold always uses joiner `""` (`dictation.rs:273-280`) and is capitalised in any multi-line field (`:234-236`). Two holds give "Hello there.How are you", and a hold in the middle of a sentence starts with a capital letter **[code]**.
- **M10. The dictionary matches single words only.** `dictionary.json` is compared one word at a time (`dictation_text.rs:387-392`), so a spoken key of two words ("next js") can never match **[code]**.

**False "typing failed"**

- **M11. A UIA read error counts as a failure.** `insert_text_checked` refuses if `is_password()` *errors* (`unwrap_or(true)`), if `is_offscreen()` errors (`unwrap_or(true)`), if `is_enabled()` errors (`unwrap_or(false)`), if `get_runtime_id()` errors, or if those reads take over 2 s (`desktop_native.rs:472-499`). Each of these becomes the generic line from S3. This is the most likely source of the "typing failed" the owner saw **[assumed]**: the reads are often slow or unsupported in Chromium/Electron when accessibility has just been turned on, and in custom-drawn controls.
- **M12. Each sentence can block the next for 2 s.** After sending, the verify loop polls for up to 2 s whenever the field's text does not match exactly (`desktop_native.rs:502-530`, `VERIFY_MS` in `desktop_control.rs:4`). Autocorrect, `\r\n` versus `\n`, and rich editors can all cause a mismatch. This runs on the single STT receiver thread (`wakeword_oww.rs:4657-4684`), so the next sentence's transcription waits behind it **[code]**. The delay is **[assumed]** (not measured).

**Clipboard**

- **M13. Pasting is unsafe for the user's clipboard.** `paste_text` (`keyboard.rs:47-89`):
  - It saves only *text*. An image or file list on the clipboard is replaced by an empty string.
  - It restores after a fixed 120 ms. A slow app that reads the clipboard later pastes the old content instead of the dictation **[assumed]**.
  - It puts every dictated sentence into Windows clipboard history and cloud clipboard sync.
  - The paste-or-type choice uses `text.len()` (bytes), not characters (`:34`).

  Microsoft documents the `ExcludeClipboardContentFromMonitorProcessing` and `CanIncludeInClipboardHistory` formats for keeping content out of history **[source: MS clipboard formats]**.

**Privacy**

- **M14. Dictated words are written to the log.** `stt.rs:539-541` logs every transcript at INFO, `stt.rs:1083`, `:1132` log filtered ones, and `:819-821` prints `[STT-DROP] heard '…'`. That breaks the promise in `typing.rs:514-520` ("the words are never logged") for everything dictated **[code]**. The log does contain full transcripts **[log]**.

**Noted, lower priority**

- **M15.** `sends_with_ctrl_enter` matches any title containing "outlook" or "gmail" (`typing.rs:416-419`). Harmless today because send needs the name **[code]**.
- **M16. Terminals probably cannot be typed into at all.** Windows Terminal's control is unlikely to be classed as a text box by `is_text_box` (`typing.rs:39-47`), so a hold there runs as a command and hands-free says "I can't see a text box" **[assumed]**. This is acceptable as a default, because a pasted newline in a terminal runs a command. It must be designed on purpose, not by accident (§3.1).
- **M17. Live-caption requests share the Groq free tier.** Interim captions use `whisper-large-v3` (`stt_groq.rs:268-270`). Groq lists 20 requests per minute and 2,000 per day per Whisper model, and bills at least 10 s per request **[source: Groq rate limits, Groq STT]** (the page labels the table as Developer-plan base limits; the free-tier values may be lower). Hands-free typing is one request per sentence, so a long session can reach 20 per minute **[assumed]**.

### 1.3 The draft room (`ghostwriter.rs`): remove it or keep it?

**Agree: remove it**, with one change to your proposal: give the room's best idea a home rather than deleting it.

The room writes a private draft that can only leave through WhatsApp **[code: ghostwriter.rs header, change 214]**. It also takes over every transcript while open (`orchestrator.rs:1114-1122`), so it is a second "everything you say is text" mode beside typing.rs. Two such modes, with different stop words ("done"/"discard" against "done"/"stop typing"), is how sentences end up in the wrong place.

What is worth keeping is "write it somewhere safe when there is no text box". Instead of the room, add a fallback (Phase G2): when nothing is typed, the text goes into the orb's "Not typed" chip with *Copy* and *Type again*.

"Take a letter" / "take dictation" / "ghostwriter" then start the typing engine. Removal deletes about 680 lines plus the orchestrator claim, card and tests. That is a net simplification **[code]**.

---

## 2. Target behaviour

| You do / say | What happens | How it is told apart |
|---|---|---|
| Hold **Ctrl+Space** with the cursor in a text field, speak, release | Text appears at the cursor, cleaned. A short tick sound when typed; nothing spoken | Hold ≥ hold threshold **and** a text field at key-down (`box_at_press`). Otherwise the hold is a command, as today |
| Tap Ctrl+Space | A command, as today | Tap |
| "Nexus, type for me" / "take dictation" / "ghostwriter" / "take a letter" | Hands-free: each sentence is typed until "done" | Parsed intent `StartDictation` (the room's triggers are merged in) |
| **Hands-free key** (owner decision D3) | Same as "type for me", without speaking | Key |
| During hands-free: "done" / "stop typing" (the whole utterance) | Ends; the text stays | Whole-utterance match (`typing::classify`) |
| "Nexus, send" (the whole utterance) | Presses the app's send key once, only in the window typed into | Name required (`classify`) |
| "scratch that" (whole utterance) | Removes the last insertion, **only** if that text is still right before the caret in the same control | Verified by reading the text (Phase G1) |
| "new line", "comma", "question mark" | Punctuation. "new line" in a chat or terminal becomes Shift+Enter or nothing, **never** a bare Enter | Per-app policy (§3.1) |
| "add X to my dictionary" / "X is spelled …" (G4) | Saved locally; used in the speech prompt and in replacements | Whole-utterance command, outside hands-free text |
| Select text, hold **Ctrl+Shift+Space** (proposal), "make this shorter" (G6) | The selection is replaced by the rewrite; the original is kept for "undo that" | A different key: never guessed from the words |
| Anything else while typing | Typed, word for word after cleanup, including "send me the file" and "remind me…" | Default is text |
| The text could not be typed (protected, admin, focus moved, password) | One short spoken reason **and** the text is kept in the orb's "Not typed" chip (Copy / Type again) | Every non-typed outcome has a reason code |

**Rule for telling commands from text.** In a typing session, only a whole utterance that matches a fixed list is a command, plus the separate key for edits. NEXUS never guesses a command from words inside a sentence. This is today's `classify` design, verified in `typing.rs:186-202`, and it should stay.

---

## 3. Architecture decisions

### 3.1 How text is inserted, per type of target

| Target (how detected) | Method | Line break | Rejected alternative, and why |
|---|---|---|---|
| Ordinary edit fields, Chromium/Electron fields, Office (default) | **SendInput `KEYEVENTF_UNICODE`** for ≤ 200 characters (one batched `SendInput` call); **clipboard paste** above that | Shift+Enter in a chat-classified app; Enter only in a document-classified app | UIA `ValuePattern.SetValue` replaces the whole value, which would destroy existing text and the caret position. TextPattern has no insert method **[assumed from the UIA API design; check against the Microsoft pages before relying on it]**. TSF/IME text service: correct but weeks of COM work, and has to be registered as an input method: out of scope |
| Chat apps (WhatsApp, Telegram, Discord, Slack, Teams, and browser titles for these) | Same | Shift+Enter, or dropped if the owner prefers | Today's `single_line` flag is too coarse (it drops line breaks in Slack, where Shift+Enter works) |
| Terminals (WindowsTerminal.exe, conhost, wezterm, alacritty, VS Code's terminal panel) | **Off by default** (D5). If on: paste only, newlines stripped, never Enter | Never | Typing `\n` runs a command: unacceptable risk |
| Elevated windows | Refuse with a reason; keep the text in the chip | — | Microsoft documents that UIPI blocks injection into higher-integrity windows, and silently **[source: MS SendInput]**. Handy reports the same limit and saves the text to history **[source: Handy README]** |
| Protected, password, NEXUS itself | Refuse, as today | — | — |

Why Unicode SendInput and not the current enigo typing:

- enigo's `text()` behaviour per character is not verified here. Handy warns that its "Direct" typing mode drops capitals and accents with some keyboard layouts **[source: Handy README, second-hand for enigo]**.
- A single batched `SendInput` of VK_PACKET events is layout-independent. It lands in the foreground thread's queue **[source: MS KEYBDINPUT]**.

Paste needs three safeguards (G1):

1. Save **all** clipboard formats, or at least text, image and file list.
2. Mark the content with `ExcludeClipboardContentFromMonitorProcessing` so it stays out of clipboard history and sync **[source: MS clipboard formats]**.
3. Restore only after the target has read the clipboard (delayed rendering: the target's read triggers `WM_RENDERFORMAT`), with a 1.5 s ceiling. Handy's "Reliable Paste" times the restore from clipboard-read notifications the same way **[source: Handy README, second-hand detail]**. Whether this works with every app is **[assumed]**; the ceiling covers the rest.

**Verification is advisory, never a blocker.** The only hard pre-checks are safety and identity: protected, elevated, password, and window identity. A failed or slow UIA read means "cannot verify", not "failed". Verification after typing runs off the STT receiver thread with a 400 ms budget. Its result only decides whether undo can use Backspace, or must fall back to Ctrl+Z, or must refuse.

### 3.2 Transcription route

- **Primary: Groq `whisper-large-v3-turbo`, batch, on release** (as today). Groq has no documented streaming for speech-to-text **[source: Groq STT page does not mention streaming]**. RAM: 0 MB local.
- **Long holds: pre-transcribe at pauses (G3).** While the key is held, every pause of 500 ms or more sends the finished part as its own request. On release only the last part remains, so the time to text no longer grows with the length of the dictation. Requests are kept above 10 s of audio where possible, because Groq bills a 10 s minimum per request **[source]** and the free tier allows about 20 requests per minute **[source]**.
- **Rejected: Deepgram streaming as the default.** It needs a second key, which is not free-first; keep it as an option. **Rejected: a local Whisper by default.** It breaks the 600-700 MB RAM budget on CPU together with the rest of NEXUS **[assumed]**. The existing Moonshine fallback stays for offline use.
- **Prompt:** replace the instruction with real context (G4), under 224 tokens:
  - dictionary terms, written as they should be spelled;
  - optionally the last ~200 characters before the caret (read through UIA, never from password or protected fields).

  Groq says the prompt guides spelling and style **[source]**. Keep the prompt text in a guard list so an echo of it is never typed.
- **Language:** stays `en` by default (D4). The ASCII-only gate is removed for dictation regardless of language, so a name with an accent is typed.

### 3.3 A filter made for dictation

Add a new pure function, `stt::evaluate_dictation(text, prompt) -> Result<String, Reason>`. Dictation paths use it **instead of** `evaluate_transcript`. It drops only:

1. the known silence and video-outro phrases (`hallucinations` list, `stt.rs:1050-1057`);
2. an exact or near echo of the prompt that was sent;
3. text where 2 or more CJK characters arrive while the language is `en` (kept from today's rules);
4. empty text.

It keeps "thanks", "bye", accents, names, repetitions and short words. Every drop returns a reason, and that reason reaches the user (§3.6).

The phantom/RMS gates stay, because they stop Groq requests for silence. When a gate fires inside a hold that lasted ≥ 600 ms, the user is told "I didn't hear anything" **[assumed threshold]**.

### 3.4 Where AI cleanup sits, and how meaning is protected (G5, optional)

Order: rule cleanup (`dictation_text::clean`, now case-preserving) → **optional** LLM pass → **meaning guard** → insert.

- **Model:** Groq `openai/gpt-oss-20b` or a similar small model on the user's own key. The table on Groq's limits page lists 30 RPM, 1K RPD and 8K TPM for it **[source]** (labelled there as Developer-plan base limits; free-tier values may be lower). Latency is **[assumed]** around 150-400 ms. Budget: if no reply arrives within 350 ms, insert the rule-cleaned text.
- **Meaning guard (pure, unit-tested):** compare the LLM output with the rule-cleaned input as sequences of words, ignoring case and punctuation.
  - Allowed: deleting fillers; deleting a span that a correction marker covers ("scratch that", "no wait", "actually, I mean"), *only if* the marker was in the input; changing punctuation and case; joining or splitting sentences; turning numbered words into list lines.
  - Anything else (a new word, a changed number or name, words reordered beyond swapping neighbours) → reject and use the rule text.
  - This way the model can never add meaning, only remove noise. Wispr Flow's own help page lists "Backtrack removes words you wanted to keep" as a known problem **[source: Wispr Backtrack article, via search summary]**, so the guard leans conservative.
- **Rejected: LLM always on.** It adds latency and cost per sentence and, without a guard, risks changing meaning. **Rejected: a local LLM.** It does not fit the RAM budget **[assumed]**.

### 3.5 Latency budget, key-up to text (rules-only path, utterance ≤ 10 s)

| Stage | Today **[code]** | Target **[assumed]** |
|---|---|---|
| Tail after key-up | ~0 ms (next chunk ends the capture) | +200 ms of padding (fixes M7) |
| WAV encode + upload + Groq turbo | not measured | p50 ≤ 450 ms |
| Filter + rules cleanup | < 1 ms | < 1 ms |
| Pre-insert UIA checks | up to 2 s before giving up | ≤ 80 ms, unknown = continue |
| Insert | type ≤ 50 bytes, or paste with 50 ms + 120 ms sleeps | SendInput ~5-20 ms; paste returns at once, restore happens later |
| Verify | up to 2 s on the receiver thread | async, 400 ms, never blocks |
| **Total** | not measured | **p50 ≤ 750 ms, p95 ≤ 1,300 ms** (Wispr's own target is 700 ms with ASR, LLM and network each under 200 ms **[source: Wispr technical challenges]**) |

### 3.6 Privacy, offline use and RAM

- **Privacy:**
  - No dictated words in logs: lengths and reason codes only. A test in the style of `typing.rs:514`, extended to `stt.rs` dictation paths.
  - `stt_diagnostics::save_capture` must not run for dictation unless diagnostics are on (D6).
  - The context snippet is never read from protected or password fields.
  - The LLM pass is opt-in (D2).
- **Offline:** Groq unreachable → the existing Moonshine fallback (`stt.rs:561`), no LLM. If neither works, keep the audio's failure visible with one spoken line and a chip.
- **RAM:** nothing new is loaded. The clipboard snapshot is capped (images over 20 MB are not saved; tell the user once) **[assumed cap]**.

---

## 4. Phases (ordered by user value)

Every estimate below is **[assumed]**. "Mutation" means: break the named rule by hand, and at least one test must fail.

### G1 — Words never vanish, and failures say why (2-3 days)

**Goal:** dictated words are typed, or the user is told why and can get them back.

| Change | Files and functions |
|---|---|
| Dictation filter, case-preserving cleanup | Add `stt::evaluate_dictation` (pure) and a `transcribe_samples` variant (`transcribe_dictation`) that uses it and returns `DictationTranscript { text, dropped: Option<Reason> }`. Change `wakeword_oww.rs:4656-4718` to call it. `dictation_text::words_of` stops lowercasing; comparisons (fillers, markers, dictionary, numbers) use `to_lowercase()` locally; `finish_word` capitalises only the first letter at sentence start and leaves the rest of the word alone |
| Typed reasons | New `dictation::NotTyped` enum: `Protected`, `Elevated`, `Password`, `OwnWindow`, `FocusMoved`, `NoTextBox`, `NotHeard`, `Filtered(reason)`, `SttFailed`, `InsertFailed(String)`. `insert_text_checked` returns typed errors; `dictation.rs:288-295` maps them. `deliver_held` speaks the reason (it does not today) |
| Pre-checks fail open | `desktop_native.rs:472-499`: errors from `is_password` / `is_offscreen` / `is_enabled` / runtime id mean "unknown → continue, mark unverifiable". Only a positive password, a protected window, an elevated window or a changed window refuse |
| "Not typed" chip | `orb:not_typed` event with the text (in memory only, 10 min, cleared on use). Stage chip with *Copy* / *Type again* (`frontend/src/stage/`). This also replaces the draft room's purpose |
| Last sentence kept | When the stream ends with a sentence in flight, type it if the window is unchanged, otherwise put it in the chip (`wakeword_oww.rs:4665`, `typing::end`). Stale hold text goes to the chip, never dropped |
| Words out of logs | Remove transcript text from `stt.rs:539-541`, `:819-821`, `:1083`, `:1132` for dictation calls; keep reason and length |
| Prompt-echo guard | Belongs to `evaluate_dictation` |

**Tests**

- `evaluate_dictation` table, 40 or more rows: keeps "Thanks.", "café au lait", "I'm sorry. I'm sorry.", "Ok.", "Zoë said hi", a sentence of names; drops "Thanks for watching!", the prompt text, `""`.
- **Mutations:** put back the ASCII gate; put back the fragment list; remove the echo guard. Each must fail a row.
- `clean` keeps case: "John met NASA at GitHub" → unchanged except the trailing punctuation rule. **Mutation:** put back `to_lowercase` in `words_of`.
- `NotTyped` → spoken line mapping: every variant has a distinct line. **Mutation:** collapse two lines into one.
- Pre-check decision as a pure function, `precheck(password: Option<bool>, offscreen: Option<bool>, …) -> Decision`: `None` means continue. **Mutation:** `unwrap_or(true)`.
- Log test: no `tracing::` or `println!` line in the dictation functions formats the text.

**Acceptance gate**

- Unit suites green.
- 0 dictation paths that end without a spoken line or a chip; check this by an audit test listing every `return`/`continue` in the two receiver branches.
- Owner live script: 10 of 10 test sentences typed or explained.

**Owner-only (live):** the false "typing failed" no longer appears in Brave/Gmail, WhatsApp and VS Code.

**Risks:**

- Failing open on unknown UIA reads could type into a field whose password flag failed to read. Mitigation: a password check by control class name (`Edit` with `ES_PASSWORD` through `GetWindowLong` where there is an HWND), and refuse when the window title contains "sign in" or "password" *and* the flag is unknown.

### G2 — Insertion that is fast, safe and keeps the clipboard (3-4 days)

**Changes**

- New `src-tauri/src/text_insert.rs`:
  - pure `plan(target_class, text, policy) -> Plan { method: Unicode | Paste, newline: Enter | ShiftEnter | Drop }`;
  - Windows executor: batched `SendInput` VK_PACKET; paste with a full-format snapshot, history exclusion, restore on render or after 1.5 s.
- `dictation.rs` uses it instead of `keyboard::type_text`.
- Target classifier, pure: `classify_target(process, title, control_type, class_name) -> Document | Chat | Terminal | Field`. It replaces `single_line_target`.
- Spacing and capitals from context: read the character before the caret (UIA TextPattern selection range, moved back one character). Pure `join(prev_char: Option<char>, text, field_kind) -> String`. This fixes M9 for holds and streams alike.
- Undo keyed by `(hwnd, runtime_id)`, and verified before deleting: the text before the caret must end with the inserted text. Otherwise Ctrl+Z if the same control has focus, else refuse with a reason. This fixes M1.
- Verification moves off the receiver thread with a 400 ms budget (fixes M12).

**Tests**

- `plan` table:
  - a terminal never gets `Enter`;
  - a chat gets `ShiftEnter`;
  - more than 200 characters → paste;
  - the length rule counts characters: an emoji-heavy string of 60 characters and 240 bytes → Unicode.
- `join` table: after "." → space + capital; after "(" → no space; empty field → capital; mid-word → space, no capital.
- Undo decision table, including the same title with a different hwnd → refuse.
- **Mutations:** allow Enter in Terminal; drop the hwnd check from undo; count bytes.

**Acceptance gate**

- The owner's clipboard (an image) survives 20 pastes.
- 0 dictated entries in Win+V history.
- Text is correct in 6 apps: Notepad, Word, Brave Gmail, WhatsApp desktop, VS Code, Slack web. Per app: 5 sentences, 0 wrong-window characters.

**Owner-only (live):** 125 %/150 % scaling has no effect on any of this; check Office autocorrect interplay; check paste restore timing in WhatsApp (Electron).

**Risks:**

- VK_PACKET may misbehave in some games or remote desktops. Fall back to paste per process (a list in settings).
- Delayed rendering is new Win32 work. If unreliable, keep a fixed restore delay of 600 ms, which is still better than 120 ms **[assumed]**.

### G3 — Speed: padding, pre-transcription, measurement (2-3 days)

**Changes**

- Capture keeps 300 ms of pre-roll from the ring on hold/typing start, and 200 ms of tail after key-up (`start_hold_capture`, `release_hold_capture`, `start_typing_capture`). This reuses the `start_stt_capture_inner(seed)` path, which already exists for wake captures (`wakeword_oww.rs:3525-3530`).
- Hold pre-transcription at pauses of 500 ms or more, with segments of at least 8 s **[assumed]**. The pieces are joined in order with `join`. A sequence number on each piece guarantees order.
- Hands-free: replace the 30 s hard cut with "cut at the next pause after 25 s"; a hard cut only at 60 s.
- One `[TYPE] timing` line per insertion: key-up→STT-start, STT ms, cleanup ms, insert ms, total. No words.

**Tests**

- Pure segmenter: given voiced/silent chunk flags, the expected cut points; never cuts while voiced unless 60 s is reached. **Mutation:** cut at 30 s while voiced.
- Pieces joined in sequence order even when they complete out of order. **Mutation:** join in completion order.

**Acceptance gate:** the owner's measured p50 is ≤ 750 ms and p95 ≤ 1,300 ms over 20 holds of 3-10 s, and ≤ 1,000 ms for a 40 s hold, read from the timing lines. These are **targets, not promises**.

**Risks:** more requests per minute could reach the free-tier rate limit. Fall back to one request on release when a 429 is seen.

### G4 — Names come out right: dictionary and context prompt (2 days)

**Changes**

- The prompt is built from the dictionary's written forms, plus the context snippet (opt-in, D7), capped at 224 tokens (`stt_groq.rs`: a new `DecoderBias::Dictation(prompt)` that owns its string, so there is no `Box::leak` growth).
- Multi-word dictionary keys (fixes M10).
- Voice commands outside typing: "add X to my dictionary", "spell X as Y" (the parser and `dictation::save_dictionary`, with an atomic write).
- An optional learning hook: if the user corrects a typed word within 30 s in the same control (UIA text diff), offer "Add 'Xyz' to your dictionary?". Wispr adds corrected spellings to the dictionary automatically **[source: Wispr features page, via search summary]**. Asking first is safer here.

**Tests**

- The prompt builder stays within the token cap (approximated by characters) and never contains the old instruction text.
- Echo guard against the new prompt.
- Multi-word replacement table. **Mutation:** single-word compare.

**Acceptance gate:** in a 20-sentence read containing 10 dictionary names, ≥ 9 names are spelled right, against a baseline measured before the change.

**Owner-only (live):** the read itself. Check that silence never produces dictionary words: 20 empty holds → 0 typed.

### G5 — The draft room goes; one name, one engine (0.5-1 day)

(It can run earlier, but G1 must land first, so the chip exists as the room's replacement.)

**Changes**

- Delete `ghostwriter.rs`.
- In `orchestrator.rs`: delete `ghostwriter_claims` (`:10539`), `run_ghostwriter_turn` (`:10738`), `show_ghostwriter_card` (`:4779`), `run_ghostwriter_enter`, the claim at `:1114-1122`, and the `:285` check.
- `intent_parser.rs::parse_ghostwriter_entry` (`:5858`) maps its triggers to `ParsedIntent::StartDictation`. Keep "take a letter" only if D1 says so.
- Delete the second dictation path at `orchestrator.rs:1522-1557` when `!ghost::session_active()`. Ghost mode keeps its own, since its hot mic exists.
- Suppress the ambient wake word while `typing::active()` (fixes M3).
- Frontend: remove room listeners (`reopenTypingMic` if it is used only by the room; check with grep first). Update `ghostHotMic.ts` if it references the room.
- Run the dead-code and IPC gates.

**Tests**

- The phrase table: "ghostwriter", "open ghost writer", "take dictation", "type for me" → `StartDictation`.
- "ghost mode" → `EnterGhostControl` (unchanged).
- **Mutation:** route "ghostwriter" back to the old intent.

**Acceptance gate:** all suites green; the IPC/dead-code baselines shrink; an owner live check of the four phrases.

**Risk:** another session has uncommitted room repairs (change 214). Remove them only after the owner's D1.

### G6 — Optional AI cleanup with the meaning guard (3-4 days)

**Changes**

- `dictation_ai.rs`:
  - a prompt that asks only for: removing fillers, applying backtracks, punctuation, lists;
  - a timeout of 350 ms;
  - the pure `meaning_guard(input_words, output_words, markers_present) -> bool`.
- Setting `typingCleanup`: `off` | `rules` | `ai` (default per D2).
- Never used for terminals or code editors **[assumed: code should stay literal]**.

**Tests**

- A guard table of 60 or more pairs: rejects an added word, a changed number, a changed name, a removed non-filler without a marker; accepts filler removal and a marked backtrack.
- **Mutations:** allow new words; ignore numbers.
- Offline corpus: 100 sentences through the real model (owner key, run by the owner). Pass = 0 guard escapes on manual review, and the guard rejects ≤ 15 % **[assumed]**.

**Owner-only (live):** whether it reads as better, and the delay it adds (timing line).

### G7 — Edit by voice on a selection (4-5 days)

**Changes**

- A separate hold key (D3).
- Read the selection through UIA TextPattern. If it cannot be read, Ctrl+C with a clipboard snapshot.
- Send selection + instruction to the LLM, then paste the replacement.
- Keep the original for "undo that" (same hwnd + runtime id, and verified that the replacement text is still in place).
- Wispr's Command Mode sends the text-box contents and the selection with the instruction **[source: Wispr Command Mode, via search summary]**.

**Tests**

- The pure replace/undo state machine.
- A refusal when the selection is empty, or longer than 4,000 characters **[assumed cap]**.

**Gate:** 10 edits in Word and Gmail, 0 cases where the original could not be restored.

### G8 — Hands-free key, snippets, per-app style (3 days)

- A hands-free toggle key (D3).
- Snippets: `snippets.json` {"spoken trigger": "text"}. Matched only as a whole utterance, so it can never fire inside a sentence.
- Per-app style: chat apps lose the final period, as today; mail keeps formal punctuation.
- Tests: the snippet must be the whole utterance (**mutation:** use `contains`).

---

## 5. Live test scripts (a few minutes each)

Run each phase's script on the built app. Read the log's `[TYPE]` lines for timing and reasons; no words are logged.

| Phase | Script |
|---|---|
| G1 | 1. In Notepad, hold and say a sentence that contains a name with an accent and the word "Thanks." at the end → typed, names keep their capitals. 2. Hold and say only "Thanks." → typed. 3. Hold and say nothing for 2 s → spoken "I didn't hear anything". 4. Focus the Windows Run box as administrator (or Task Manager), hold, speak → spoken reason + chip; click *Copy*, then paste into Notepad. 5. Start "type for me", say a sentence, press Ctrl+Space while still talking → the sentence is typed or appears in the chip, never lost. 6. Open the log: no dictated words in it |
| G2 | 1. Copy an image. 2. Dictate 3 long sentences (> 200 characters) into Gmail → typed. 3. Paste with Ctrl+V → the image is still there. 4. Win+V → no dictated entries. 5. In WhatsApp, say "hello new line how are you" → two lines in one unsent message. 6. Two Notepad windows titled "Untitled": dictate into A, switch to B, say "scratch that" → nothing is deleted in B; a reason is spoken |
| G3 | 20 holds of 3-10 s in Notepad, plus one 40 s hold; then read p50/p95 from the timing lines. Start speaking at the same moment as the key press and stop right at release: the first and last words are present |
| G4 | Add 3 names to the dictionary by voice. Read a prepared 20-sentence passage → count misspelled names. 20 empty holds → nothing typed |
| G5 | Say "ghostwriter", "take dictation", "type for me" → each starts typing; "ghost mode" → cursor control as before. Say "Nexus, what time is it" during typing → not typed, and the wake word does not interrupt |
| G6 | Turn on AI cleanup; dictate "let's meet at four, no wait, five tomorrow" → "Let's meet at five tomorrow." Dictate a sentence with a number and a name → both unchanged. Compare timing lines on and off |
| G7 | Select a paragraph in Word, hold the edit key, "make this shorter" → replaced; "undo that" → original back |

---

## 6. Decisions only the owner can make

| # | Decision | Recommendation |
|---|---|---|
| D1 | Remove the draft room (change 214 work included)? Keep "take a letter" as a trigger? | **Remove**; map all its triggers to typing. The "Not typed" chip covers the safe-place need |
| D2 | AI cleanup: off, rules or AI by default? (AI sends the transcript text to Groq, as the audio already is) | **Rules by default; AI opt-in** until the G6 corpus shows 0 guard escapes |
| D3 | Keys: the hands-free toggle and the edit key | Hands-free: **Ctrl+Win+Space** (Wispr's Windows default **[source]**). Check for a conflict with the input-language shortcut on this machine first. Edit: **Ctrl+Shift+Space** (hold) |
| D4 | Languages other than English | Keep English decoding now, but **allow any letters** in dictation (G1). Add a language setting later |
| D5 | Typing into terminals | **Off by default**; when on: paste only, never a newline |
| D6 | Diagnostic audio saving for dictation | **Never for dictation**, even when diagnostics are on, unless a separate switch is set |
| D7 | Send the ~200 characters before the caret as speech context | **Off by default** (it leaves the device); dictionary terms only |
| D8 | Should Voice Lock be required for hands-free typing (the TV gets typed today) | **Recommend on** for hands-free once enrolment works. Hold-to-type does not need it (the key is the consent) |
| D9 | Idle end after 30 s in hands-free | Keep 30 s, but say it **once before** ending ("Still typing?") rather than after **[assumed UX]** |

---

## 7. Sources

- Wispr Flow, hands-free: https://docs.wisprflow.ai/articles/6391241694-use-flow-hands-free (fetched: shortcuts, cancel, 20 min limit)
- Wispr Flow, latency budget: https://wisprflow.ai/post/technical-challenges (fetched: 700 ms end-to-end, under 200 ms each for ASR, LLM and network)
- Wispr Flow, Backtrack: https://docs.wisprflow.ai/articles/5373093536-how-do-i-use-smart-formatting-backtrack (search summary only)
- Wispr Flow, Command Mode: https://docs.wisprflow.ai/articles/4816967992-how-to-use-command-mode (search summary only)
- Wispr Flow, dictionary: https://docs.wisprflow.ai/articles/4052411709-teach-flow-your-words-with-the-dictionary ; https://wisprflow.ai/features (search summary only)
- Wispr Flow, context awareness: https://docs.wisprflow.ai/articles/4678293671-feature-context-awareness (search summary only)
- Groq speech to text: https://console.groq.com/docs/speech-to-text (fetched: prompt is 224 tokens and guides style/spelling; 10 s minimum billing; streaming not mentioned)
- Groq rate limits: https://console.groq.com/docs/rate-limits (fetched; the table is labelled as Developer-plan base limits, and free-tier values may differ: Whisper models 20 RPM / 2K RPD / 28.8K audio s per day; gpt-oss-20b 30 RPM / 1K RPD / 8K TPM)
- Microsoft, SendInput (UIPI drops input silently): https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-sendinput
- Microsoft, KEYBDINPUT / KEYEVENTF_UNICODE / VK_PACKET: https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-keybdinput
- Microsoft, clipboard formats (history exclusion): https://learn.microsoft.com/en-in/windows/win32/dataxchg/clipboard-formats
- Handy (MIT; clipboard paste; Reliable Paste; refuses admin apps): https://github.com/cjpais/Handy (fetched README)
- Licences of other projects: OpenWhispr is MIT; VoiceInk and FluidVoice are GPL-3.0 (do not copy); Voquill is AGPL-3.0. Second-hand, from directories such as https://openalternative.co/alternatives/wisprflow , not checked against the repositories.

No code from any project was copied for this plan. Handy is MIT, so its ideas may be used with attribution. Do not look at the GPL projects' code when implementing.
