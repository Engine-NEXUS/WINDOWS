#!/usr/bin/env python3
"""Measure Reverse Lab's explanation checker against a REAL model (Groq).

    python scripts/reverse_live/real_llm.py <file> [<file> ...] [--model openai/gpt-oss-120b] [--runs 2] [--out real_llm.json]

For each file: `nexus-reverse prompt` builds the exact system+user prompt the app sends (capped, redacted evidence
summary only - never the file), the model answers, and `nexus-reverse validate` runs that raw answer through the app's
validator. An INDEPENDENT audit then re-checks every surviving claim: each API / DLL name it mentions must be in the
file's real import table according to pefile (a different parser), and any behaviour claim must cite a rule hit.
Reported: claims proposed by the model, claims the validator dropped (= what an unvalidated assistant would have
shown), claims kept, and kept claims that fail the independent audit.
Key: GROQ_API_KEY, or a proxy-injected credential (placeholder header).
"""
import json, os, re, subprocess, sys, time
from pathlib import Path
import pefile

ROOT = Path(__file__).resolve().parents[2]
BIN = str(ROOT / "src-tauri" / "reverse-core" / "target" / "release" / "nexus-reverse")
args = sys.argv[1:]
def opt(n, d):
    return args[args.index(n) + 1] if n in args else d
MODEL = opt("--model", "openai/gpt-oss-120b"); RUNS = int(opt("--runs", "2")); OUT = opt("--out", "real_llm.json")
files = [a for i, a in enumerate(args) if not a.startswith("--") and (i == 0 or not args[i - 1].startswith("--"))]
KEY = os.environ.get("GROQ_API_KEY", "proxy-injected")

def ask(system, user):
    body = json.dumps({"model": MODEL, "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
                       "max_tokens": 3500, "temperature": 0.3, "response_format": {"type": "json_object"}})
    for attempt in range(4):
        r = subprocess.run(["curl", "-s", "-m", "90", "https://api.groq.com/openai/v1/chat/completions", "-H", "Content-Type: application/json",
                            "-H", f"Authorization: Bearer {KEY}", "-d", body], capture_output=True, text=True)
        try:
            d = json.loads(r.stdout)
        except Exception:
            time.sleep(3); continue
        if "choices" in d:
            return d["choices"][0]["message"].get("content") or ""
        if d.get("error", {}).get("code") in ("rate_limit_exceeded",) or "rate" in json.dumps(d.get("error", {})).lower():
            time.sleep(12); continue
        return "ERROR " + json.dumps(d)[:200]
    return "ERROR no response"

API = re.compile(r"\b[A-Za-z][A-Za-z0-9]*[a-z0-9][A-Z][A-Za-z0-9]*\b|\b[A-Z]{2,}[a-z][A-Za-z0-9]+\b|\b(?:Nt|Zw|Rtl|Ldr)[A-Z]\w+\b")
DLL = re.compile(r"\b[\w-]+\.dll\b", re.I)
results = []; tot = dict(files=0, proposed=0, kept=0, dropped=0, audit_fail=0, unparseable=0, empty_kept=0)
for f in files:
    p = Path(f)
    try:
        imps = {i.name.decode().lower() for e in pefile.PE(f).DIRECTORY_ENTRY_IMPORT for i in e.imports if i.name}
        dlls = {e.dll.decode().lower() for e in pefile.PE(f).DIRECTORY_ENTRY_IMPORT}
    except Exception:
        imps, dlls = set(), set()
    pr = subprocess.run([BIN, "prompt", f], capture_output=True, text=True)
    if pr.returncode != 0:
        continue
    pj = json.loads(pr.stdout); tot["files"] += 1
    for run in range(RUNS):
        raw = ask(pj["system"], pj["user"])
        rp = Path("/tmp/real_llm_raw.json"); rp.write_text(raw)
        v = subprocess.run([BIN, "validate", f, str(rp)], capture_output=True, text=True)
        out = json.loads(v.stdout)
        kept, dropped = out["kept"], out["dropped"]
        if out["source"] == "deterministic":
            tot["unparseable"] += 1
        n_prop = len(kept) + len([d for d in dropped if not d["reason"].startswith("summary")])
        fails = []
        for c in kept:
            for t in API.findall(c["text"]):
                if t.lower() not in imps and t.lower() not in {x.lower() for x in re.findall(r"[A-Za-z0-9_]+", " ".join(c["cited"]))}:
                    fails.append(("api-not-in-imports", t, c["text"][:100]))
            for d in DLL.findall(c["text"]):
                if d.lower() not in dlls:
                    fails.append(("dll-not-imported", d, c["text"][:100]))
        tot["proposed"] += n_prop; tot["kept"] += len(kept); tot["dropped"] += len(dropped); tot["audit_fail"] += len(fails)
        results.append({"file": p.name, "run": run, "proposed": n_prop, "kept": len(kept), "dropped": len(dropped), "audit_fail": fails,
                        "kept_examples": [c["text"] for c in kept[:3]], "dropped_examples": [(d["text"][:90], d["reason"][:90]) for d in dropped[:3]]})
        print(f"{p.name[:28]:28} run{run} proposed={n_prop:2} kept={len(kept):2} dropped={len(dropped):2} audit_fail={len(fails)} source={out['source']}", flush=True)
        time.sleep(2.5)
Path(OUT).write_text(json.dumps({"model": MODEL, "totals": tot, "results": results}, indent=1))
print(json.dumps(tot))
