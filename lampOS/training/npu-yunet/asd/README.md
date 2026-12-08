# Light-ASD's encoders for the A733's NPU (#9157)

The conversion's record for `lamp-npu`'s `asd_visual` and `asd_audio` ops (docs/npu.md): what
`../convert_asd.sh` wrote for the two models this build pins, so a test can check the pins and fixed
points against it (`crates/npu/tests/faces.rs`, `the_pinned_asd_models_are_the_converted_files`).

- `SHA256SUMS` and `SIZES`: the two `.nb` files, as converted (ACUITY 6.30.22, int16 dynamic fixed
  point, target VIP9000NANODI_PID0X1000003B).
- `*.nbg_meta.json`: each network's input and output tensors, their shapes, formats and fixed points
  (visual input fl 13, output fl 11; audio input fl 8, output float16).

The ONNX exports, calibration sets and lamp checks are in the vision evals
(`data/attention-climb-20261208/ASD-NPU.md`); calibration used synthetic data only (generated
talkers' crops, macOS voices' MFCCs).
