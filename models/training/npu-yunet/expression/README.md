# HSEmotion's expression model for the A733's NPU (`expression`, #1671)

The conversion's record for `pai-npu`'s `expression` op (docs/npu.md, "`expression`"): what
`../convert_expression.sh` wrote for the model this build pins (`pai_npu::faces`, `EXPRESSION_MODEL_FILE`,
`EXPRESSION_MODEL_BYTES`, `EXPRESSION_MODEL_SHA256`), so the pin can be checked against it.

- **The model:** HSEmotion's EfficientNet-B0 with eight AffectNet expressions, `enet_b0_8_best_vgaf.onnx`
  (16,039,595 bytes, SHA-256 `fa07e841…c898`), its output's order anger, contempt, disgust, fear, happiness,
  neutral, sadness, surprise. Weights Apache-2.0, trained on AffectNet and VGGFace2 (research data). The product
  owner's word of 15 Dec 2026, as relayed on #10529 (https://github.com/autonomous-ai/physical-ai/issues/10529#issuecomment-7726443908): "the product owner approved
  AffectNet-trained models for the product today", "only for AffectNet-trained mood models", and "It is not a
  waiver for other research-only data".
- `SHA256SUMS` and `SIZES`: `hsemotion_enet_b0_224_int16.nb`, 7,387,344 bytes, as converted (ACUITY 6.30.22,
  int16 dynamic fixed point, `--algorithm normal`, target VIP9000NANODI_PID0X1000003B, batch 1), with an IMAGE_RGB
  pre-process node taking the face's u8 bytes, red, green and blue interleaved, and doing ImageNet's
  `(v / 255 - mean) / std`. Every one of its 148 ops runs on the NPU (NN 83, SP 64, SH 1, the driver's table;
  none on the CPU).
- `hsemotion_enet_b0_224_int16.nbg_meta.json`: its input (`[1, 224, 224, 3]` uint8) and output (`[1, 8]`, the
  logits, int16 at fl 10) tensors.
- **The cut** (`../cut_static.py`) fixes batch 1 and the 224 input and folds timm's dynamic "same" padding and the
  BatchNorms at onnxruntime's basic level: it differs from the original by 0.
- **Calibration:** 300 RAF-DB train faces, about 43 for each label, each shrunk to 66 px (a face's size in the
  lamp's 320x240 look at the desk) and enlarged to 224, as the vision evals' `tools/mood/small_model.py` makes
  them (`make_expression_set.py` there).
- **Checked** against the float ONNX on the same bytes, all 3,068 RAF-DB test faces (ACUITY's simulation;
  `../compare_expression.py`, the vision evals' `models/npu-expression/check_report.md` and
  `check_compare_224.md`, both attached to the pre-release `lampos-rows-10790`):
  - **the top class** the float model's on 3,060 of 3,068 (99.7%); happy 947 of 1,185 (float 948), sad 381 of
    478 (381), stressed 347 of 396 (347);
  - the logits within 0.10 of float's on 99% of faces (1.2 at most);
  - **the `.nb` itself** on Vivante's simulator, the first 40 faces: the top class the float model's and ACUITY's
    on 40 of 40, its logits within 0.053 of ACUITY's.
- **Not used:**
  - `hsemotion_enet_b0_224_uint8.nb` (3,504,072 bytes, SHA-256 `64ee1145…ee33`): uint8 per tensor matched the
    float model's top class on 702 of 3,068 faces (22.9%); the widest activations span about -219 to +180, and
    the lamp's loader refuses the per-channel quantisation that would fix it.
  - the 112 conversions: the model was trained at 224, and fed 112 the float model itself drops (happy 61%,
    sad 46%).
- **Its time on a lamp:** the vision evals' `models/npu-expression/pack/` (a `run_on_lamp.sh` timing pack of three
  RAF-DB test faces and the float model's logits) ran on lamp-6baf on 15 Dec (`vpm_run`, 200 runs), but its output
  was not kept, so no figure is given here. The kit's lamp check on lamp-9e5f, the test lamp since 16 Dec, measures it.

The calibration and test faces came from RAF-DB (dataset photos, not anyone at a lamp); only their 224 px u8
inputs went to the x86-64 host, and they were deleted there afterwards. The input maker, the pack and the full
tables (`check_compare_224.md`, `check_compare_112.md`) are in the vision evals.
