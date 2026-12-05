# Icon audit, 2026-12-05 (plan 157, phase P0)

Run by `scripts/icon_audit.py` against `src-tauri/src/site_fingerprints.json` (267 technologies) and the Command Hub's
hand-drawn icons. Every one of the 267 was checked in file order on six contact sheets (45 per sheet, #1 to #267), and the 32
Hub icons on a seventh sheet. Contact sheets contain third-party logos, so they are written to `docs/testing/icon-audit-out/`
(git-ignored) and are **not** committed; re-create them with:

```bash
npm pack simple-icons@16.39.0 && mkdir si && tar -xzf simple-icons-16.39.0.tgz -C si
python3 scripts/icon_audit.py --si-dir si/package --out docs/testing/icon-audit-out
```

## What this audit can and cannot prove

* It **cannot** call Logo.dev (needs the owner's publishable key, `pk_...`; the key travels in the URL, so it cannot be injected
  by the sandbox proxy). "Today" on the sheets is therefore **inferred** from the host the app sends (`brand_logo::valid_domain`
  drops the path). Where the owner's real Logo.dev answer matters it is marked UNCERTAIN.
* "Proposed" icons come from Simple Icons 16.39.0 (CC0 files; trademarks remain the brands'), then Iconify `logos` / `devicon`.
  A match by name is **not** proof the icon is the product's own: the audit found false friends (below), so every proposal
  still needs the human review this report records.

## Result for the 267 technologies

| Verdict (today, inferred) | Count | Meaning |
|---|---|---|
| OK-OWN-BRAND | 158 | the host is the product's own name; the logo is right |
| FAMILY-LOGO | 63 | the company/family logo is shown, not the product's own (e.g. every Vercel/Cloudflare/Azure/AWS sub-product) |
| WRONG-BRAND | 16 | a **different brand's** logo is shown (GitHub cat for 13 libraries, Google Fonts for Material Icons, Google for reCAPTCHA, Gatsby for Gatsby Image: see below) |
| UNCERTAIN | 9 | unrelated host used by this product alone (GSAP on greensock.com, Lottie on airbnb.io, AOS, ASP.NET Core, Fathom, Datadog RUM/Logs, @babel/polyfill, RTK Query, Markdown Content) |
| CONCEPT | 21 | web standards with no brand at all: 19 show the **MDN** logo, 2 (HTTP/3, Early Hints) show httpwg.org |

Proposal coverage for the 246 brand entries: **175 exact**, **26 family**, **45 none** (needs another source or a generic glyph).

The earlier "47" in plan 157 counted every shared host; the stricter rule here separates real brand mix-ups (16 + 21 concepts)
from sub-products that legitimately show their parent company's logo (63, a fixable quality gap, not a wrong logo).

## Walk-through, in order (what was seen on each sheet)

* **Sheet 1, #1-45 (frameworks, CSS/UI libraries, icons, animation):** nearly all proposals match the real logo. Flags: #6 AngularJS
  first matched the modern Angular shield (fixed: now the AngularJS icon from devicon); #8 SvelteKit, #29 MUI, #31 Ant Design,
  #33 shadcn/ui, #39 Framer Motion show the family/company logo; #37 Material Icons shows the **Google Fonts** logo today and has
  no proposal; #42 Lottie, #44 AOS, #45 Lenis have none (Simple Icons' "LottieFiles" is a different brand: do not use for the Airbnb library).
* **Sheet 2, #46-90 (build tools, state, CMS, hosting/CDN):** #46 Locomotive Scroll shows the **GitHub** logo, no replacement; #83 Amazon API
  Gateway has no match (name says Amazon, the set says AWS: `logos:aws-api-gateway` exists); wordmarks instead of a symbol for
  #49 Parcel, #51 Rollup, #68 Magento, #87 GitHub Pages, #90 Heroku (usable but small).
* **Sheet 3, #91-135 (hosting, servers, backend, analytics, ads):** #92-94 Azure (x3), #97 IIS, #98 LiteSpeed, #107 ASP.NET, #124 Clarity,
  #127 FullStory, #130 LinkedIn, #133 X/Twitter Pixel have no proposal by name (Iconify has candidates: `devicon:azure`,
  `devicon:dotnetcore`, `devicon:clarity`, `logos:linkedin`, `logos:twitter`; Simple Icons dropped LinkedIn). All proposals shown here are the right logos.
* **Sheet 4, #136-180 (payments, auth, support, monitoring, fonts, maps, video):** **#180 Polyfill.io was matched to Simple Icons' "Poly"
  (a headset company's orange logo)**, a false friend from letter-prefix matching: fixed (whole-word match only; it now has no proposal).
  #162 reCAPTCHA shows the Google "G" today (its own icon exists: `logos:recaptcha`). No proposal: #143 NextAuth, #145 Sign in with Apple
  (`logos:apple` exists), #151 Crisp, #153 Tawk.to, #156 Klaviyo, #159 LogRocket, #165 Cookiebot, #166 OneTrust, #167 Termly, #169 Adobe Fonts.
* **Sheet 5, #181-225 (analytics, security headers, compression, preloading, polyfills, tooling):** this is the sheet that shows the problem you
  saw. #192-204 and #210-215 (security headers, Gzip, preload/prefetch/preconnect, Service Worker) all show the identical **MDN** logo;
  #205, #206, #217, #218, #219 show the **GitHub** cat. Real brands here (Vercel, Netlify, Sentry, TypeScript, ESLint, Prettier, Jest, Vitest) are right.
* **Sheet 6, #226-267 (test/UI/state/router/content/icons):** real brands right. **GitHub cat** for #235 Yup, #246 Wouter, #248 Svelte Routing,
  #256 Rehype, #258 gray-matter, #259 front-matter, #261 imagemin, #262 SVG Sprite. No proposal: #241 Vuex, #247 Vue Router, #257 Unified, #264
  Feather Icons, #265 Heroicons, #266 Tabler Icons. Beware false friends in the candidate search: `feathersjs` is not Feather Icons,
  `unifiedmodelinglanguage` is not Unified, `mattermost` is not gray-matter.

## Command Hub icons (hand-drawn) vs the official files

The app's own components (`McpIcons.tsx`, `ApiKeyIcons.tsx`) were rendered and compared with Simple Icons. The CodeRabbit entry uses a
real file (`frontend/public/brands/coderabbit-orange-mark.svg`, present); the static render could not resolve that path, so it showed
broken there only.

* **Match the official logo:** GitHub (x2), Telegram (x2), WhatsApp, Spotify, Supabase, ElevenLabs, Mistral, Google Maps, Gemini, Figma, Vercel (shown in a tile).
* **Visibly NOT the real logo:** Stripe (the "S" is distorted), Swiggy (an orange map pin, not Swiggy's mark), DeepSeek (a magnifier "Q", the
  brand is a whale), Ollama (a tiny lamp shape, the brand is a llama face), xAI (draws the **X/Twitter** X; xAI's mark is different),
  Anthropic (draws the **Claude** spark, not Anthropic's "A\" mark), OpenRouter, Perplexity, Netlify, Render, Deepgram (different shapes),
  Google Places (a red star tile that is not an official icon).
* **Could not be checked against Simple Icons** (not in the set): Slack, Amazon, Groq, Cerebras, OpenAI, Cohere. Iconify `logos` has
  `slack-icon`, `openai-icon`, `cohere-icon`, `groq`, `cerebras-icon` to compare against; Amazon and Swiggy are in neither set (use
  Logo.dev by domain or the app's own icon source).

## Bugs the audit found in its own matcher (fixed here)

1. Letter-prefix matching: "Polyfill.io" matched "Poly". Now whole words only.
2. Host-name rule too crude: it called Bootstrap/Vite/Django "wrong" (host `getbootstrap.com`, `vitejs.dev`). Now a host label that contains
   the product name counts as the product's own.
3. `gatsbyjs.com` vs "Gatsby Image": trailing "js" is stripped before comparing.

## What this means for the build (plan 157, phases P1 onward)

* Key logos by **technology id**, not by `website` host: that alone fixes the 16 wrong-brand entries.
* Concepts (21) get a generic glyph, never a logo.
* Use the proposal table below as the seed of `brand_icons.json`; the 45 "none" entries need Iconify/Logo.dev by explicit domain or a
  generic glyph, decided one by one.
* Replace the 12 visibly wrong Hub icons with the official files; confirm the 6 unverifiable ones from Iconify.
* Owner action that would close the "today" gap: run the audit with the real Logo.dev key on your machine (an optional `--logo-dev-key`
  mode is planned) so the sheets show what the app actually displays instead of an inference.

## Appendix: all 267, in order

| # | Technology | Category | Host looked up today | Verdict | Proposed icon |
|---|---|---|---|---|---|
| 1 | React | frontend-framework | react.dev | OK-OWN-BRAND | simple-icons / react (exact) |
| 2 | Preact | frontend-framework | preactjs.com | OK-OWN-BRAND | simple-icons / preact (exact) |
| 3 | Vue.js | frontend-framework | vuejs.org | OK-OWN-BRAND | simple-icons / vuedotjs (exact) |
| 4 | Nuxt | meta-framework | nuxt.com | OK-OWN-BRAND | simple-icons / nuxt (exact) |
| 5 | Angular | frontend-framework | angular.io | OK-OWN-BRAND | simple-icons / angular (exact) |
| 6 | AngularJS | frontend-framework | angularjs.org | OK-OWN-BRAND | iconify:devicon / angularjs (exact) |
| 7 | Svelte | frontend-framework | svelte.dev | OK-OWN-BRAND | simple-icons / svelte (exact) |
| 8 | SvelteKit | meta-framework | kit.svelte.dev | FAMILY-LOGO | iconify:logos / svelte-kit (exact) |
| 9 | Next.js | meta-framework | nextjs.org | OK-OWN-BRAND | simple-icons / nextdotjs (exact) |
| 10 | Remix | meta-framework | remix.run | OK-OWN-BRAND | simple-icons / remix (exact) |
| 11 | Gatsby | meta-framework | gatsbyjs.com | OK-OWN-BRAND | simple-icons / gatsby (exact) |
| 12 | Astro | meta-framework | astro.build | OK-OWN-BRAND | simple-icons / astro (exact) |
| 13 | SolidJS | frontend-framework | solidjs.com | OK-OWN-BRAND | simple-icons / solid (exact) |
| 14 | Qwik | frontend-framework | qwik.builder.io | OK-OWN-BRAND | simple-icons / qwik (exact) |
| 15 | Ember.js | frontend-framework | emberjs.com | OK-OWN-BRAND | simple-icons / emberdotjs (exact) |
| 16 | Backbone.js | frontend-framework | backbonejs.org | OK-OWN-BRAND | simple-icons / backbonedotjs (exact) |
| 17 | jQuery | frontend-framework | jquery.com | OK-OWN-BRAND | simple-icons / jquery (exact) |
| 18 | Alpine.js | frontend-framework | alpinejs.dev | OK-OWN-BRAND | simple-icons / alpinedotjs (exact) |
| 19 | htmx | frontend-framework | htmx.org | OK-OWN-BRAND | simple-icons / htmx (exact) |
| 20 | Lit | frontend-framework | lit.dev | OK-OWN-BRAND | simple-icons / lit (exact) |
| 21 | Stimulus | frontend-framework | stimulus.hotwired.dev | OK-OWN-BRAND | simple-icons / stimulus (exact) |
| 22 | Turbo | frontend-framework | turbo.hotwired.dev | OK-OWN-BRAND | simple-icons / turbo (exact) |
| 23 | Livewire | frontend-framework | laravel-livewire.com | OK-OWN-BRAND | simple-icons / livewire (exact) |
| 24 | Inertia.js | frontend-framework | inertiajs.com | OK-OWN-BRAND | simple-icons / inertia (exact) |
| 25 | Tailwind CSS | css-framework | tailwindcss.com | OK-OWN-BRAND | simple-icons / tailwindcss (exact) |
| 26 | Bootstrap | css-framework | getbootstrap.com | OK-OWN-BRAND | simple-icons / bootstrap (exact) |
| 27 | Bulma | css-framework | bulma.io | OK-OWN-BRAND | simple-icons / bulma (exact) |
| 28 | Foundation | css-framework | get.foundation | OK-OWN-BRAND | iconify:logos / foundation (exact) |
| 29 | Material UI (MUI) | ui-library | mui.com | FAMILY-LOGO | simple-icons / mui (exact) |
| 30 | Chakra UI | ui-library | chakra-ui.com | OK-OWN-BRAND | simple-icons / chakraui (exact) |
| 31 | Ant Design | ui-library | ant.design | FAMILY-LOGO | simple-icons / antdesign (exact) |
| 32 | Radix UI | ui-library | radix-ui.com | OK-OWN-BRAND | simple-icons / radixui (exact) |
| 33 | shadcn/ui | ui-library | ui.shadcn.com | FAMILY-LOGO | simple-icons / shadcnui (exact) |
| 34 | Mantine | ui-library | mantine.dev | OK-OWN-BRAND | simple-icons / mantine (exact) |
| 35 | Semantic UI | ui-library | semantic-ui.com | OK-OWN-BRAND | simple-icons / semanticui (exact) |
| 36 | Font Awesome | icons | fontawesome.com | OK-OWN-BRAND | simple-icons / fontawesome (exact) |
| 37 | Material Icons | icons | fonts.google.com | WRONG-BRAND | none |
| 38 | Lucide | icons | lucide.dev | OK-OWN-BRAND | simple-icons / lucide (exact) |
| 39 | Framer Motion | animation | framer.com | FAMILY-LOGO | simple-icons / framer (family) |
| 40 | GSAP | animation | greensock.com | UNCERTAIN | simple-icons / gsap (exact) |
| 41 | Three.js | animation | threejs.org | OK-OWN-BRAND | simple-icons / threedotjs (exact) |
| 42 | Lottie | animation | airbnb.io | UNCERTAIN | none |
| 43 | Swiper | animation | swiperjs.com | OK-OWN-BRAND | simple-icons / swiper (exact) |
| 44 | AOS (Animate On Scroll) | animation | michalsnik.github.io | UNCERTAIN | none |
| 45 | Lenis | animation | lenis.darkroom.engineering | OK-OWN-BRAND | none |
| 46 | Locomotive Scroll | animation | github.com | WRONG-BRAND | none |
| 47 | webpack | build-tool | webpack.js.org | OK-OWN-BRAND | simple-icons / webpack (exact) |
| 48 | Vite | build-tool | vitejs.dev | OK-OWN-BRAND | simple-icons / vite (exact) |
| 49 | Parcel | build-tool | parceljs.org | OK-OWN-BRAND | iconify:logos / parcel (exact) |
| 50 | Turbopack | build-tool | turbo.build | FAMILY-LOGO | iconify:logos / turbopack (exact) |
| 51 | Rollup | build-tool | rollupjs.org | OK-OWN-BRAND | iconify:devicon / rollup (exact) |
| 52 | Redux | state-management | redux.js.org | OK-OWN-BRAND | simple-icons / redux (exact) |
| 53 | MobX | state-management | mobx.js.org | OK-OWN-BRAND | simple-icons / mobx (exact) |
| 54 | Zustand | state-management | zustand.docs.pmnd.rs | OK-OWN-BRAND | iconify:devicon / zustand (exact) |
| 55 | Apollo GraphQL | state-management | apollographql.com | OK-OWN-BRAND | simple-icons / apollographql (exact) |
| 56 | Axios | state-management | axios-http.com | OK-OWN-BRAND | simple-icons / axios (exact) |
| 57 | WordPress | cms | wordpress.org | OK-OWN-BRAND | simple-icons / wordpress (exact) |
| 58 | WooCommerce | ecommerce | woocommerce.com | OK-OWN-BRAND | simple-icons / woocommerce (exact) |
| 59 | Elementor | cms | elementor.com | OK-OWN-BRAND | simple-icons / elementor (exact) |
| 60 | Yoast SEO | cms | yoast.com | FAMILY-LOGO | simple-icons / yoast (exact) |
| 61 | Shopify | ecommerce | shopify.com | OK-OWN-BRAND | simple-icons / shopify (exact) |
| 62 | Wix | cms | wix.com | OK-OWN-BRAND | simple-icons / wix (exact) |
| 63 | Squarespace | cms | squarespace.com | OK-OWN-BRAND | simple-icons / squarespace (exact) |
| 64 | Webflow | cms | webflow.com | OK-OWN-BRAND | simple-icons / webflow (exact) |
| 65 | Ghost | cms | ghost.org | OK-OWN-BRAND | simple-icons / ghost (exact) |
| 66 | Drupal | cms | drupal.org | OK-OWN-BRAND | simple-icons / drupal (exact) |
| 67 | Joomla | cms | joomla.org | OK-OWN-BRAND | simple-icons / joomla (exact) |
| 68 | Magento (Adobe Commerce) | ecommerce | magento.com | OK-OWN-BRAND | iconify:devicon / magento (exact) |
| 69 | BigCommerce | ecommerce | bigcommerce.com | OK-OWN-BRAND | simple-icons / bigcommerce (exact) |
| 70 | PrestaShop | ecommerce | prestashop.com | OK-OWN-BRAND | simple-icons / prestashop (exact) |
| 71 | Contentful | headless-cms | contentful.com | OK-OWN-BRAND | simple-icons / contentful (exact) |
| 72 | Sanity | headless-cms | sanity.io | OK-OWN-BRAND | simple-icons / sanity (exact) |
| 73 | Strapi | headless-cms | strapi.io | OK-OWN-BRAND | simple-icons / strapi (exact) |
| 74 | Prismic | headless-cms | prismic.io | OK-OWN-BRAND | simple-icons / prismic (exact) |
| 75 | Storyblok | headless-cms | storyblok.com | OK-OWN-BRAND | simple-icons / storyblok (exact) |
| 76 | Medium | cms | medium.com | OK-OWN-BRAND | simple-icons / medium (exact) |
| 77 | Vercel | hosting | vercel.com | OK-OWN-BRAND | simple-icons / vercel (exact) |
| 78 | Netlify | hosting | netlify.com | OK-OWN-BRAND | simple-icons / netlify (exact) |
| 79 | Cloudflare CDN/Proxy | cdn | cloudflare.com | FAMILY-LOGO | simple-icons / cloudflare (family) |
| 80 | Cloudflare Pages | hosting | pages.cloudflare.com | FAMILY-LOGO | simple-icons / cloudflarepages (exact) |
| 81 | AWS CloudFront | cdn | aws.amazon.com | FAMILY-LOGO | iconify:logos / aws-cloudfront (exact) |
| 82 | AWS S3 Static Hosting | hosting | aws.amazon.com | FAMILY-LOGO | iconify:logos / aws-s3 (exact) |
| 83 | Amazon API Gateway | backend-framework | aws.amazon.com | FAMILY-LOGO | none |
| 84 | Fastly | cdn | fastly.com | OK-OWN-BRAND | simple-icons / fastly (exact) |
| 85 | Akamai | cdn | akamai.com | OK-OWN-BRAND | simple-icons / akamai (exact) |
| 86 | Google Cloud / Firebase Hosting | hosting | firebase.google.com | FAMILY-LOGO | simple-icons / googlecloud (family) |
| 87 | GitHub Pages | hosting | pages.github.com | FAMILY-LOGO | simple-icons / githubpages (exact) |
| 88 | Render | hosting | render.com | OK-OWN-BRAND | simple-icons / render (exact) |
| 89 | Fly.io | hosting | fly.io | FAMILY-LOGO | simple-icons / flydotio (exact) |
| 90 | Heroku | hosting | heroku.com | OK-OWN-BRAND | iconify:logos / heroku (exact) |
| 91 | DigitalOcean App Platform | hosting | digitalocean.com | FAMILY-LOGO | simple-icons / digitalocean (exact) |
| 92 | Azure Front Door | cdn | azure.microsoft.com | FAMILY-LOGO | none |
| 93 | Azure App Service | hosting | azure.microsoft.com | FAMILY-LOGO | none |
| 94 | Azure Static Web Apps | hosting | azure.microsoft.com | FAMILY-LOGO | none |
| 95 | nginx | web-server | nginx.org | OK-OWN-BRAND | simple-icons / nginx (exact) |
| 96 | Apache HTTP Server | web-server | httpd.apache.org | FAMILY-LOGO | simple-icons / apache (exact) |
| 97 | Microsoft IIS | web-server | iis.net | FAMILY-LOGO | none |
| 98 | LiteSpeed | web-server | litespeedtech.com | OK-OWN-BRAND | none |
| 99 | Caddy | web-server | caddyserver.com | OK-OWN-BRAND | simple-icons / caddy (exact) |
| 100 | Envoy Proxy | web-server | envoyproxy.io | OK-OWN-BRAND | simple-icons / envoyproxy (exact) |
| 101 | Node.js | backend-language | nodejs.org | OK-OWN-BRAND | simple-icons / nodedotjs (exact) |
| 102 | Express | backend-framework | expressjs.com | OK-OWN-BRAND | simple-icons / express (exact) |
| 103 | PHP | backend-language | php.net | OK-OWN-BRAND | simple-icons / php (exact) |
| 104 | Laravel | backend-framework | laravel.com | OK-OWN-BRAND | simple-icons / laravel (exact) |
| 105 | Django | backend-framework | djangoproject.com | OK-OWN-BRAND | simple-icons / django (exact) |
| 106 | Ruby on Rails | backend-framework | rubyonrails.org | OK-OWN-BRAND | simple-icons / rubyonrails (exact) |
| 107 | ASP.NET Core | backend-framework | dotnet.microsoft.com | UNCERTAIN | none |
| 108 | Spring Boot | backend-framework | spring.io | FAMILY-LOGO | simple-icons / springboot (exact) |
| 109 | Flask | backend-framework | flask.palletsprojects.com | OK-OWN-BRAND | simple-icons / flask (exact) |
| 110 | Supabase | database-baas | supabase.com | OK-OWN-BRAND | simple-icons / supabase (exact) |
| 111 | Firebase | database-baas | firebase.google.com | OK-OWN-BRAND | simple-icons / firebase (exact) |
| 112 | Appwrite | database-baas | appwrite.io | OK-OWN-BRAND | simple-icons / appwrite (exact) |
| 113 | PocketBase | database-baas | pocketbase.io | OK-OWN-BRAND | simple-icons / pocketbase (exact) |
| 114 | Hasura | database-baas | hasura.io | OK-OWN-BRAND | simple-icons / hasura (exact) |
| 115 | Google Analytics (UA/GA4) | analytics | analytics.google.com | FAMILY-LOGO | simple-icons / googleanalytics (exact) |
| 116 | Google Tag Manager | tag-manager | tagmanager.google.com | FAMILY-LOGO | simple-icons / googletagmanager (exact) |
| 117 | Plausible Analytics | analytics | plausible.io | FAMILY-LOGO | simple-icons / plausibleanalytics (exact) |
| 118 | Fathom Analytics | analytics | usefathom.com | UNCERTAIN | simple-icons / fathom (exact) |
| 119 | Matomo (Piwik) | analytics | matomo.org | OK-OWN-BRAND | simple-icons / matomo (exact) |
| 120 | Mixpanel | analytics | mixpanel.com | OK-OWN-BRAND | simple-icons / mixpanel (exact) |
| 121 | Amplitude | analytics | amplitude.com | OK-OWN-BRAND | iconify:logos / amplitude (exact) |
| 122 | Segment | analytics | segment.com | OK-OWN-BRAND | iconify:logos / segment (exact) |
| 123 | Hotjar | analytics | hotjar.com | OK-OWN-BRAND | simple-icons / hotjar (exact) |
| 124 | Microsoft Clarity | analytics | clarity.microsoft.com | FAMILY-LOGO | none |
| 125 | PostHog | analytics | posthog.com | OK-OWN-BRAND | simple-icons / posthog (exact) |
| 126 | Heap | analytics | heap.io | OK-OWN-BRAND | iconify:logos / heap (exact) |
| 127 | FullStory | analytics | fullstory.com | OK-OWN-BRAND | none |
| 128 | Meta Pixel (Facebook Pixel) | advertising | facebook.com | FAMILY-LOGO | simple-icons / meta (family) |
| 129 | TikTok Pixel | advertising | ads.tiktok.com | FAMILY-LOGO | simple-icons / tiktok (family) |
| 130 | LinkedIn Insight Tag | advertising | linkedin.com | FAMILY-LOGO | none |
| 131 | Google Ads Conversion Tracking | advertising | ads.google.com | FAMILY-LOGO | simple-icons / googleads (exact) |
| 132 | Google AdSense | advertising | google.com | FAMILY-LOGO | simple-icons / googleadsense (exact) |
| 133 | X/Twitter Pixel | advertising | ads.twitter.com | FAMILY-LOGO | none |
| 134 | Stripe | payments | stripe.com | OK-OWN-BRAND | simple-icons / stripe (exact) |
| 135 | PayPal | payments | paypal.com | OK-OWN-BRAND | simple-icons / paypal (exact) |
| 136 | Razorpay | payments | razorpay.com | OK-OWN-BRAND | simple-icons / razorpay (exact) |
| 137 | Square | payments | squareup.com | OK-OWN-BRAND | simple-icons / square (exact) |
| 138 | Adyen | payments | adyen.com | OK-OWN-BRAND | simple-icons / adyen (exact) |
| 139 | Auth0 | auth | auth0.com | OK-OWN-BRAND | simple-icons / auth0 (exact) |
| 140 | Okta | auth | okta.com | OK-OWN-BRAND | simple-icons / okta (exact) |
| 141 | Clerk | auth | clerk.com | OK-OWN-BRAND | simple-icons / clerk (exact) |
| 142 | Firebase Authentication | auth | firebase.google.com | FAMILY-LOGO | simple-icons / firebase (family) |
| 143 | NextAuth.js | auth | next-auth.js.org | OK-OWN-BRAND | none |
| 144 | Google Sign-In | auth | developers.google.com | FAMILY-LOGO | simple-icons / google (family) |
| 145 | Sign in with Apple | auth | developer.apple.com | FAMILY-LOGO | none |
| 146 | Algolia | search | algolia.com | OK-OWN-BRAND | simple-icons / algolia (exact) |
| 147 | Elasticsearch | search | elastic.co | FAMILY-LOGO | simple-icons / elasticsearch (exact) |
| 148 | Typesense | search | typesense.org | OK-OWN-BRAND | iconify:logos / typesense (exact) |
| 149 | Intercom | chat-support | intercom.com | OK-OWN-BRAND | simple-icons / intercom (exact) |
| 150 | Zendesk | chat-support | zendesk.com | OK-OWN-BRAND | simple-icons / zendesk (exact) |
| 151 | Crisp | chat-support | crisp.chat | OK-OWN-BRAND | none |
| 152 | Drift | chat-support | drift.com | OK-OWN-BRAND | iconify:logos / drift (exact) |
| 153 | Tawk.to | chat-support | tawk.to | FAMILY-LOGO | none |
| 154 | HubSpot | email-marketing | hubspot.com | OK-OWN-BRAND | simple-icons / hubspot (exact) |
| 155 | Mailchimp | email-marketing | mailchimp.com | OK-OWN-BRAND | simple-icons / mailchimp (exact) |
| 156 | Klaviyo | email-marketing | klaviyo.com | OK-OWN-BRAND | none |
| 157 | Sentry | monitoring | sentry.io | OK-OWN-BRAND | simple-icons / sentry (exact) |
| 158 | Datadog RUM | monitoring | datadoghq.com | UNCERTAIN | simple-icons / datadog (family) |
| 159 | LogRocket | monitoring | logrocket.com | OK-OWN-BRAND | none |
| 160 | New Relic Browser | monitoring | newrelic.com | FAMILY-LOGO | simple-icons / newrelic (exact) |
| 161 | Bugsnag | monitoring | bugsnag.com | OK-OWN-BRAND | iconify:logos / bugsnag (exact) |
| 162 | reCAPTCHA | security | google.com | WRONG-BRAND | iconify:logos / recaptcha (exact) |
| 163 | hCaptcha | security | hcaptcha.com | OK-OWN-BRAND | iconify:logos / hcaptcha (exact) |
| 164 | Cloudflare Turnstile | security | cloudflare.com | FAMILY-LOGO | simple-icons / cloudflare (family) |
| 165 | Cookiebot | cookie-consent | cookiebot.com | OK-OWN-BRAND | none |
| 166 | OneTrust | cookie-consent | onetrust.com | OK-OWN-BRAND | none |
| 167 | Termly | cookie-consent | termly.io | OK-OWN-BRAND | none |
| 168 | Google Fonts | fonts | fonts.google.com | FAMILY-LOGO | simple-icons / googlefonts (exact) |
| 169 | Adobe Fonts (Typekit) | fonts | fonts.adobe.com | FAMILY-LOGO | none |
| 170 | Google Maps Embed/API | maps | developers.google.com | FAMILY-LOGO | simple-icons / googlemaps (exact) |
| 171 | Mapbox | maps | mapbox.com | OK-OWN-BRAND | simple-icons / mapbox (exact) |
| 172 | Leaflet | maps | leafletjs.com | OK-OWN-BRAND | simple-icons / leaflet (exact) |
| 173 | YouTube Embed | video | youtube.com | FAMILY-LOGO | simple-icons / youtube (family) |
| 174 | Vimeo Embed | video | vimeo.com | FAMILY-LOGO | simple-icons / vimeo (family) |
| 175 | Optimizely | ab-testing | optimizely.com | OK-OWN-BRAND | iconify:logos / optimizely (exact) |
| 176 | VWO | ab-testing | vwo.com | OK-OWN-BRAND | iconify:logos / vwo (exact) |
| 177 | LaunchDarkly | ab-testing | launchdarkly.com | OK-OWN-BRAND | iconify:logos / launchdarkly (exact) |
| 178 | Lodash | programming-language | lodash.com | OK-OWN-BRAND | simple-icons / lodash (exact) |
| 179 | Moment.js | programming-language | momentjs.com | OK-OWN-BRAND | iconify:logos / momentjs (exact) |
| 180 | Polyfill.io | programming-language | polyfill.io | FAMILY-LOGO | none |
| 181 | Gatsby Image | cms | gatsbyjs.com | FAMILY-LOGO | simple-icons / gatsby (family) |
| 182 | Next.js Image Optimization | meta-framework | nextjs.org | FAMILY-LOGO | simple-icons / nextdotjs (family) |
| 183 | Vercel Analytics | analytics | vercel.com | FAMILY-LOGO | simple-icons / vercel (family) |
| 184 | Vercel Speed Insights | analytics | vercel.com | FAMILY-LOGO | simple-icons / vercel (family) |
| 185 | Netlify Analytics | analytics | netlify.com | FAMILY-LOGO | simple-icons / netlify (family) |
| 186 | Cloudflare Web Analytics | analytics | cloudflare.com | FAMILY-LOGO | simple-icons / cloudflare (family) |
| 187 | Umami Analytics | analytics | umami.is | FAMILY-LOGO | simple-icons / umami (exact) |
| 188 | GoatCounter | analytics | goatcounter.com | OK-OWN-BRAND | none |
| 189 | Microsoft Clarity | analytics | clarity.microsoft.com | FAMILY-LOGO | iconify:devicon / clarity (exact) |
| 190 | Sentry Tracing | monitoring | docs.sentry.io | FAMILY-LOGO | simple-icons / sentry (family) |
| 191 | Datadog Logs | monitoring | docs.datadoghq.com | UNCERTAIN | simple-icons / datadog (family) |
| 192 | Content Security Policy | security | developer.mozilla.org | CONCEPT | generic glyph |
| 193 | HSTS | security | developer.mozilla.org | CONCEPT | generic glyph |
| 194 | X-Frame-Options | security | developer.mozilla.org | CONCEPT | generic glyph |
| 195 | X-Content-Type-Options | security | developer.mozilla.org | CONCEPT | generic glyph |
| 196 | Referrer Policy | security | developer.mozilla.org | CONCEPT | generic glyph |
| 197 | Permissions Policy | security | developer.mozilla.org | CONCEPT | generic glyph |
| 198 | Cross-Origin Embedder Policy | security | developer.mozilla.org | CONCEPT | generic glyph |
| 199 | Cross-Origin Opener Policy | security | developer.mozilla.org | CONCEPT | generic glyph |
| 200 | Cross-Origin Resource Policy | security | developer.mozilla.org | CONCEPT | generic glyph |
| 201 | Trusted Types | security | developer.mozilla.org | CONCEPT | generic glyph |
| 202 | Expect-CT | security | developer.mozilla.org | CONCEPT | generic glyph |
| 203 | Feature Policy (deprecated) | security | developer.mozilla.org | CONCEPT | generic glyph |
| 204 | Gzip Compression | web-server | developer.mozilla.org | CONCEPT | generic glyph |
| 205 | Brotli Compression | web-server | github.com | WRONG-BRAND | iconify:logos / brotli (exact) |
| 206 | Zstandard Compression | web-server | github.com | WRONG-BRAND | none |
| 207 | HTTP/2 | web-server | http2.github.io | OK-OWN-BRAND | none |
| 208 | HTTP/3 (QUIC) | web-server | httpwg.org | CONCEPT | generic glyph |
| 209 | Early Hints (103) | web-server | httpwg.org | CONCEPT | generic glyph |
| 210 | Resource Preloading | build-tool | developer.mozilla.org | CONCEPT | generic glyph |
| 211 | Resource Prefetching | build-tool | developer.mozilla.org | CONCEPT | generic glyph |
| 212 | Preconnect | build-tool | developer.mozilla.org | CONCEPT | generic glyph |
| 213 | DNS Prefetch | build-tool | developer.mozilla.org | CONCEPT | generic glyph |
| 214 | Module Preload | build-tool | developer.mozilla.org | CONCEPT | generic glyph |
| 215 | Service Worker | build-tool | developer.mozilla.org | CONCEPT | generic glyph |
| 216 | Progressive Web App | build-tool | web.dev | FAMILY-LOGO | simple-icons / pwa (exact) |
| 217 | Web Vitals Library | analytics | github.com | WRONG-BRAND | none |
| 218 | core-js | programming-language | github.com | WRONG-BRAND | iconify:devicon / corejs (exact) |
| 219 | regenerator-runtime | programming-language | github.com | WRONG-BRAND | none |
| 220 | @babel/polyfill (legacy) | programming-language | babeljs.io | FAMILY-LOGO | simple-icons / babel (family) |
| 221 | TypeScript | programming-language | typescriptlang.org | OK-OWN-BRAND | simple-icons / typescript (exact) |
| 222 | ESLint | build-tool | eslint.org | OK-OWN-BRAND | simple-icons / eslint (exact) |
| 223 | Prettier | build-tool | prettier.io | OK-OWN-BRAND | simple-icons / prettier (exact) |
| 224 | Jest | build-tool | jestjs.io | OK-OWN-BRAND | simple-icons / jest (exact) |
| 225 | Vitest | build-tool | vitest.dev | OK-OWN-BRAND | simple-icons / vitest (exact) |
| 226 | Playwright | build-tool | playwright.dev | OK-OWN-BRAND | iconify:logos / playwright (exact) |
| 227 | Cypress | build-tool | cypress.io | OK-OWN-BRAND | simple-icons / cypress (exact) |
| 228 | Storybook | build-tool | storybook.js.org | OK-OWN-BRAND | simple-icons / storybook (exact) |
| 229 | Headless UI (Svelte) | ui-library | headlessui.com | OK-OWN-BRAND | simple-icons / headlessui (exact) |
| 230 | Headless UI (React) | ui-library | headlessui.com | OK-OWN-BRAND | simple-icons / headlessui (exact) |
| 231 | Headless UI (Vue) | ui-library | headlessui.com | OK-OWN-BRAND | simple-icons / headlessui (exact) |
| 232 | React Hook Form | ui-library | react-hook-form.com | OK-OWN-BRAND | simple-icons / reacthookform (exact) |
| 233 | Formik | ui-library | formik.org | OK-OWN-BRAND | simple-icons / formik (exact) |
| 234 | Zod | programming-language | zod.dev | OK-OWN-BRAND | simple-icons / zod (exact) |
| 235 | Yup | programming-language | github.com | WRONG-BRAND | none |
| 236 | TanStack Query (React Query) | state-management | tanstack.com | FAMILY-LOGO | simple-icons / reactquery (exact) |
| 237 | SWR | state-management | swr.vercel.app | OK-OWN-BRAND | simple-icons / swr (exact) |
| 238 | RTK Query | state-management | redux-toolkit.js.org | UNCERTAIN | none |
| 239 | TanStack Query (Vue) | state-management | tanstack.com | FAMILY-LOGO | simple-icons / tanstack (family) |
| 240 | Pinia | state-management | pinia.vuejs.org | OK-OWN-BRAND | simple-icons / pinia (exact) |
| 241 | Vuex | state-management | vuex.vuejs.org | OK-OWN-BRAND | none |
| 242 | Recoil | state-management | recoiljs.org | OK-OWN-BRAND | simple-icons / recoil (exact) |
| 243 | Jotai | state-management | jotai.org | OK-OWN-BRAND | iconify:logos / jotai (exact) |
| 244 | XState | state-management | xstate.js.org | OK-OWN-BRAND | simple-icons / xstate (exact) |
| 245 | React Router | frontend-framework | reactrouter.com | OK-OWN-BRAND | simple-icons / reactrouter (exact) |
| 246 | Wouter | frontend-framework | github.com | WRONG-BRAND | none |
| 247 | Vue Router | frontend-framework | router.vuejs.org | FAMILY-LOGO | none |
| 248 | Svelte Routing | frontend-framework | github.com | WRONG-BRAND | simple-icons / svelte (family) |
| 249 | TanStack Router | frontend-framework | tanstack.com | FAMILY-LOGO | simple-icons / tanstack (family) |
| 250 | Remix Router | frontend-framework | remix.run | FAMILY-LOGO | simple-icons / remix (family) |
| 251 | Next.js Router (App Router) | meta-framework | nextjs.org | FAMILY-LOGO | simple-icons / nextdotjs (family) |
| 252 | Astro File-based Routing | meta-framework | docs.astro.build | FAMILY-LOGO | simple-icons / astro (family) |
| 253 | Markdown Content | cms | markdownguide.org | UNCERTAIN | simple-icons / markdown (exact) |
| 254 | MDX | cms | mdxjs.com | OK-OWN-BRAND | simple-icons / mdx (exact) |
| 255 | Remark | cms | remark.js.org | OK-OWN-BRAND | simple-icons / remark (exact) |
| 256 | Rehype | cms | github.com | WRONG-BRAND | none |
| 257 | Unified | cms | unifiedjs.com | OK-OWN-BRAND | none |
| 258 | gray-matter | cms | github.com | WRONG-BRAND | none |
| 259 | front-matter | cms | github.com | WRONG-BRAND | none |
| 260 | Sharp (Image Processing) | build-tool | sharp.pixelplumbing.com | OK-OWN-BRAND | simple-icons / sharp (exact) |
| 261 | imagemin | build-tool | github.com | WRONG-BRAND | iconify:logos / imagemin (exact) |
| 262 | SVG Sprite | icons | github.com | WRONG-BRAND | none |
| 263 | Iconify | icons | iconify.design | OK-OWN-BRAND | simple-icons / iconify (exact) |
| 264 | Feather Icons | icons | feathericons.com | OK-OWN-BRAND | none |
| 265 | Heroicons | icons | heroicons.com | OK-OWN-BRAND | none |
| 266 | Tabler Icons | icons | tabler-icons.io | OK-OWN-BRAND | none |
| 267 | Phosphor Icons | icons | phosphoricons.com | OK-OWN-BRAND | simple-icons / phosphoricons (exact) |
