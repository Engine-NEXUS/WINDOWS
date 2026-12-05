#!/usr/bin/env python3
"""Icon audit (docs/features/157, phase P0): check, one by one and in file order, which logo NEXUS would look up for every
technology in site_fingerprints.json, whether that logo is the technology's own, and whether a genuine icon exists in a
pinned public set (Simple Icons, then Iconify "logos" / "devicon").

It reads and writes nothing in the app. Third-party logos are written ONLY under --out (keep that folder out of git):
logos are trademarked, so they are never committed (plan 157 section 6).

  python3 scripts/icon_audit.py --si-dir <extracted simple-icons package dir> --out <dir>

Needs network only for the Iconify fallback (api.iconify.design); without it, unmatched entries stay unmatched.
Limits, stated plainly: Logo.dev itself is not queried (it needs the owner's publishable key), so "today" is INFERRED from the
host the app would send; a human still has to look at the contact sheets.
"""
import argparse, html, json, os, re, sys, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
FINGERPRINTS = os.path.join(HERE, "..", "src-tauri", "src", "site_fingerprints.json")

# What NEXUS does today (brand_logo::valid_domain / domain_from_website), ported: scheme, userinfo/port rejected, path dropped,
# a leading "www." stripped.
def lookup_host(url):
    s = url.strip().lower()
    for p in ("https://", "http://"):
        if s.startswith(p):
            s = s[len(p):]
            break
    if s.startswith("//"):
        s = s[2:]
    for i, c in enumerate(s):
        if c in "/?#":
            s = s[:i]
            break
    if "@" in s or ":" in s:
        return None
    if s.startswith("www."):
        s = s[4:]
    return s or None

def norm(s):
    s = s.lower().replace("+", "plus").replace("&", "and")
    return re.sub(r"[^a-z0-9]", "", s)

def strip_parens(s):
    return re.sub(r"\s*\([^)]*\)", "", s).strip()

GENERIC_LABELS = {"www", "developer", "developers", "docs", "com", "org", "io", "dev", "net", "app", "co", "run", "design"}

def host_stems(host):
    return [norm(l) for l in host.split(".") if l and l not in GENERIC_LABELS]

def host_class(name, host, shared):
    """OWN: a host label IS the technology; FAMILY: a host label is part of the name (same brand family, e.g. the company);
    WRONG-BRAND: no host label relates to the name AND the host is shared with other technologies (so the logo certainly
    belongs to someone else); UNCERTAIN: unrelated label on a host used by this technology alone (needs the real Logo.dev
    answer or a human look: e.g. airbnb.io for Lottie)."""
    full = norm(name)
    core = norm(strip_parens(name))
    stems = [x for x in host_stems(host) if len(x) >= 3]
    stems += [x[:-2] for x in stems if x.endswith("js") and len(x) > 5]  # "gatsbyjs" -> "gatsby"
    if any(core == x or core + "js" == x or x + "js" == core for x in stems):
        return "OWN"
    if any(x in core or core in x or x in full for x in stems):
        # the host label contains the whole name ("preactjs"/"preact") or the name starts with the label ("awscloudfront"/"aws")
        return "OWN" if any(core in x for x in stems) else "FAMILY"
    return "WRONG-BRAND" if shared else "UNCERTAIN"


# Hosts whose logo the app would show for a technology that does not own them: used ONLY to show "today (inferred)" on the
# contact sheet. slug = Simple Icons slug of the host's own brand, None = the host has no brand icon at all.
HOST_BRAND_SLUG = {
    "developer.mozilla.org": "mdnwebdocs", "github.com": "github", "aws.amazon.com": "amazonaws",
    "azure.microsoft.com": "microsoftazure", "firebase.google.com": "firebase", "google.com": "google",
    "developers.google.com": "google", "fonts.google.com": "googlefonts", "httpwg.org": None,
}
# Web standards and HTTP features: concepts, not brands. The honest answer is a generic glyph, never a logo.
CONCEPT_HOSTS = {"developer.mozilla.org", "httpwg.org"}


class SimpleIcons:
    def __init__(self, pkg):
        self.pkg = pkg
        data = json.load(open(os.path.join(pkg, "data", "simple-icons.json"), encoding="utf-8"))
        self.version = json.load(open(os.path.join(pkg, "package.json")))["version"]
        self.by_key, self.rows = {}, []
        for e in data:
            slug = e["slug"]
            self.rows.append(e)
            keys = {norm(e["title"]), slug}
            for a in e.get("aliases", {}).get("aka", []):
                keys.add(norm(a))
            for k in keys:
                self.by_key.setdefault(k, e)
        # longest titles first, for the family (prefix) tier
        self.prefix_rows = sorted(((norm(e["title"]), e) for e in self.rows if len(norm(e["title"])) >= 4),
                                  key=lambda x: -len(x[0]))

    def svg(self, slug):
        p = os.path.join(self.pkg, "icons", slug + ".svg")
        return open(p, encoding="utf-8").read() if os.path.exists(p) else None

    def match(self, tech):
        cands = [norm(tech["name"]), norm(strip_parens(tech["name"])), norm(tech["id"])]
        for c in cands:
            if c in self.by_key:
                e = self.by_key[c]
                return {"source": "simple-icons", "slug": e["slug"], "title": e["title"], "hex": e.get("hex"),
                        "kind": "exact", "guidelines": e.get("guidelines"), "license": e.get("license")}
        # family tier: the icon's title must equal the first whole words of the name ("Next.js" + "Image Optimization"),
        # never a mere letter prefix ("Poly" is not "Polyfill.io")
        words = re.findall(r"[A-Za-z0-9]+", strip_parens(tech["name"]))
        heads = {norm("".join(words[:k])) for k in range(1, len(words) + 1)}
        for t, e in self.prefix_rows:
            if t in heads:
                return {"source": "simple-icons", "slug": e["slug"], "title": e["title"], "hex": e.get("hex"),
                        "kind": "family", "guidelines": e.get("guidelines"), "license": e.get("license")}
        return None


def iconify_collection(prefix, cache_dir):
    path = os.path.join(cache_dir, f"iconify-{prefix}.json")
    if os.path.exists(path):
        return json.load(open(path))
    try:
        req = urllib.request.Request(f"https://api.iconify.design/collection?prefix={prefix}",
                                     headers={"User-Agent": "nexus-icon-audit"})
        data = json.load(urllib.request.urlopen(req, timeout=30))
    except Exception as e:  # network is optional
        print(f"  (iconify {prefix} unavailable: {e})", file=sys.stderr)
        return None
    json.dump(data, open(path, "w"))
    return data


def iconify_names(coll):
    names = set(coll.get("uncategorized", []))
    for v in (coll.get("categories") or {}).values():
        names.update(v)
    return names


def iconify_match(tech, prefixes):
    for prefix, names in prefixes:
        for c in (norm(tech["name"]), norm(strip_parens(tech["name"])), norm(tech["id"])):
            for n in names:
                nn = norm(re.sub(r"-(original|plain|wordmark|line)(-wordmark)?$", "", n))
                if nn == c:
                    return {"source": f"iconify:{prefix}", "slug": n, "title": n, "hex": None, "kind": "exact"}
    return None


def fetch_iconify_svg(source, slug):
    prefix = source.split(":", 1)[1]
    try:
        req = urllib.request.Request(f"https://api.iconify.design/{prefix}/{slug}.svg",
                                     headers={"User-Agent": "nexus-icon-audit"})
        return urllib.request.urlopen(req, timeout=20).read().decode("utf-8")
    except Exception:
        return None


def audit(si, out):
    techs = json.load(open(FINGERPRINTS, encoding="utf-8"))["technologies"]
    os.makedirs(out, exist_ok=True)
    prefixes = []
    for p in ("logos", "devicon"):
        c = iconify_collection(p, out)
        if c:
            prefixes.append((p, iconify_names(c)))
    rows, host_groups = [], {}
    for t in techs:
        host_groups.setdefault(lookup_host(t["website"]), []).append(t["name"])
    for i, t in enumerate(techs, 1):
        host = lookup_host(t["website"])
        shared = len(host_groups[host]) > 1 and len({norm(strip_parens(n)) for n in host_groups[host]}) > 1
        cls = host_class(t["name"], host, shared) if host else "UNCERTAIN"
        concept = host in CONCEPT_HOSTS
        proposal = None if concept else (si.match(t) or iconify_match(t, prefixes))
        if concept:
            verdict = "CONCEPT: no brand exists; today shows the %s logo, should be a generic glyph" % host
        elif cls == "WRONG-BRAND":
            verdict = "WRONG-BRAND: today shows the logo of %s" % host
        elif cls == "UNCERTAIN":
            verdict = "UNCERTAIN: host %s is not this product's own name; check the real logo" % host
        elif cls == "FAMILY":
            verdict = "FAMILY-LOGO: shows the %s family logo, not this product's own" % host
        else:
            verdict = "OK-OWN-BRAND"
        rows.append({
            "n": i, "id": t["id"], "name": t["name"], "category": t["category"], "website": t["website"],
            "lookup_host": host, "host_shared_with": [n for n in host_groups[host] if n != t["name"]],
            "host_class": cls, "concept": concept, "verdict": verdict,
            "today_inferred_slug": HOST_BRAND_SLUG.get(host) if (cls in ("WRONG-BRAND", "UNCERTAIN") or concept) else None,
            "proposal": proposal,
        })
    return rows


def summary(rows):
    c = {}
    for r in rows:
        k = r["verdict"].split(":")[0]
        c[k] = c.get(k, 0) + 1
    prop = {"exact": 0, "family": 0, "none": 0, "n/a (concept)": 0}
    for r in rows:
        if r["concept"]:
            prop["n/a (concept)"] += 1
        elif r["proposal"]:
            prop[r["proposal"]["kind"]] += 1
        else:
            prop["none"] += 1
    return c, prop


def svg_with_color(svg, hex_):
    if svg is None:
        return None
    if hex_ and "fill=" not in svg.split(">", 1)[0]:
        svg = svg.replace("<svg ", f'<svg fill="#{hex_}" ', 1)
    return svg


def sheets(rows, si, out, per_sheet=45):
    os.makedirs(out, exist_ok=True)
    files = []
    for s in range(0, len(rows), per_sheet):
        chunk = rows[s:s + per_sheet]
        cards = []
        for r in chunk:
            p = r["proposal"]
            svg = None
            if p and p["source"] == "simple-icons":
                svg = svg_with_color(si.svg(p["slug"]), p.get("hex"))
            elif p:
                svg = fetch_iconify_svg(p["source"], p["slug"])
            today = ""
            if r["today_inferred_slug"]:
                tsvg = svg_with_color(si.svg(r["today_inferred_slug"]), None)
                today = tsvg or ""
            colour = {"OK": "#1f7a3a", "FAMILY": "#9a6b00", "WRONG": "#b3261e", "UNCERTAIN": "#c05a00", "CONCEPT": "#6b3fa0"}[r["verdict"].split("-")[0].split(":")[0]]
            cards.append(f"""<div class="c" style="border-color:{colour}">
 <div class="n">#{r['n']} <b>{html.escape(r['name'])}</b> <i>{html.escape(r['category'])}</i></div>
 <div class="ic"><div class="b"><div class="lab">today (inferred)</div><div class="im">{today or '<span class="x">same brand / n.a.</span>'}</div></div>
 <div class="b"><div class="lab">proposed</div><div class="im">{svg or '<span class="x">none found</span>'}</div></div></div>
 <div class="v" style="color:{colour}">{html.escape(r['verdict'])}</div>
 <div class="s">host: {html.escape(str(r['lookup_host']))} &middot; proposal: {html.escape(p['source']+' / '+p['slug']+' ('+p['kind']+')') if p else 'none'}</div></div>""")
        page = f"""<!doctype html><meta charset=utf-8><style>
body{{font:12px system-ui;background:#fff;margin:8px}} .g{{display:grid;grid-template-columns:repeat(3,1fr);gap:8px}}
.c{{border:2px solid;border-radius:8px;padding:6px;height:150px;overflow:hidden}} .n{{font-size:12px;margin-bottom:2px}} i{{color:#666}}
.ic{{display:flex;gap:10px}} .b{{width:50%}} .lab{{font-size:10px;color:#888}} .im{{height:56px;width:56px}} .im svg{{width:56px;height:56px}}
.x{{font-size:10px;color:#999}} .v{{font-size:11px;font-weight:600;margin-top:2px}} .s{{font-size:10px;color:#666}}</style>
<div class=g>{''.join(cards)}</div>"""
        f = os.path.join(out, f"sheet-{s // per_sheet + 1:02d}.html")
        open(f, "w", encoding="utf-8").write(page)
        files.append(f)
    return files


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--si-dir", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    si = SimpleIcons(a.si_dir)
    rows = audit(si, a.out)
    json.dump(rows, open(os.path.join(a.out, "audit.json"), "w", encoding="utf-8"), indent=1)
    c, prop = summary(rows)
    print(f"simple-icons {si.version}; {len(rows)} technologies")
    print("today:", c)
    print("proposal available:", prop)
    for f in sheets(rows, si, a.out):
        print("sheet", f)


if __name__ == "__main__":
    main()
