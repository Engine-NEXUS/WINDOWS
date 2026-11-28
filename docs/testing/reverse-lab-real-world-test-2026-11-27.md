# Reverse Lab - real-world test (programs, Electron bundles, packed files, websites/APIs) - 2026-11-27

Everything here ran on real third-party software and live public sites from the Linux sandbox. Nothing was executed (programs were only read).
Re-run: `python scripts/reverse_live/real_apps.py <folder>` and `python scripts/reverse_live/score_sites.py <dev|second|fresh>` (kit in `scripts/reverse_live/`).

## 1. Real Windows programs (74 PE files from 13 vendor downloads)

7-Zip 24.08, Notepad++ 8.6.7 (+ plugins, GUP, libcurl), PuTTY 0.85, Node.js 20.11 (68 MB), Electron 30 / Chromium (173 MB exe + DLLs), Python 3.12 embeddable (incl. OpenSSL, SQLite), SQLite tools, Sysinternals Autoruns / ProcDump / PsTools (26 exes), Newtonsoft.Json (8 .NET builds), UPX.

| Measure | Result |
|---|---|
| Imports + section count vs **pefile** (independent oracle) | **74 / 74 files identical** (0 mismatches), incl. 8 .NET assemblies |
| Time per file | mean **82 ms**, 173 MB Electron/Chromium exe 1.07 s, 68 MB node.exe 0.91 s |
| Packed verdict on unpacked vendor software | 73 of 74 "none"; the one flagged was UPX's own `upx.exe` (correct) |
| Capability findings that make sense | Autoruns: persist via Run key, IFEO hijack (it edits IFEO), downloader; ProcDump: debug privilege; PsExec/PsTools: install a service; psloglist: clear event logs; pskill/pssuspend: debug privilege |
| **Noisy findings** | **High severity on legitimate software**: Autoruns (6 files, "IFEO hijack") and Electron/Chromium ("inject code / DLL into another process" - Chromium really imports those APIs for crash dumps and sandboxing). The report says "capability, not intent", but a red "high" on a browser engine is misleading. Not fixed yet: severity does not consider signature or vendor. |

## 2. Packed files (real UPX output of real programs)

11 real programs/DLLs (PuTTY, 7-Zip, Notepad++, sqlite3, ProcDump, PsExec, Autorunsc, python312.dll, libcurl, libcrypto, node.exe) packed with UPX 4.2.2, each in 3 variants: original section names, names blanked, names disguised as `.text/.data/.rsrc`.
**33 / 33 flagged "likely packed"** (UPX named correctly where the names survive); the scrubbed variants are caught by structure (empty executable section, high-entropy code, writable entry point). node.exe (68 MB) takes 0.35-0.41 s.
Limitation shown by this test: once packed, the real imports vanish, so capability findings (e.g. ProcDump's debug privilege) disappear - which is exactly why the report prints the packed warning first.

## 3. Electron bundles

`app.asar` built by the official `@electron/asar` from a real app (this repo's frontend: 8,584 files, 281 MB archive) and a small app with a native module, plus Electron's own `default_app.asar`.
**File count 8,584 = 8,584 and native modules 5 = 5 versus the official tool's own listing**; package name/version/main/dependencies read correctly. 0.45 s for the 281 MB archive, 20 ms for the small ones.
Not tested: a real shipped Electron product's `app.asar` (no download source was reachable from the sandbox).

## 4. Real websites and APIs (browser HAR -> OpenAPI)

HARs recorded with headless Chromium (Playwright), driving each site like an app (page load + `fetch` calls, a few with planted Bearer tokens / API keys / passwords). Ground truth = the route templates of the calls driven (from each API's documentation; Petstore also has its official OpenAPI spec). Three sets, because the tool was fixed in between:

| Set | Sites | Endpoint F1 | Per-request template accuracy | Meaning |
|---|---|---|---|---|
| dev | Petstore v3, JSONPlaceholder, DummyJSON, PokeAPI, httpbin (+ HN firebase, Wikipedia) | 0.97 / 1.00 / 1.00 / 1.00 / 0.90 (the last two sites could not be measured, see below) | 97-100 % | **tuned on these** after a first failing look |
| second | Open Library, catfact, SWAPI, dog.ceo, zippopotam, reqres, TheMealDB, agify | **0.965** (first look: **0.61**) | **1.000** (first look: **0.42**) | tuned after its own first look |
| **fresh** | Rick & Morty, TVmaze, FakeStore, Art Institute of Chicago, HN Algolia, genderize, nationalize | **0.889** | **0.964 (80 / 83)** | **scored once, code frozen - the only independent number** |

- Speed: 3-70 ms per 1-4 MB HAR. Secrets: planted tokens, API keys, passwords and cookies appeared in **0 of 22 outputs**.
- Petstore vs its **official OpenAPI spec**: all 19 operations recovered once `findByTags` (which answers `[]`) stopped being folded into `/pet/{id}`.
- Auth detected: Bearer, Basic, API-key header, cookie. Pagination detected: limit/offset/skip.
- What dragged the fresh F1 down: (a) endpoints the **page itself** called (Gatsby `page-data`, a `/graphql` call) are real requests that my ground truth did not list - counted as false positives; (b) HN Algolia `/users/{pg,sama,dang}`: three user pages stayed literal because the evidence rules did not match their responses.
- Not measurable here: Hacker News firebase (the browser could not fetch it) and Wikipedia (the sandbox IP was rate-limited, every answer was HTTP 429, so there were no response shapes to learn from - an error-only capture cannot be generalised).
- Plain HTML sites (python.org, example.com): static assets and analytics are skipped; python.org's own XHRs (status page, `/authenticated`) are found; example.com correctly reports "no API requests".

### What this testing found and fixed (all with unit tests)
1. Fetches that answered with an empty/HTML body (`/status/200`, rate-limit pages) were thrown away as "static"; the browser's `_resourceType` / `Sec-Fetch-Dest` are now used.
2. `rest_v1`, `oauth2`, `sha256` were treated as ids and replaced by `{id}`.
3. A lone word value (`/pokemon-species/mew`) never joined its numeric siblings; now it does when its responses agree (reserved words like `me`, `search` never do).
4. A "same-shape" rule folded real routes (`search.php`, `lookup.php`, `filter.php` all answer `{"meals": ...}`) - routes that accept different query parameters are no longer merged.
5. Whole route families were collapsed into `{}` when their (empty) redirects gave no evidence; a family now needs comparable, non-empty responses.
6. Ids with a data suffix (`OL45804W.json`, `{id}.json`) are templated with the suffix kept.
7. Cloudflare / analytics / error-reporting beacons are no longer endpoints.
Regression check after every change: the mock-API benchmark stayed at F1 0.9966 (held-out seeds), template accuracy 0.9988, 0 leaks; 87 reverse-core unit tests pass.

## 5. Honest summary
Strong: PE/.NET parsing fidelity, speed (even 170 MB binaries in about a second), packed-file detection, asar parsing, secret handling.
Medium: HAR -> OpenAPI generalises to about 0.89 F1 / 96 % template accuracy on unseen public APIs; page-own XHRs and sparse or error-only captures are the weak spots.
Weak / open: severity is context-blind (legit tools show "high"); no real shipped Electron product, no real malware, no real LLM and no Windows live flow were tested.

---

# Round 2 (2026-11-28): closing the gaps listed above

| Gap | What was done | Result |
|---|---|---|
| **Shipped Electron products** | Unpacked two real installers/portables (7-Zip for the NSIS installer): **Hyper 3.4.1** (`app.asar` 18.9 MB) and **FreeTube 0.21.3** (3.9 MB), also read through the `.exe` that sits next to `resources/app.asar` | File counts **2,626 = 2,626** and **132 = 132** versus the official `@electron/asar`; package name/version identical; native modules listed; 53 ms and 35 ms. Hyper.exe / FreeTube.exe (Chromium) are flagged "inject into another process" like Electron itself - expected for Chromium. |
| **More legitimate-but-powerful tools** | Whole **Sysinternals Suite: 149 executables** | **149/149** match pefile (imports + sections); 0 flagged packed; mean 74 ms (max 1.2 s); **8/149 (5.4 %) carry a "high" finding** (IFEO x6, injection x2) - every one a legitimate tool. |
| **Hacker News** (earlier uncapturable) | Re-captured with same-origin page fetches | The 5 real API routes were all found with 0 false ones (`/v0/item/{id}.json`, `/v0/user/{user}.json`, three story lists). Scored strictly it shows F1 0.91 only because `topstories.json` was the landing document itself (correctly skipped as a page navigation). |
| **Wikipedia** | Re-tried slowly (1.5 s apart, with a user agent) | Still rate-limited (10 of 15 answers HTTP 429), so it stays **not measured**. |
| **Severity ignores the publisher** | The report now says that the weight is capability, not intent, prints whether the file carries an embedded signature and names a publisher (stating the signature is **not verified here** and a publisher name can be forged), and notes when a program is large. The spoken line no longer says "high-risk"; it says "heavy capabilities - that is what it can do, not what it does". | Wording/context only. The rule weights themselves are unchanged, so legitimate tools still show "high". Using an unverified signature to *lower* the weight would be a loophole, so I did not. |
| **Only my own tuning** | A **fourth, never-seen set** of 8 more public APIs (restful-api.dev, Ice and Fire, Nobel Prize, World Bank, Met Museum, GBIF, OpenAlex, data.police.uk). Truth and normalisers written before scoring; code frozen. | **7 sites measurable** (World Bank blocks cross-origin fetches from the browser, 0 answers, excluded): endpoint **F1 0.94** (P 0.91, R 0.97), per-request template accuracy **75/78 = 96 %**, 0 secret leaks. 6 of 7 sites perfect. The miss: Nobel `/nobelPrize/{category}/{year}` stayed as three literal categories (each category had one year, nothing to compare). |

Independent figures so far, all with the code frozen when scored: fresh set 1 = **F1 0.889 / 96.4 %**, fresh set 2 = **F1 0.94 / 96 %**.

## Still not done, and why
- **A real language model.** (Resolved below, round 3.) The Groq key was supplied to your environment settings but it is **not visible to this session** (no environment variable, no stored network secret on the "Default" environment; a call with a placeholder key just returns `Invalid API Key`). Environment changes only apply to sessions started afterwards, so the quickest route is to start a new session; the real-LLM measurement is already scripted (`05-local-claude-prompt.md` step 3) and I will run it as soon as a key reaches the session.
- **Windows live.** No computer of yours is attached to this session (`list_computer_folders` returns nothing), so the voice flow, foreground-app resolution, Downloads lookup and the sidebar can only be tested on your laptop with `05-local-claude-prompt.md`.
- **Real malware.** I did not fetch live malware from the internet: it is risky to handle here and unnecessary for the claim being tested. For a safe check, run `nexus reverse analyse` on samples inside a VM; I can extend the harness for a labelled sample folder you provide.

---

# Round 3 (2026-11-28): a real language model

Model: Groq `openai/gpt-oss-120b`, the same prompts and the same validator the app uses. 29 real programs / archives (PuTTY, 7-Zip, Notepad++, ProcDump, PsExec, Autoruns, Process Explorer, Hyper, FreeTube `app.asar`, a UPX-packed PuTTY, libcurl, ffmpeg, .NET DLL, ...), 2 answers each = 58 explanations.

**What the real model exposed that 1,893 synthetic bad claims did not:** it cites the *imports a rule fired on* (they are listed on the rule line) instead of the rule's own ID, so the validator first dropped **every** true claim (0 of 11 kept on PuTTY). Fixed: evidence a matching rule fired on now counts as citing that rule. The synthetic safety set was re-run afterwards: still 1,893 / 1,893 unsupported claims dropped, 945 / 946 good claims kept.

| | Result |
|---|---|
| Claims proposed by the model | 473 (about 8 per answer) |
| Kept | 308 (65 %) |
| Dropped | 176 (37 %, incl. 8 summary sentences) |
| Kept claims that are false | **0 confirmed** |
| Automated audit (every API/DLL named by a kept claim re-checked against pefile) | 5 flags, all **false alarms**: "WinHTTP" is a DLL (imported in all three files), "JavaScript" is a generic word, and `SeDebugPrivilege` is present as a UTF-16 string alongside the imported `AdjustTokenPrivileges` |
| 30 more kept claims read by eye against the file facts | 28 correct; 2 technically rule-derived but misleading ("libcurl.dll is a graphical program": a DLL with the GUI subsystem flag). Rule fixed: "graphical/console program" now applies only to non-DLLs. |
| Answers that were not valid JSON | 2 of 58 (the app then falls back to the rule-based explanation) |
| Answers with nothing kept | 3 of 58 |

Reading the numbers honestly:
- The validator is **conservative by design**. Most dropped claims were actually true but loosely worded or loosely cited ("resolves APIs at runtime", "reads registry keys"), so the drop rate is **not** the model's hallucination rate. About a third of a good model's statements are lost; that is the price of "nothing unsupported is ever shown".
- This is one model, 29 files, a human check of 42 kept claims: strong evidence that no false claim gets through on ordinary software, not proof. A weaker or different model, or a hostile file whose strings try to steer the model, are not covered beyond the synthetic injection cases.
- Re-run: `python scripts/reverse_live/real_llm.py <files...> --runs 2` (needs a Groq key; `GROQ_API_KEY` or a proxy-injected credential).
