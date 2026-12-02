# How to write the blind recall set (plan 210, P3 step 3.0)

The recall tests in the repository were written by the same author as the search rules, so their score is an upper bound (the held-out 17/20 in [the baseline note](../../memory-core/07-memory-v2-baseline.md)). Before adding a model to the memory search, the gain must be shown on questions **you** wrote. This file says how.

## What to write

One JSON file, **kept outside the repository** (it holds your real facts; the repository is public). Anywhere is fine, for example `Documents\nexus-recall-set.json`.

```json
{
  "facts": [
    ["employer", "Acme Corp"],
    ["dog_name", "Bruno"]
  ],
  "questions": [
    { "q": "where do I work", "expect": "employer" },
    { "q": "what is the name of my pet", "expect": "dog_name" },
    { "q": "what is the capital of France", "expect": null }
  ]
}
```

(The names above are made up. Use your own.)

| Part | How many | Rules |
|---|---|---|
| `facts` | 30 to 60 | Key and value as NEXUS stores them: open the Command Hub, Memory, Facts Vault and copy the key names, or save new ones by saying "remember that …". Include some near-duplicates (two different phone numbers, two people's names), because real memory has them. |
| `questions` with an answer | about 30 | Written **without looking at the keys or values**, the way you would really ask by voice, in your own words. Mix easy ones with ones that share no word with the fact. `expect` is the key that answers it. |
| `questions` with `"expect": null` | about 10 | Things that are **not** stored, asked the way you would ask them ("what is my passport number" when you never saved one). The search should find nothing for these; this measures false answers. |

Write the questions first, then add the facts. Do not tune the questions after you have seen a score: that makes them no longer blind.

## How it is measured

```powershell
$env:NEXUS_RECALL_SET = "C:\path\to\nexus-recall-set.json"
cargo test --release --lib --features custom-protocol,admin-brain --manifest-path src-tauri/Cargo.toml -- blind_set --ignored --nocapture
```

It prints: how often the right fact is first, in the first three, and in the text sent to the cloud model; how many "nothing stored" questions still found something; and how long building that text takes (a release build, so the time is real). Misses are listed with the question and the key it should have found, on your screen only.

The result goes in the P3 record as numbers; the questions and facts do not.

## Go or no go (plan 210, 3.1)

A model is added only if, on this set, it gives a clear gain over today's search, no new false answers on the "nothing stored" questions, an added query time of at most 15 ms (95th percentile), and no change in idle memory (the model is loaded only when needed and unloaded after).
