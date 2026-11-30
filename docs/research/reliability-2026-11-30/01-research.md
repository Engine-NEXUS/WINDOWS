# 01 — Research: the outside facts the fixes depend on

Pages read on 2026-11-30 (by a page-reading sub-agent; statements are paraphrased from its report). Where a page does not say something, that is stated.

## 1. WebView2 low-memory target
Source: [ICoreWebView2_19, MemoryUsageTargetLevel](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2_19)

| Fact (Doc) | Consequence here |
|---|---|
| The Low level is meant for **inactive** apps that must keep scripts or connections alive | Setting it on a window the user is looking at is against its purpose |
| It does **not** return to Normal by itself; the app must set Normal when active again | The comment in `mic_permissions.rs` saying WebView2 "ramps back up automatically" is wrong. It predates this work and was not changed |
| Memory may be swapped to disk and paged back when scripts run, which can cost performance | Possible stutter. **Inference**: how much was not measured |
| The setting is best effort and the call returns before it completes | A saving cannot be assumed; it has to be measured |

## 2. Low-level keyboard hook
Source: [LowLevelKeyboardProc](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc)

| Fact (Doc) | Consequence here |
|---|---|
| Returning nonzero stops the key reaching other hooks and the window | How the Copilot key is taken over |
| A hook that exceeds `LowLevelHooksTimeout` is skipped, and on Windows 7 and later can be removed silently; from Windows 10 1709 the limit is at most 1000 ms | The hook must stay fast. Ours only reads two modifier states, updates flags and posts to a channel. **Inference**: a removed hook would not be noticed by NEXUS |
| The asynchronous key state is not yet updated when the hook runs | Fine here: the hook queries other keys (Ctrl, Alt), not the key being processed |
| The page says nothing about the secure desktop (lock screen) | That a lock can swallow a release is an **assumption**, not a documented fact |

## 3. Keyboard auto-repeat
Sources: [About keyboard input](https://learn.microsoft.com/en-us/windows/win32/inputdev/about-keyboard-input), [SystemParametersInfoW](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-systemparametersinfow)

* A held key produces repeated key-down messages, then one key-up (Doc).
* The repeat delay setting ranges from about 250 ms to about 1 second, and hardware may vary (Doc).
* Consequence: a gap above **1.5 s** between key-downs while "held" is longer than the longest documented delay. **Inference**: whether this laptop's Copilot key auto-repeats at all, and its repeat rate, were not measured. The design holds either way: if it never repeats, any second key-down while held means the release was lost.

## 4. Telling "not sent" from "maybe sent"
Source: [reqwest::Error](https://docs.rs/reqwest/latest/reqwest/struct.Error.html)

* `is_connect` reports errors related to connecting; `is_timeout` timeouts; `is_builder` request-building errors (Doc). The page does not say how a connect timeout is flagged.
* Design choice: only `is_connect` or `is_builder` count as **not sent**. Everything else after sending is **unknown**. A mistake in this direction costs a "please check", never a duplicate. **Test**: a refused connection yields "not sent"; a server that hangs up without answering yields "unknown".

## 5. Retrying a change
Source: [RFC 9110, section 9.2.2](https://www.rfc-editor.org/rfc/rfc9110#section-9.2.2)

* A client should not automatically retry a non-idempotent request unless it knows the request is effectively idempotent or that the original was never applied; a failed automatic retry should not be retried again (Doc).
* Sending a message is not idempotent. NEXUS's background retry is defensible only for a call known **not** to have been applied, and only if no other attempt happened since. The second condition was not enforced at `975a8b0`; the follow-up commit fixes it (see [06](06-testing-and-open-issues.md#the-two-retry-gaps-found-while-writing-this-record)).

## 6. Why the speech test failed at random
Source: [RFC 1122, section 4.2.2.13](https://www.rfc-editor.org/rfc/rfc1122#section-4.2.2.13)

* A TCP stack should send a reset when a socket is closed while received data is still unread, to show data was lost (Doc, written for half-duplex close).
* **Inference**: the mock server read one 8 KB piece, answered and closed; when more of the upload was pending, Windows reset the connection and the client reported a send error instead of the HTTP status. The observed error text ("error sending request") fits. **Test**: with the whole request read first, 40 repeats passed.

## Internal facts used (Code)
* Microphone turns reach the offline command model only when the network check fails (`orchestrator.rs`).
* Every transcript event carrying words includes a capture session, so those turns take that path; the older screen-side parse route is not reached by them.
* Earlier project measurements, not repeated: the offline command model costs about 42 MB (`docs/features/132`); the offline voice about 260 to 370 MB (comment in `tts_network.rs`).
