# 205 — "Type for me" types what you say; "done" or silence closes Ghostwriter (2026-11-27)

Owner: "type for me" only worked once and then stopped, and in Ghostwriter saying "done" (or staying silent) did not close it and keep the page as it is.

## Causes (log 2026-11-27 14:06 and code)
1. "type for me" was a Ghostwriter trigger (the WhatsApp drafting room: "who is this for?"), not "type what I say into the window in front of me". The follow-up "type what you are seeing right now" then failed with "The target changed or typing failed".
2. The mic only reopened by itself in cursor Ghost mode (`ghostHotMic.ts`, `ghostActive`). A dictated line or a Ghostwriter turn closed the capture, so only the first sentence was heard and every next one needed a new wake.
3. Ghostwriter had no "done" door ("done" became ink in the draft), exit phrases failed when the speech engine added a full stop ("Discard."), and the silence limit was 10 minutes. Dictation's stop phrases had no plain "done" either.

## Fix
* `intent_parser.rs`: "type for me" (and "type for me please", "start typing for me", "type whatever I speak", ...) starts dictation (`StartDictation`), punctuation-tolerant. "ghostwriter", "take a letter", "scribe" etc. still open the room.
* `dictation.rs` / `orchestrator.rs`: "done", "I'm done", "that's it", "that's all", "finished" end dictation (whole utterance only; a sentence containing "done" is typed). Short lines: "Typing, sir. Say done when you're finished." and "Done, sir." (also after 30 s of silence).
* `ghostwriter.rs`: new "done" family (same words, whole utterance, punctuation and filler like "ok"/"Nexus," ignored) closes the room and **keeps the page as it is** (nothing discarded, nothing sent); opening the room again within 30 minutes brings the draft back ("your draft is still here"). 45 s of silence does the same on its own (`take_idle_finish`, watched every 3 s, says "Done, sir."). Explicit discard words still throw the draft away; trailing full stops no longer hide them.
* New command `typing_mode_active` (dictation or Ghostwriter open). `ghostHotMic.ts`: `maybeGhostRelisten` reopens the mic for typing sessions too (waits up to 8 s for NEXUS's own line to finish so it never types its own voice); `recorder.ts`: silent captures in a typing session re-listen quietly (no "didn't catch that", no parking) and a dictated line's turn ends with a re-listen.
* `OrbFrame.tsx`: the dodge helper `reset` was renamed (the turn-end gate misread it as a stuck `reset()`).

## Verified
Rust 937 related tests pass (new: done family and idle finish and draft-kept in ghostwriter, "done" inside a sentence stays ink, discard with a full stop, "type for me" vs ghostwriter phrases, dictation done phrases). Frontend 1,343 pass (new: typing session reopens the mic, closed session does not); tsc, turn-end gate and IPC gate clean.
## Not verified
Not run live: the mic reopening after each typed sentence, where the text lands (the window in front), echo of NEXUS's own "Typing, sir." line, TV or side talk being typed while a typing session is open (only the 30 s idle stop and "done" protect it; the directed-speech gate is not applied to typing), and Ghostwriter replies being read back before the mic reopens. Ctrl+Space hold-to-type is a different feature (PR 87, not on this branch).

## Live finding 2026-11-28 and the missed path
Owner ran the build: "Typing, sir" was said, then nothing was typed. Log: capture 13:41:29 -> `start_dictation` -> reply spoken -> your voice loud on the mic at 13:41:37 with NO capture running (only the wake detector) -> 13:42:00 "Done, sir." from the 30 s idle timer. So the mic never reopened.
Cause: the reply to "type for me" ends through `finishSpokenResult` (`net/orchestrator.ts`), which reopened the mic only for cursor Ghost sessions; for everything else it reset and hid the orb ("a statement: no follow-up listening"). The first fix covered typed-line and silent-capture turns but not this end-of-speech path, which is the one the very first turn takes.
Fix: in the non-ghost branch of `finishSpokenResult`, a typing session (`typing_mode_active`) calls `maybeGhostRelisten` and skips the offer / follow-up / orb-hide logic. Test: `a typing session reopens the mic after NEXUS's own line instead of hiding the orb`. Frontend 1,344 pass. Not re-run live yet.
