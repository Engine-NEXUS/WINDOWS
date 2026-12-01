# 224 — Phone commands are limited, and a waiting confirmation survives a restart (2026-12-02)

Plan: [210](../features/210-24x7-agent-execution-plan.md), step 5.0 and phase P1.

## 1. Telegram commands go through the safety checks
**Before:** a text from the paired phone ran local commands directly, including closing an app, without the checks a spoken command gets.

**Now** (`telegram.rs` `gate`, `center.rs` `remote_allows`):
* Only a named list of actions may run from the phone: open an app or a web page, search, media keys, greetings and questions, repository and pull-request analysis, food and product search, opening a WhatsApp chat, and a WhatsApp send (which still asks for its yes on the laptop). A kind of action added later is refused until it is listed.
* Everything else is answered "I don't do that from your phone, sir. Ask me at the laptop."
* What passes the list then goes through `center::prepare_action`.

## 2. A waiting flow confirmation is kept on disk (live flows, off by default)
**Before:** it lived only in memory, so a restart forgot it, and nothing recorded that a yes had been used.

**Now:**
| Situation | What happens |
|---|---|
| A flow asks for a yes | The run is stored in the encrypted memory store (`flow_checkpoints`) |
| Yes | The row is marked used **and written to disk first**; if that fails, nothing runs and the yes can be repeated |
| Second yes, double click, replay after a restart | Nothing runs |
| Restart while the card waits | The card returns silently about 20 s after start (click only, no speech, no microphone), for the rest of its 10 minutes |
| Restart after the yes, before the end of a WhatsApp send | One spoken line asks you to check WhatsApp. It is never sent again |
| Send with no clear answer | Same line after the next restart |
| "No", finished, refused, expired | The row is removed |
| "Forget everything" | The rows are erased |

* Never stored without encryption or with memory switched off; then the behaviour is as before.
* A restored run is never restored as approved, is refused if the flow definition changed, and its recipient and trust rules are checked again.
* The WhatsApp precheck now runs again for every approved flow confirmation.
* The token comes only from the system's random source; the clock fallback is gone.
* The snapshot for these rows is written with a sync to disk and a rename that never removes the old file first (`memory::atomic_write_durable`).

## 3. Compound command records hold no words
`compound_<id>.json` held the sentence and the results in plain text, and its start-up clean-up was never called. It now holds a task id, step counts and a time, and old files are removed at start.

## Differences from the plan
* "Forget everything" erases finished action blocks but **keeps active ones**: deleting an active block would leave it in place with nothing to lift it.
* Only the newest waiting card is restored.

## Checks
* Rust, shipped features (`--tests`, one thread): 3867 passed, 0 failed, 49 ignored, plus the integration tests. Rust, `owner-laptop` library: 3854 passed, 0 failed. Frontend: type check clean, 1394 tests passed, build ok. Gates: IPC, turn-end, repo hygiene, icons, contrast, colours, window opacity, sidebar scopes, work cards, feature registry and readiness, early orb frames, all pass. Dead-code ratchet: passes after shrinking the baseline by the three removed compound-record items. Script and agent-watch tests pass.
* New tests: 25 (phone gate 4, durable write 1, checkpoint store 7, saved runs 4, restart handling 7, compound records 2).
* Build `d3e3de8afd761e2b` (`--owner-laptop`), run from the test folder.
* In that app (debug port, quiet): it started with no panic or memory warning; the start-up recovery found nothing and said nothing; a forged confirmation token did nothing ("unknown"); a general question was answered whole (streamed answers off by default); turning `streamAnswers` on and off through settings changed the very next answer (streamed, then not), so the settings cache follows writes.
* Each new rule broken on purpose: 20 breaks. 18 made a test fail at once; the two misses led to stronger tests (a late second yes must not remove an unheard report; an unencrypted database must never hold the message, not even briefly), and both then failed a test. The two one-use guards in the claim cover each other, so they are also broken together, which failed a test too.

## Not verified
* **Not run live:** a real WhatsApp send with a restart while the card waits, or a kill just after the yes (plan 210, P1). The test profile has no Google account, so no flow could reach its confirmation. The restart rules are proven only by tests that close and reopen real encrypted store files.
* **Not run:** the phone gate against a real Telegram bot.
* The microphone of this laptop returned silence during the whole test (the "Intel SST" warning in the log, also before this build), so no voice turn was tried.
* Power loss during a write: the sync reduces the risk but a disk can still lose it.
* Seen earlier and not changed here: a new action block is written to disk only with the next other change, and a failed Telegram voice download may quote an address that contains the bot token.
