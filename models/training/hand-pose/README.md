# Training the hand pose net (thumbs-up and index up)

The scripts that made pai-eyes' hand pose net (`models/hand-pose/SOURCE.md`
says what it is, what it learnt from, its licence and the exact commands),
copied from `lamp-vision-evals/tools/gestures`. Python, run on a Mac: none of
it runs on the lamp. Numbers only: the pictures are read, never shown or
kept; landmarks go in, chances come out.

| Script | What it does |
|---|---|
| `hands.py` | The lamp's hand path in float with onnxruntime: MediaPipe's palm detector (192) and hand landmarks (224), OpenCV Zoo's 2023feb ONNX files checked by SHA-256, and MoveNet for the head |
| `static_features.py`, `static_crop.py` | A HaGRID still's hands, in the whole picture and in the square around the head (as pai-eyes looks) |
| `static_more.py` | Every still of the 30k sample not held out (no person of the test or dev rows, or of the gestures kit's played stills) |
| `classifier.py` | `train`: the net (63 → 64 → 32 → 4); `score --lamp`: judged as pai-eyes judges (`lamp_rules.py`), on HaGRID's test stills with a near face and the desk video's held-out half |
| `export_rust.py` | The weights into `os/crates/eyes/src/hands/pose_net/weights.rs` and the test fixture |
| `lamp_rules.py`, `rules.py`, `static_score.py` | pai-eyes' judging (`gestures.rs`) and finger rules (`hands.rs`) in Python, and the truth boxes |
| `rules_fallback.py` | The no-net fallback: the finger rules alone, made strict, on the same held-out sets |
| `jitter_hold.py` | A held thumbs-up or index up with its landmarks jittered: said once? |
| `miss_analysis.py` | Where the test stills' thumbs-ups and index fingers up are lost: no palm, landmarks refused, the net under its bar, the judging; by hand size, leading hand and angle |

Keep `lamp_rules.py` in step with `os/crates/eyes/src/gestures.rs`.
