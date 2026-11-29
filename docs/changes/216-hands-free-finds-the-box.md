# 216 — Hands-free typing: finding the box, keeping every sentence (2026-11-29)

Live test: hold-to-type worked; hands-free said it could see no text box for the first sentence. A read-only check of the open apps showed one Electron app describing its fields only from the second query, and a browser showing none inside web pages. The cause in that test is not proven: the log did not record the app or field.

## Changed
| Before | Now |
|---|---|
| The box was looked for once, after a whole sentence | Looked for when typing starts (also with the held key), and twice before giving up (`look_twice`, 350 ms apart; 200 ms for a hold) |
| You heard about it after speaking | With no box at the start NEXUS says "Click into a text box, sir." |
| The log said only "not in a text box" | It records the app, control type and read-only flag, or the read error (`[TYPE] … no text box (…)`), never text |
| Each untyped sentence replaced the previous one | All are kept, in order |
| "Type again" refused where the box was not recognised | It types where you clicked; in a field NEXUS does not recognise it pastes (a paste does nothing outside a text field), and keeps the words if it cannot confirm. Password and protected places are still refused; chat boxes get no line breaks |
| "Typing, sir. Say done…" before recording (about 5 s deaf) | The wake sound marks the start and recording opens about 150 ms later. With the wake sound off, the orb is the only signal. Ghost Mode still speaks |

## Verified
Rust 3709 passed, 0 failed, 40 ignored; frontend 1379 and type check pass; repo hygiene, IPC contract, turn-end, window opacity, dead-code and desktop-control contract checks pass. Six rules were broken one at a time and a test caught each.

## Not verified, and limits
* Not run live.
* Web pages in Brave may still show no field; that needs a test with the cursor in a page.
* After any spoken notice during typing there is still a short gap before recording resumes.
* A held Ctrl+Space where no box is found still runs as a command.
