# Light-ASD's encoders for the A733's NPU (#9157)

The conversion's record for `lamp-npu`'s `asd_visual` and `asd_audio` ops (docs/npu.md): what
`../convert_asd.sh` wrote for the two models this build pins, so a test can check the pins and fixed
points against it (`crates/npu/tests/faces.rs`, `the_pinned_asd_models_are_the_converted_files`).

- `SHA256SUMS` and `SIZES`: the two `.nb` files, as converted (ACUITY 6.30.22, int16 dynamic fixed
  point, target VIP9000NANODI_PID0X1000003B).
- `*.nbg_meta.json`: each network's input and output tensors, their shapes, formats and fixed points
  (visual input fl 13, output fl 10; audio input fl 8, output float16).
- **The weights (9 Dec):** Light-ASD's AVA weights fine-tuned on 14 AMI meetings (56 close-ups; none with the
  held-out meetings' people), cut the way the lamp cuts frames (21 of 25, 1-s windows), the epoch chosen on a
  validation split. On the lamp's replay, at bars picked on validation only, the held-out IS1009a and ES2004a
  read 75.4 and 75.1% of speaking seconds at 2.6 and 2.4% false (gated by heard lines), against 69.3 and 68.4% at
  2.2 and 1.7% for the earlier 2-meeting fine-tune (`data/attention-climb-20261208/RESULTS.md`). Earlier records:
  the 2-meeting fine-tune 24,700,752 / 529,776 bytes, fl 10 out; the AVA weights 24,627,024 / 521,328, fl 11.

The ONNX exports, calibration sets and lamp checks are in the vision evals
(`data/attention-climb-20261208/ASD-NPU.md`); calibration used synthetic data only (generated
talkers' crops, macOS voices' MFCCs).
