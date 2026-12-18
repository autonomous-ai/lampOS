# The expression model for the A733's NPU (`expression`, #1671)

The conversion's record for `pai-npu`'s `expression` op (docs/npu.md, "`expression`"): what
`../convert_expression.sh` wrote for the model this build pins (`pai_npu::faces`, `EXPRESSION_MODEL_FILE`,
`EXPRESSION_MODEL_BYTES`, `EXPRESSION_MODEL_SHA256`), so the pin can be checked against it.

- **The model (since 18 Dec 2026):** HSEmotion's EfficientNet-B0 with eight AffectNet expressions (anger, contempt,
  disgust, fear, happiness, neutral, sadness, surprise), its last layer learned again by us on desk-size faces:
  `hsemotion_enet_b0_desk.onnx` (16,039,595 bytes, SHA-256 `4dc7a625…6573`), made by `../../expression-desk/` from
  HSEmotion's `enet_b0_8_best_vgaf.onnx` (16,039,595 bytes, SHA-256 `fa07e841…c898`), which differs from it only in
  `classifier.0.weight` and `classifier.0.bias`. What it was trained on and under which licence:
  `models/expression/SOURCE.md`.
- `SHA256SUMS` and `SIZES`: `hsemotion_enet_b0_desk_224_int16.nb`, 7,387,600 bytes, as converted (ACUITY 6.30.22,
  int16 dynamic fixed point, `--algorithm normal`, target VIP9000NANODI_PID0X1000003B, batch 1;
  `SIDES=224 QS=i16 NAME=hsemotion_enet_b0_desk`), with an IMAGE_RGB pre-process node taking the face's u8 bytes,
  red, green and blue interleaved, and doing ImageNet's `(v / 255 - mean) / std`. Every one of its 148 ops runs on
  the NPU (NN 83, SP 64, SH 1, the driver's table; none on the CPU): the same table as the earlier model's, as the
  graph is the same.
- `hsemotion_enet_b0_desk_224_int16.nbg_meta.json`: its input (`[1, 224, 224, 3]` uint8) and output (`[1, 8]`,
  the logits, int16 at fl 10, as before) tensors.
- **The cut** (`../cut_static.py`) fixes batch 1 and the 224 input and folds timm's dynamic "same" padding and the
  BatchNorms at onnxruntime's basic level: it differs from the ONNX by 0.
- **Calibration:** 300 RAF-DB train faces, about 43 for each label, each shrunk to 66 px and enlarged to 224 (the
  vision evals' `npu-tools/make_expression_set.py`), as for the earlier model.
- **Checked** against the float ONNX on the same bytes (`../compare_expression.py`; the vision evals'
  `data/mood-sad-head-20261218/model/check_compare_224.md`):
  - **the top class** the float model's on 998 of the first 1,000 RAF-DB test faces in ACUITY's simulation
    (99.8%); the logits within 0.145 of float's at p99;
  - **the `.nb` itself** on Vivante's simulator, the first 40 faces: the top class the float model's on 40 of 40,
    its logits within 0.251 of float's at most.
- **Not converted:** the uint8 and 112 variants: the earlier model's (`hsemotion_enet_b0_224_uint8.nb`, 22.9% of top
  classes kept; 112, which the float model itself drops) showed neither can be used.
- **Its time on a lamp:** the graph and op table are the earlier model's, so its NPU time is too; the lamp kit
  (the vision evals' `data/mood-sad-head-20261218/kit/`) compares the seems read's time with each model.

**The earlier model** (15 Dec to 18 Dec): HSEmotion's own `enet_b0_8_best_vgaf.onnx` unchanged,
`hsemotion_enet_b0_224_int16.nb`, 7,387,344 bytes, SHA-256
`d222219c575ecbad4d6b8aeb840194fe1223ddfb7835ab6f9a257a752765e231`, its top class the float model's on 3,060 of
3,068 RAF-DB test faces (the vision evals' `models/npu-expression/check_report.md`, in the pre-release
`lampos-rows-10790`).

The calibration and test faces came from RAF-DB (dataset photos, not anyone at a lamp); only their 224 px u8 inputs
went to the x86-64 host, and they were deleted there afterwards.
