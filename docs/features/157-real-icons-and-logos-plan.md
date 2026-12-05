# 157 — Real icons and logos for apps, websites and technologies (PLAN ONLY, nothing built)

Owner request (2026-12-05): the icons NEXUS shows for apps and websites are right for famous products and wrong for the
rest. Find every icon source (Windows, macOS, Linux, the web), get the genuine logo of every app, and plan it so no icon is fake.

Status: **plan only.** Findings below were read from the source in this repo and from public docs on 2026-12-05; none of the
proposed code exists or has run.

## 1. What is wrong today (evidence from the source)

| # | Finding | Where | Effect |
|---|---|---|---|
| 1 | A technology's logo is looked up by the **host** of its `website` field. `valid_domain` strips the path, so `developer.mozilla.org/.../CSP` becomes `developer.mozilla.org`. | `brand_logo::domain_from_website`, `reverse_engineer::logo_domains`, `logo_patch_json`, `stack_payload_for_site` | Several products get **another brand's logo**. |
| 2 | In `site_fingerprints.json` (267 technologies) the `website` field is a documentation link, not a brand identity. 47 entries share a host with an unrelated brand: **19 → MDN** (security headers, compression, preload/prefetch, service worker), **14 → github.com** (core-js, Yup, Wouter, imagemin, gray-matter…), 3 → aws.amazon.com, 3 → azure.microsoft.com, 2+2+2 → google.com / developers.google.com / fonts.google.com, 2 → httpwg.org. | `src-tauri/src/site_fingerprints.json` | About 18 % of entries show a wrong or meaningless logo (the MDN logo for "HSTS", the GitHub cat for "Yup"). |
| 3 | Famous products look right only because their `website` host is also their brand domain and Logo.dev has them. | same | Matches the owner's observation: "famous ones are correct, the rest are wrong". |
| 4 | Concepts (HSTS, gzip, HTTP/3, early hints) are not brands and have no logo at all, but the pipeline still asks for one. | same | There is nothing correct to show; a neutral glyph is the honest answer. |
| 5 | The Command Hub icons for MCP servers and API keys (`McpIcons.tsx` 172 lines, `ApiKeyIcons.tsx` 568 lines) are **hand-written SVG approximations**; the comments say "official" but nothing checks them against the brand's own file. | `frontend/src/settings-sidebar/` | Some are probably close, some are not; none is verified. |
| 6 | Installed apps: the registry scan already reads the `DisplayIcon` value (only to find the exe) and the Linux scan reads `Icon=` and discards it (`let _ = icon;`). No code extracts an installed app's own icon on any OS. | `app_registry.rs` (≈1533, ≈2051) | The app's real icon is on the machine but unused. |
| 7 | Screen-tour callouts take a `brand` domain from the vision model, but it is only accepted when the brand's name appears in the item's own text. | `screen_tour::parse_brand` | Sound as a gate; fine to keep. |

## 2. Principle: an icon is shown only if its origin is known

Every icon carries **provenance** (source, URL or file path, SHA-256 of the image, time fetched, licence note). If no tier
below can supply a genuine icon, the UI shows a plain **category glyph or monogram labelled as generic**, never another
brand's logo. "Wrong" is worse than "missing".

## 3. Sources, best first (the resolver tries them in this order)

### Tier 0 — the app's own icon, read from the user's machine (for installed apps)

* **Windows:** `IShellItemImageFactory::GetImage(256×256, SIIGBF_ICONONLY)` on the exe or the Start-menu shortcut (documented:
  size is a parameter, `SIIGBF_ICONONLY` avoids a document thumbnail, free the bitmap with `DeleteObject`, do not call on the UI
  thread). `SHGetFileInfoW(SHGFI_ICON|SHGFI_LARGEICON)` is the simpler, smaller fallback. For packaged (MSIX/UWP) apps read the
  logo assets declared in `AppxManifest.xml` (`Square44x44Logo`, `Square150x150Logo` with their `scale-*`/`targetsize-*` files)
  — **not yet verified against Microsoft's page** (the research pass could not read it; to be checked before building).
* **macOS:** the `.app` bundle's `Contents/Info.plist` key `CFBundleIconFile` (or `CFBundleIconName`) names an `.icns` in
  `Contents/Resources`; decode the largest member. Newer apps keep icons in `Assets.car`; for those ask AppKit
  (`NSWorkspace.icon(forFile:)`). **Not verified** (Apple's doc pages returned no body to the research pass); the macOS CI
  runner has many real apps, so this tier can be tested for free there.
* **Linux:** `.desktop` `Icon=` — an absolute path is used as is, otherwise resolved through the freedesktop icon-theme
  lookup (`~/.icons`, `$XDG_DATA_DIRS/icons`, `/usr/share/pixmaps`; current theme → `Inherits` → `hicolor`; `.png`, `.svg`, `.xpm`).
  Verified from the specs; testable in this Linux container.

This is the only tier that gives the **real icon of the real installed app** for every app, famous or not.

### Tier 1 — the website's own icon (for websites)

Read what the site itself publishes: `manifest.webmanifest` `icons[]` (documented fields `src`, `sizes`, `type`, `purpose`; SVG
uses `sizes: "any"`), `<link rel="apple-touch-icon">` (Apple's documented sizes 152/167/180), `<link rel="icon">` (prefer SVG,
then the largest PNG), then `/favicon.ico`. `mask-icon` and the `/favicon.ico` fallback were **not covered** by the pages read,
so they stay "to be verified". Fetch only through the existing SSRF guard in `site_probe.rs`.

### Tier 2 — a curated brand table keyed by **technology id**, not by host

* **Simple Icons** (npm `simple-icons`, pinned version): "over 3,400" brand SVGs; `LICENSE.md` is CC0 1.0, but its
  `DISCLAIMER.md` says CC0 does not mean every icon is CC0 (see each entry's `license` field) and that trademarks remain the
  brand's ("seek the correct permissions"). Each entry has an official `hex` colour and a `guidelines` link.
* **Iconify** `https://api.iconify.design/{prefix}/{name}.svg` for sets Simple Icons lacks: `logos` (CC0), `devicon` (MIT),
  `vscode-icons` (MIT), `file-icons` (ISC). The public API has unpublished limits, so fetch once and cache, or self-host.
* New file `src-tauri/src/brand_icons.json`: `technology id → { source: "simpleicons" | "iconify", slug } | { domain } | { glyph }`,
  **independent of the documentation `website` field**. Built by a script, then reviewed by hand once.

### Tier 3 — Logo.dev, but only for an explicit brand domain

Keep the current pipeline, but feed it a dedicated `logo_domain` (or the brand **name** through `img.logo.dev/name/{brand}`),
never the documentation host. Search (`api.logo.dev/v2/search`) can propose the domain for new entries and needs the secret
key, server-side only. Attribution link already exists in `StackView`.

### Tier 4 — honest fallback

Category glyph (security header, compression, router, analytics…) or a monogram, marked generic. Never a borrowed logo.

## 4. Proof that an icon is genuine (the "extremely valid" gate)

1. **Collision test (CI):** no two technologies with different brands may resolve to the same logo domain/slug unless the table
   says so explicitly. This alone would have caught findings 1–2.
2. **Image-hash test (CI + at runtime):** if two different technologies produce the same image SHA-256, flag it.
3. **Provenance on every cached icon**, shown in a debug view; an icon without provenance is not displayed.
4. **Contact-sheet audit:** a generated page rendering all 267 technologies, the MCP/API-key icons and a sample of the
   user's installed apps beside their names for one human review pass; reviewed entries get a `reviewed: true` flag.
5. **Coverage metric:** per source tier, how many of the 267 technologies and N installed apps get a genuine icon vs the
   generic fallback; tracked in CI output.

## 5. Phases (each ends with tests; nothing here is started)

| Phase | Work | Done when |
|---|---|---|
| P0 | Audit script + contact sheet over today's behaviour; list every entry whose logo host is shared or conceptual | Report of the 47 + concepts; owner confirms the list |
| P1 | `brand_icons.json` + resolver by technology id (Tier 2/3/4), collision + hash tests, UI shows provenance and the generic fallback | The 47 wrong entries fixed; CI tests green; contact sheet reviewed |
| P2 | Replace hand-drawn `McpIcons.tsx` / `ApiKeyIcons.tsx` with Simple Icons / official files, keep the old ones as a last-resort fallback until each is reviewed | Every Command Hub icon has a recorded source |
| P3 | Tier 1 website icons (manifest / apple-touch / link rel / favicon) with the SSRF guard | Scanned sites show their own icon; tests on local mock pages |
| P4 | Tier 0 on Windows (`IShellItemImageFactory`, MSIX manifest), Linux (`.desktop` + icon theme); cache under the app data dir | Real icons for installed apps on those OSes; extractor tests (Linux here, Windows on the CI runner) |
| P5 | Tier 0 on macOS (`.icns`, AppKit fallback) | Test on the free `macos-14` runner against apps it ships; **real-Mac check still needed** |
| P6 | Show the real app icon whenever NEXUS opens / inspects an app, with the same provenance rules | Live check on the owner's machines |

## 6. Rules and risks to decide

* **Licensing:** app and brand icons are trademarked or copyrighted. Plan: do **not** commit or bundle third-party app icons;
  extract them from the user's own machine at run time and cache locally for that user. Brand logos are fetched and cached per
  the provider's terms. Logo.dev's fair-use page says to load images "in your users' browsers and apps", not through a server
  that passes them on, and "to store logos yourself, download them through the Logo.dev API"; caching terms were not on the
  pages read, so **confirm with Logo.dev** before relying on the existing 30-day disk cache.
* **"Reverse engineer":** reading icon resources from installed apps is resource extraction, not decompilation, and nothing
  more is needed. Some EULAs restrict redistribution, which is why Tier 0 stays local and per-user.
* **Network:** Simple Icons can be pinned and bundled (a few MB); Iconify and Logo.dev are network calls and need caching and
  timeouts like `brand_logo.rs` already has.
* **Cannot be tested in the cloud container:** Windows shell icons, MSIX, macOS AppKit and any "does it look right" judgement.
  Those need the Windows/macOS CI runners and then the owner's eyes.

## 7. Open questions for the owner

1. Which screens count as "when it opens the app or website"? This plan assumes the Tech Stack view of "reverse engineer this
   website/app", app inspection, the screen tour, and the Command Hub icons. If another screen shows wrong icons, name it.
2. Is bundling a pinned Simple Icons set in the installer acceptable (offline, a few MB), or should everything be fetched?
3. Do you want a Logo.dev contact about caching terms before P1, or is a 24 h / 30 day cache you already ship acceptable?
