#!/usr/bin/env python3
"""Summarise interruption and reply-latency lines from a NEXUS log (docs/features/195 phase C0).

Reads the `[BARGE]` lines (one per interruption attempt) and `[LAT]` lines (one per spoken reply) that NEXUS
prints, and writes the baseline numbers the plan's targets are checked against:

    python scripts/duplex_summary.py nexus_unified.log
    python scripts/duplex_summary.py nexus_unified.log --json docs/testing/runs/duplex-baseline-YYYYMMDD.json

Nothing is recorded or sent anywhere; it only reads the log you give it. A false cut is an interruption attempt
that ended in `resume` (NEXUS heard something, stopped or ducked, and then carried on).
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from statistics import median

BARGE_RE = re.compile(
    r"\[BARGE\] (?P<outcome>stop|route|resume|dropped) \| onset->decision (?P<ms>\d+)ms \| "
    r"heard (?:(?P<heard>\d+)/(?P<total>\d+) words|unknown)"
)
LAT_TOTAL_RE = re.compile(r"\[LAT\] .*?total (?P<total>\d+)ms(?P<rest>.*)$")
LAT_STAGE_RE = re.compile(r"(?P<label>stt|parse|answer|tts) (?P<ms>\d+)ms")


def percentile(values: list[int], p: float) -> int | None:
    """Nearest-rank percentile; None for an empty list."""
    if not values:
        return None
    ordered = sorted(values)
    rank = max(1, -(-int(p * 100) * len(ordered) // 100))  # ceil(p * n)
    return ordered[min(rank, len(ordered)) - 1]


def summarise(lines: list[str]) -> dict:
    outcomes = {"stop": 0, "route": 0, "resume": 0, "dropped": 0}
    decision_ms: list[int] = []
    heard_fraction: list[float] = []
    lat = {"streamed": [], "batch": []}
    answer_stage = {"streamed": [], "batch": []}

    for line in lines:
        m = BARGE_RE.search(line)
        if m:
            outcomes[m["outcome"]] += 1
            decision_ms.append(int(m["ms"]))
            if m["heard"] is not None and int(m["total"]) > 0:
                heard_fraction.append(int(m["heard"]) / int(m["total"]))
            continue
        m = LAT_TOTAL_RE.search(line)
        if m:
            kind = "streamed" if "streamed" in m["rest"] else "batch"
            lat[kind].append(int(m["total"]))
            stages = {s["label"]: int(s["ms"]) for s in LAT_STAGE_RE.finditer(line)}
            if "answer" in stages:
                answer_stage[kind].append(stages["answer"])

    attempts = sum(outcomes.values())

    def stats(values: list[int]) -> dict:
        return {
            "n": len(values),
            "median_ms": int(median(values)) if values else None,
            "p95_ms": percentile(values, 0.95),
        }

    return {
        "interruptions": {
            "attempts": attempts,
            **outcomes,
            "false_cut_rate": round(outcomes["resume"] / attempts, 3) if attempts else None,
            "onset_to_decision": stats(decision_ms),
            "median_heard_fraction": round(median(heard_fraction), 3) if heard_fraction else None,
        },
        "reply_latency": {kind: stats(values) for kind, values in lat.items()},
        "answer_stage": {kind: stats(values) for kind, values in answer_stage.items()},
    }


def render(summary: dict) -> str:
    i = summary["interruptions"]
    out = [
        f"Interruption attempts: {i['attempts']} (stop {i['stop']}, route {i['route']}, "
        f"resume/false cut {i['resume']}, dropped {i['dropped']})",
        f"False-cut rate: {i['false_cut_rate']}",
        f"Onset -> decision: median {i['onset_to_decision']['median_ms']} ms, p95 {i['onset_to_decision']['p95_ms']} ms",
    ]
    for kind, s in summary["reply_latency"].items():
        out.append(f"Reply latency ({kind}): n={s['n']} median {s['median_ms']} ms, p95 {s['p95_ms']} ms")
    return "\n".join(out)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("log", help="NEXUS log file (console output saved to a file)")
    ap.add_argument("--json", help="also write the summary as JSON to this path")
    args = ap.parse_args(argv)
    with open(args.log, encoding="utf-8", errors="replace") as f:
        summary = summarise(f.readlines())
    print(render(summary))
    if args.json:
        with open(args.json, "w", encoding="utf-8") as f:
            json.dump(summary, f, indent=2)
    return 0


if __name__ == "__main__":
    sys.exit(main())
