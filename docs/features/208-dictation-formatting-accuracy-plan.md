# 208 — Dictation accuracy: test results and plan (2026-12-01)

**State:** stage 0 is done (below). Stages 1 to 4 are open. Nothing is committed, built into the running app, or tried with a voice. The sections up to "Plan" describe the code **before** stage 0.

## What was tested
| Item | Detail |
|---|---|
| Code | The real `dictation_text::clean`, including the new time rule, run from a scratch program outside the project |
| Cases | 160 in [cases.txt](../testing/dictation-formatting/cases.txt): 123 with one right answer, 37 style choices (expected = my proposal) |
| Random inputs | 300,000, each in a document box and a one-line box |
| Output | [results-2026-12-01.txt](../testing/dictation-formatting/results-2026-12-01.txt) |

**Limit.** The inputs were written by hand. The speech engine often writes digits and symbols itself, so a case such as "five hundred rupees" may never reach NEXUS in words. How often each failure happens is unknown until stage 1 below. Failures that damage normal sentences do not depend on this.

## Results
**56 of 123** clear cases pass; **6 of 37** style cases already match the proposal.

Random inputs: no crashes, no double spaces, no line break in a one-line box, ordinary words never changed. 34 outputs ended with a stray space (the examples end in "bullet point"). 44,227 outputs changed when cleaned a second time; the examples inspected come from the quote-word rules.

### A. Words are lost or changed (23 cases, fix first)
| Said or written | Typed now | Cause |
|---|---|---|
| please delete that file | File | "delete that" always erases what came before |
| do not scratch that surface | Surface | same, "scratch that" |
| the lightning will strike that tower | Tower | same, "strike that" |
| i said no, wait for me | For me | read as a self-correction |
| the car came to a full stop | The car came to a. | punctuation word always converted |
| put a comma after the name | Put a, after the name | same |
| we launched a new line of products | line break | same ("new line", "next line", "new paragraph", "bullet point") |
| it is 5 mm thick | It is 5 thick | "mm" treated as a filler |
| take him to the ER now | Take him to the now | "er" treated as a filler |
| it was (really) good | It was really good | brackets, quotes, dashes and emoji from the engine are removed |
| so... what happened | So. What happened | the ellipsis is cut |
| నాకు రేపు కాల్ చేయి | …కాల… | a final vowel-killer mark is stripped, which misspells Indian-language words |

### B. Risks found by reading the code (not tried)
| Risk | Why |
|---|---|
| Saying "new line" can **send** a chat message | Short text is typed as keys and a line break becomes Enter (`enigo` `text()`). Line breaks are removed only for WhatsApp, Telegram, Discord, Slack and "search" titles; Claude, Teams and web chats are not listed |
| A picture or file on the clipboard is erased | Text over 50 bytes is pasted; only *text* is saved and restored (`keyboard.rs`) |
| The old clipboard could be pasted | The clipboard is restored 120 ms after Ctrl+V; a slow app may read it later (inference) |
| Speech run as a command | With a button focused, a hold is a command (seen twice on 2026-12-01) |

### C. Wrong capitals
`john.doe@example.com` → `John.doe@…`; `github.com` → `Github.com`; `iPhone` → `IPhone`; `eBay` → `EBay`; "e.g. react" → "e.g. React"; March and May stay lower case in dates.

### D. Not converted (matters only if the engine writes words)
Numbers, decimals, ordinals, years; phone numbers, OTPs, "double nine"; rupees, lakh, crore; units; "john dot doe at example dot com", "at the rate"; "hashtag", "underscore", "slash"; times such as "nine fifteen in the morning", "9 30 in the evening", "9am-5pm".

## Stage 0: done (2026-12-01)
| Rule now | Example that is typed as said |
|---|---|
| "scratch that" inside speech acts only between two pauses; "delete that" and "strike that" only on their own | please delete that file |
| "no, wait" needs a comma before and a pause after; "sorry I mean" needs a comma before | I said no, wait for me |
| A mark or layout word after "a, an, the, my…" (or "a big…") is a word; so are "new line", "new paragraph", "bullet point" before "of" | the car came to a full stop |
| "ER" and "MM" in capitals stay; "mm" after a number stays; "five mm" becomes "5 mm" | it is 5 mm thick |
| Quotes, brackets, dashes, emoji, the ellipsis and Indian-script marks are kept | He said "hello" to me |
| Text with a line break is pasted, never typed (typed, it presses Enter) | |
| Terminals are one-line targets, so a line break is removed there | |

**Checks.** All 23 cases in table A pass. Cases: 80 of 124 clear (was 56 of 123; one case was split in two for the new correction rule), 6 of 37 style ([results](../testing/dictation-formatting/results-2026-12-01-after-stage-0.txt)). Rust library tests, `owner-laptop` build: 3824 passed, 0 failed, 49 ignored. 21 rules each broken once on copies: all caught. Repository, IPC, turn-end and dead-code checks pass. The test run also included another tool's uncommitted changes in the same folder.

**Not covered**
* Not tried in a real app. The Enter rule is read from the typing library's code.
* Saying "new line" now goes through the clipboard, so a picture or file you had copied is lost then too (stage 4).
* A command is typed as words when the engine leaves out the pause; say it on its own then.
* Random inputs: 23 stray spaces after a lone "bullet point"; 2,891 outputs still change when cleaned twice.

## Plan
| Stage | Work | Done when |
|---|---|---|
| 0. Never lose words | Commands and punctuation words act only where they are clearly meant: never after "a / the / this", before "of", or inside a phrase; "delete that" and "strike that" only when said alone. Keep "mm" after a number and "ER" in capitals. Keep the engine's punctuation, emoji and Indian-language marks. In chat boxes, paste line breaks or use Shift+Enter, never plain Enter | Every case in table A passes; each rule broken once is caught by a test |
| 1. Real engine output | You read a sheet of about 60 sentences. Optionally, Windows-voice recordings of the cases go to Groq with your key (your approval needed). Save what the engine really writes as new cases | Failures ranked by how often they really happen |
| 2. Capitals and times | Table C and the remaining time forms | Those cases pass |
| 3. Formats | Only the forms stage 1 shows the engine leaves in words, in your chosen style | Agreed cases pass |
| 4. Typing itself | Clipboard kept whole; text box detection; long dictation (hold ends at 60 s, a hands-free sentence is cut at 30 s) | Live checks in Notepad, a browser, a chat app and a terminal |
| Always | Move the cases into the Rust tests with a pass gate; add the "clean twice" and "no stray space" checks | CI fails on any regression |

Order: 0, 1, then 2 to 4 by what stage 1 shows. Stage 0 needs no decision from you except the command rule below.

## Decisions for you
| # | Question | Proposal |
|---|---|---|
| 1 | May "scratch that" still work in the middle of a sentence? | Done as proposed in stage 0: with pauses; the other two only on their own |
| 2 | Money | ₹500, $40, "2 lakh" |
| 3 | Units | 5 km, 10 kg, 16 GB, 32°C |
| 4 | Small numbers in sentences ("five apples") | Digits from 10 upwards |
| 5 | Times without am/pm ("9.30 tomorrow", "21 30") | 9:30, 21:30 |
| 6 | Spoken symbols ("underscore", "slash") | Only inside email and web addresses |
