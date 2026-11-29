"""Tests for scripts/duplex_summary.py (run: python -m pytest scripts/duplex_summary_test.py)."""
import os
import sys

sys.path.insert(0, os.path.dirname(__file__))

import duplex_summary as ds  # noqa: E402

LOG = """\
12:00:01 [BARGE] stop | onset->decision 800ms | heard 9/24 words | session onset 1 stop 1 route 0 resume 0 dropped 0
12:00:05 [BARGE] resume | onset->decision 1200ms | heard 3/10 words | session onset 2 stop 1 route 0 resume 1 dropped 0
12:00:09 [BARGE] dropped | onset->decision 400ms | heard unknown | session onset 3 stop 1 route 0 resume 1 dropped 1
12:00:10 [BARGE] route | onset->decision 1000ms | heard 0/0 words | session onset 4 stop 1 route 1 resume 1 dropped 1
[LAT] stt 300ms | parse 40ms | answer 600ms | tts 400ms | total 1340ms | mem 5ms
[LAT] stt 300ms | parse 40ms | answer 200ms | tts 300ms | total 840ms | streamed
[LAT] stt 300ms | parse 40ms | answer 250ms | tts 300ms | total 890ms | mem 3ms | streamed
unrelated line
"""


def test_counts_outcomes_and_false_cut_rate():
    s = ds.summarise(LOG.splitlines())
    i = s["interruptions"]
    assert (i["attempts"], i["stop"], i["route"], i["resume"], i["dropped"]) == (4, 1, 1, 1, 1)
    assert i["false_cut_rate"] == 0.25
    assert i["onset_to_decision"]["median_ms"] == 900
    # 0/0 words is not counted as a fraction; median of 9/24 and 3/10
    assert i["median_heard_fraction"] == round((9 / 24 + 3 / 10) / 2, 3)


def test_streamed_and_batch_latency_are_kept_apart():
    s = ds.summarise(LOG.splitlines())
    assert s["reply_latency"]["batch"] == {"n": 1, "median_ms": 1340, "p95_ms": 1340}
    assert s["reply_latency"]["streamed"]["n"] == 2
    assert s["reply_latency"]["streamed"]["median_ms"] == 865
    assert s["answer_stage"]["streamed"]["median_ms"] == 225


def test_empty_log_gives_none_not_errors():
    s = ds.summarise([])
    assert s["interruptions"]["false_cut_rate"] is None
    assert s["reply_latency"]["batch"]["median_ms"] is None
    assert "Interruption attempts: 0" in ds.render(s)


def test_percentile_nearest_rank():
    assert ds.percentile([], 0.95) is None
    assert ds.percentile([5], 0.95) == 5
    assert ds.percentile(list(range(1, 101)), 0.95) == 95
