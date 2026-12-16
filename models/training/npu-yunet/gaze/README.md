# The gaze model for the A733's NPU (#10529)

The conversion's record for `lamp-npu`'s `gaze` op (docs/npu.md, "gaze"): what `../convert_gaze.sh` wrote
for the model this build pins, so a test can check the pin and the output's quantisation against it
(`crates/npu/tests/faces.rs`, `the_pinned_gaze_model_is_the_converted_file`).

- **The model:** ptgaze's ETH-XGaze ResNet-18 (`hysts/ptgaze-eth-xgaze-resnet18` on Hugging Face, MIT; timm's
  `resnet18` with a 2-unit head, trained on ETH-XGaze). ETH-XGaze, its code and its models are CC BY-NC-SA 4.0 (non-commercial). The PM ruled
  on #8964 that it does not ship; the product owner then directed on 16 Dec that licences be set aside for now to
  reach the goals, so it ships, recorded here for a later clean-up. Exported to
  ONNX at opset 13, `[1, 3, 224, 224]` in, `[1, 2]` out (pitch and yaw in radians in the normalised camera),
  float within 3.4e-8 of the PyTorch model.
- `SHA256SUMS` and `SIZES`: the two `.nb` files as converted (ACUITY 6.30.22, target
  VIP9000NANODI_PID0X1000003B), each with a pre-process node taking the 224 square patch's bytes, red, green and
  blue interleaved, and doing ImageNet's mean and standard deviation:
  - `xgaze_resnet18_224_uint8.nb`, **the one pinned**: uint8 asymmetric affine;
  - `xgaze_resnet18_224_int16.nb`, the control: int16 dynamic fixed point.
- `xgaze_resnet18_224_uint8.nbg_meta.json`: its input (`[1, 224, 224, 3]` uint8) and output (`[1, 2]` uint8,
  scale 0.00529 rad, zero point 156: -0.82 to 0.53 rad) tensors.
- **Why uint8.** On lamp-6baf (15 Dec, `vpm_run`, 200 loops), a run takes 2.88 ms p50 (3.49 p95) against
  int16's 8.50 (10.07), beside the faces, mesh, print and Light-ASD already on the NPU, and the file is 7.4 MB
  against 17.6. Against the float model, uint8 was within 0.71 degrees on the lamp's 20 patches (int16 0.11), and
  in ACUITY's simulation of 140 held-out patches within 0.9 degrees at p95 and 6.6 at worst (int16 0.011).
  Adding those errors to MPIIFaceGaze's reads moved the fused reader's balanced score at the desk from 88.3% to
  88.2%.
- **On MPIIFaceGaze** (15 people, each held out in turn, the face's patch cut as `pai_eyes::gaze::patch` cuts it):
  the model alone reads looking under 10 degrees and away from 20 right on 83.1% (balanced) at the desk's
  distance; with the mesh's head and irises (`gaze::Fused`), 87.6%. On lamp-6baf's own frames of those photos
  on a display, fused, 90.3% per look. The vision evals' `data/look-at-lamp-20261215/` holds the scripts and
  numbers.

Calibration used generated faces only (the vision evals' `data/strangers-big`, s0001 to s0330), each set in a
1280x960 frame at two sizes, found by YuNet and normalised as the eyes normalise a face.
