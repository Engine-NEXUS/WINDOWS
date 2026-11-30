# Face stack candidates for the Administrator ceremony, 2026-11-22

Downloaded to the server only (`D:\NEXUS-Training\models\face\`), not into the repository and not into the app. Nothing here is wired in. Plan: `docs/features/143-administrator-review-access.md` (revision 2026-11-22).

| Role | File | Bytes | SHA-256 (first 16) | Source | Licence |
|---|---|---:|---|---|---|
| Face detector | `face_detection_yunet_2023mar.onnx` | 232,589 | 8f2383e4dd3cfbb4 | huggingface.co/opencv/face_detection_yunet | MIT (model page) |
| Face recogniser | `face_recognition_sface_2021dec.onnx` | 38,696,353 | 0ba9fbfa01b5270c | huggingface.co/opencv/face_recognition_sface | Apache-2.0 (model page) |
| Liveness, scale 2.7 | `MiniFASNetV2.onnx` | 1,743,581 | b32929adc2d9c34b | github.com/yakhyo/face-anti-spoofing release `weights` (re-export of minivision-ai/Silent-Face-Anti-Spoofing) | repo Apache-2.0; **weights licence not stated separately: unconfirmed** |
| Liveness, scale 4.0 | `MiniFASNetV1SE.onnx` | 1,742,335 | ebab7f90c7833fbc | same | same |

Checks done: both liveness models load in ONNX Runtime (input `[batch,3,80,80]` float32, output `[batch,3]`, class index 1 = real per upstream). Random noise is classified "real" at 99.5-99.8%, so the output is only meaningful on real face crops and must be validated with attack data before any trust.

Not done / open:
- No owner face data exists (the server has no camera); false-accept and false-reject rates are unmeasured. Needs the owner's laptop camera and a public face set for impostors.
- The yakhyo ONNX output has not been compared with the upstream `.pth` on the same crops; preprocessing (BGR, no /255, crop scale 2.7 and 4.0) is taken from its README.
- Upstream states limits: RGB only, camera dependent, full face visible, rotation under 30 degrees; its 97.8% TPR is the authors' own figure on unpublished data.
- Weight licences for SFace (MS-Celeb-derived training data) and MiniFASNet need a final read before shipping; credit in `THIRD_PARTY_NOTICES.md` when and if they are bundled.
- Rust implementation (YuNet decode, 112x112 alignment, MiniFASNet crops) with golden tests against a Python reference is not started.
