# Hand Mode: open-source projects and papers to learn from (2026-11-30)

**Method and limits.** Licence, stars and last push were read from the GitHub API on 2026-11-30. Descriptions of projects and papers come from repository descriptions and web-search summaries: **no project code was read or run and no paper was read in full.** Read the source before copying any line, and keep its licence and credit in `THIRD_PARTY_NOTICES.md`. Feeds [plan 198](../../features/198-hand-mode-alignment-production-plan.md).

## Decision

Do not clone a whole project into NEXUS. The hand-mouse projects found are mostly small Python programs; NEXUS already has a Rust engine with safety rules (protected windows, release on every stop path) that a swap would lose. Take **ideas** from papers, and small **permissively licensed parts** only where they answer a measured problem.

## Projects that may be reused (permissive licence)

| Project | Licence | Stars / last push | What to take | Plan phase |
|---|---|---|---|---|
| [google-ai-edge/mediapipe](https://github.com/google-ai-edge/mediapipe) | Apache-2.0 | 37,927 / 2026-11-26 | Already used (0.10.21). Check newer hand models and options before tuning around noise | A0 |
| [takeyamayuki/NonMouse](https://github.com/takeyamayuki/NonMouse) | Apache-2.0 | 203 / 2026-08-27 | Hand resting on the desk: a possible low-fatigue, low-jitter posture to test | A5 |
| [kinivi/hand-gesture-recognition-mediapipe](https://github.com/kinivi/hand-gesture-recognition-mediapipe) | Apache-2.0 | 819 / not read | Small classifier on the 21 landmarks, trainable on our own traces: candidate fix for the tilted-palm confusion | A1 |
| [PINTO0309/hand-gesture-recognition-using-onnx](https://github.com/PINTO0309/hand-gesture-recognition-using-onnx) | Apache-2.0 | 97 / 2026-01-06 | The ONNX form of the same idea (NEXUS already ships an ONNX runtime) | A1 |
| [google/project-gameface](https://github.com/google/project-gameface) | Apache-2.0, **archived** | 631 / 2024-08-30 | Head and face mouse: per-user gesture-size setting and smoothing control; a later head-pointer fallback | later |
| [handtracking-io/yoha](https://github.com/handtracking-io/yoha) | MIT | 2,121 / 2024-03-30 | Web hand tracker, inactive: read only | none |
| [mausely](https://github.com/mahdidigitalx-oss/mausely), [aircursor](https://github.com/FarzamFattahi/aircursor), [HandCursor](https://github.com/Sriniketh-J7/HandCursor), [LyraPointer](https://github.com/xu-yuanhao/LyraPointer) | MIT | 0 to 4 | Very small projects: compare thresholds and click rules only | none |

Star counts and push dates for kinivi are as returned by the API; others as listed.

## Do not copy

| Project | Reason |
|---|---|
| [Gesture-Controlled-Virtual-Mouse](https://github.com/Viral-Doshi/Gesture-Controlled-Virtual-Mouse), [eViacam](https://github.com/cmauri/eviacam) | GPL-3.0 |
| [pinch](https://github.com/reynaldichernando/pinch), [HaGRID](https://github.com/hukenovs/hagrid), [dynamic_gestures](https://github.com/ai-forever/dynamic_gestures), [OneEuroFilter](https://github.com/casiez/OneEuroFilter), [opentrack](https://github.com/opentrack/opentrack) | GitHub detected no licence. Some may carry one in file headers; check before any use. Our One Euro filter was written from the paper |
| [libpointing](https://github.com/INRIA/libpointing) | Licence unclear to the API; treat as not usable until read |

## Papers

| Paper | Finding (from summaries) | Use in NEXUS |
|---|---|---|
| Casiez, Roussel, Vogel, [1€ filter](https://hal.archives-ouvertes.fr/hal-00670496), CHI 2012 | Low-pass filter whose cutoff rises with speed; two settings trade jitter against lag | A2: tune the two settings on recorded traces |
| Frees et al., [PRISM](https://dx.doi.org/10.1145/1229855.1229857), 2007 | Scaled-down movement at low hand speed, direct movement when fast, with recovery of the built-up offset | A2: matches the proposed precision gain; add offset recovery if drift shows |
| Wolf et al., [Heisenberg effect](https://www.uni-ulm.de/fileadmin/website_uni_ulm/iui.inst.100/institut/mitarbeiterbereiche/wolf/HeisenbergCHI20.pdf), CHI 2020 | The act of clicking moves the pointer off target; compensation lowers the error | A3: supports the 150 ms rewind; measure the drift per user |
| Qiu et al., [direct vs score-based selection](https://arxiv.org/abs/2602.01061), 2026 preprint (VR) | Pinch with bare hands is strongly affected; choosing targets by score cut errors from about 22 % to 7.5 % | A3: score nearby controls over the whole pinch instead of "nearest within 36 px" |
| [AutoGain](https://arxiv.org/pdf/1611.08154) | Adapts the speed curve to a user from their movements | after A5: per-user gain calibration |
| [In-air pointing, SFU](https://vvise.iat.sfu.ca/user/data/papers/inairpointing.pdf) | Camera hand pointing stayed below 75 % of mouse throughput | Set expectations: it will not match a mouse |
| Shoemaker and Booth, gain in mid-air pointing, CHI 2011 | Gain changes the movement-time model | A5: hold gain fixed within a trial condition |

The VR and wall-display studies used other trackers and distances than a laptop webcam; their numbers do not transfer, only the methods.

## Changes to plan 198

- **A1:** compare two fixes for the tilted palm on the same traces: stricter rules, or a small landmark classifier trained on the owner's own recordings. Keep the rules unless the classifier is measurably better.
- **A2:** tune the 1€ settings by replay; test PRISM-style offset recovery.
- **A3:** add score-based snapping as a second candidate beside nearest-control snapping.
- **A5:** add two optional variants, dwell click and hand-on-desk posture.
- **A0:** record the traces first. Every choice above depends on them.
