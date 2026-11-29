# Speaker probe on wake-phrase clips, 2026-11-22

Tool: `D:\NEXUS-Training\scripts\speaker_phrase_probe.py` (server only, reuses `scripts/speaker_model_compare.py`; same max-cosine rule as the app). Model: WeSpeaker ResNet34 VoxCeleb (the model now wired into Voice Lock in `speaker_embed.rs`). Audio stays on the server; this note holds scores only.

Data: owner wake-phrase clips from six older sessions (442 clips) and Session A (2026-11-21, 362 clips, new mic). Enrol 5 clips from one session, test the owner's clips from other sessions. Impostors: 2,000 real people (Speech Commands, one-second words) and 4,400 synthetic voices (Piper, saying the wake phrases).

| Enrolled on | Owner tested on | Impostors | EER | Owner rejected at 1% false accepts |
|---|---|---|---:|---:|
| older sessions (6 runs) | Session A | real people | 1.9-6.0% | 7.7-56.9% |
| older sessions (6 runs) | Session A | synthetic voices, same phrase | 19.5-49.1% | 58.6-100% |
| Session A | older sessions | real people | 1.1% | 1.1% |
| Session A | older sessions | synthetic voices, same phrase | 11.6% | 47.5% |

Findings:
1. Against strangers saying other words it works (EER 1-6%), but that is the easy test: different words are easy to tell apart.
2. Against voices saying the **same phrase** it does not: EER 12-49%. Synthetic voices are not real people, so this is pessimistic, but a text-matched impostor is the realistic hard case for a wake phrase.
3. Results depend heavily on the enrolment session. Enrolling in one room or mic and testing in another loses a lot (owner rejected 8-57% at 1% false accepts). Enrol across rooms and mics.
4. Conclusion: voice alone on one-to-two-second clips must not gate admin access. It is one factor, combined with face (AND), and it needs longer utterances and multi-session enrolment. Real text-matched human impostors have not been measured; the owner records only their own voice.
