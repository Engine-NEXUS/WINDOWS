# 205 — Ghostwriter as voice typing (analysis and plan, 2026-11-29)

Plan only; no source changed for this document. **Read** = read in the code today. **Proposed** = new.

## What Ghostwriter is meant to be (owner, 2026-11-29)

It types for you into the app you are in, like Wispr Flow, with a key or hands free, and you can give it voice commands.

## Where NEXUS stands

Two separate things share the job (read):

| | Typing engine (`typing.rs`, `dictation.rs`) | "Ghostwriter" (`ghostwriter.rs`) |
|---|---|---|
| Starts with | hold Ctrl+Space in a text box, or "type for me" | "ghostwriter", "take a letter", "take dictation" |
| Writes into | the app in front | a private draft inside NEXUS |
| Leaves through | typed already | WhatsApp send only |
| Fit with the goal | this is the goal | not the goal |

So the name points at the wrong one. Change 214 (this morning) repaired the draft room; under this plan the room goes away and those repairs with it. Plan `docs/research/jarvis-speed/03-hands-free-typing-plan-2026-11-26.md` recommended keeping the room under "ghostwriter"; this replaces that choice.

## Compared with Wispr Flow

Flow's side comes from search summaries of its help centre (links at the end), not from using it.

| Wispr Flow | NEXUS today (read) | Gap |
|---|---|---|
| Hold a key, talk, release | Hold Ctrl+Space, 60 s cap | has it |
| Hands free by shortcut or double tap | voice only: "type for me"; ends after 30 quiet seconds | no key for it |
| Works in text fields | only where a text box is detected; otherwise the hold runs as a command | detection not verified on real apps |
| Auto cleanup, self corrections ("backtrack"), formatting | rules only: um/uh, spoken punctuation, "scratch that", a paused "no, wait", capitals, numbers before units | no AI cleanup, lists or tone |
| Command Mode: select text, say what to change | nothing | missing |
| Dictionary that learns from corrections | `dictionary.json`, edited by hand, applied after transcription | no learning, names not given to the speech model |
| Snippets (say a short phrase, get a block of text) | nothing (routines run commands) | missing |
| "press enter" | "Nexus, send", hands free only | partly |

## What would break it today (read, not reproduced)

1. **The command junk filter also runs on dictation** (`stt.rs::evaluate_transcript`, reached from `transcribe_samples`). A whole sentence is dropped when it has an accented letter ("café"); when it is only "thank you", "thanks", "you" or "bye"; when it has three or more words and under 30 % are in a small English word list (names, technical terms); or when it repeats itself.
2. **The drop is silent**: an empty transcript makes `typing::sentence` return without a word.
3. **Failure reasons are swallowed**: any insertion error becomes "The target changed or typing failed" (`dictation.rs`). The owner met this line with hold-to-type.
4. English only; the speech model gets a neutral prompt with no names.
5. Hands-free needs the cursor already in a box; there is no box finding.
6. Without Voice Lock, other voices and the TV are typed.

No typing run appears in the two current log files, so latency and accuracy are not measured.

## Plan (proposed)

| Phase | What | Gate | Estimate |
|---|---|---|---|
| G1 | One feature: "ghostwriter", "take dictation" and "type for me" all start the typing engine; remove the draft room | phrase tests; hold and hands free unchanged | 0.5–1 day |
| G2 | Reliable words: a dictation filter that drops only silence hallucinations, allows any letters, and says why when something is not typed; log the real insertion error | every rejected sentence is announced; test set of real sentences passes | 1–2 days |
| G3 | Measure live: Notepad, WhatsApp, Gmail, a browser form, VS Code, Word; time from release to text; words wrong | numbers recorded per app | owner, about 30 min |
| G4 | Dictionary in the speech prompt, "add X to my dictionary", a key for hands free | names from the dictionary come out right in a test read | 2 days |
| G5 | AI cleanup on the existing free Groq key: self corrections, punctuation, lists; falls back to the rules when slow or when it adds words | no added meaning on a 100-sentence set; delay measured | 3–4 days |
| G6 | Voice commands on text: select text and say "make this shorter", "fix grammar"; "new line", "scratch that" already work | never replaces text it cannot restore | 4–5 days |
| G7 | Snippets; find the message box by itself | right box 19 of 20 | 3–4 days |

G1 and G2 come first: they make the name do what is expected and stop words disappearing. Estimates are not measured.

## Decisions for the owner

1. Remove the draft room (recommended), or keep it under "take a letter"?
2. AI cleanup (G5) sends the dictated text to the cloud model, as the audio already is. On by default or off?
3. Sending stays "Nexus, send" (recommended: a sent message cannot be taken back).

## Sources

* https://docs.wisprflow.ai/articles/6391241694-use-flow-hands-free
* https://docs.wisprflow.ai/articles/5373093536-how-do-i-use-smart-formatting-backtrack
* https://docs.wisprflow.ai/articles/4816967992-how-to-use-command-mode
* https://wisprflow.ai/features
