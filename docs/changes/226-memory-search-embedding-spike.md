# 226 — Memory search with a small embedding model: spike result (2026-12-02)

Plan: [210](../features/210-24x7-agent-execution-plan.md), phase P3, steps 3.0 and 3.1. **Nothing in the app changed.** This adds measuring tools only, and the model is not part of NEXUS.

## What was added
* `memcore/embed_spike.rs` (test-only, ignored by default): runs the model `all-MiniLM-L6-v2`, int8 (Apache-2.0; `onnx/model_quantized.onnx`, 22,972,370 bytes, and `tokenizer.json`, from the Xenova copy on Hugging Face) through `ort` and `tokenizers`, which are already in the app. It compares today's search, the model alone and the two fused by reciprocal rank (k = 60) at several similarity floors, and reports load time, query time and memory.
* `memcore/mod.rs`: a test `blind_set` that scores today's search on a set the **owner** writes; the test sets of the repository are shared with the spike.
* `docs/testing/memory-recall/blind-set-howto.md`: how to write that set (kept outside the repository).
* The two model files were downloaded into a scratch folder outside the repository and **deleted after the runs**; they are not committed.

## Measured (release build, this laptop)
| | |
|---|---|
| Load | 160 to 164 ms; the first run 2 ms |
| One question embedded and compared with 100 facts | median 1.7 ms, 95th percentile 2.1 to 2.2 ms, worst 3.0 ms (gate: 15 ms) |
| Memory of the process (MB) | before 14; model loaded 68 to 69; after 360 embeddings 84 (69 with the memory arena off); after dropping the model 54 to 55 |

Memory is the process's working set. About 40 MB stays after the model is dropped, with or without the arena, so unloading gives back about 15 MB of 55; the rest probably stays in the working set until the system takes it (not checked).

## Quality, on the repository's own sets
These sets were written together with the search rules, so they are **optimistic** and say little about real questions.

| Set | Today | With the model fused (similarity floor 0.30 to 0.35) |
|---|---|---|
| Dev, 40 questions: right fact first | 35 / 40 | 37 / 40 |
| Dev, right fact in the first 3 | 40 / 40 | 39 to 40 / 40 |
| Held-out, 20: first | 13 / 20 | 14 to 15 / 20 |
| Held-out: in the first 3 | 17 / 20 | 18 / 20 |
| 10 questions with no stored answer: something found | 6 / 10 | 6 / 10 (the model alone: 4 / 10) |

Still missed with the model: "who do I report to at work", "where did I grow up", "what do I drink in the morning". The model alone is worse than today's search at hit@1 once a floor is set, so only the fused form is of interest.

## Verdict so far
**No-go on this evidence, not final.** The gain on the optimistic sets is one or two questions, it adds no protection against answering a question nothing is stored for (today's search already wrongly finds something for 6 of 10 such questions), and it costs about 55 to 70 MB while loaded. The speed is fine. The gate needs a clear gain on questions the owner wrote, so the final verdict waits for the owner's blind set (`blind-set-howto.md`). Then the same two commands are run again (the model must be downloaded again, with approval, because it was deleted).

## Worth doing whatever the verdict
Today's search finds something for 6 of 10 questions that have no stored answer. That is a defect of the current rules (probably common words matching), separate from the model, and it would make the cloud request carry unrelated facts.

## Not done
* The owner's blind set does not exist yet.
* A second model (`bge-small-en-v1.5`) was not tried: the Xenova copy carries no licence tag, so it would need its licence checked first.
* Steps 3.2 to 3.4 (vector table, fusion in the app, curator ranking) are not started, by the plan's own gate.
