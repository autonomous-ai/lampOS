# MoveNet SinglePose Lightning for the A733's NPU (`pose`, #7415, #7972)

The record of the model `pai-npu`'s `pose` runs (docs/npu.md, "Models and heads", `movenet`): an app's `pose`,
and since #10739 the eyes' body in view (`humans/bodies/tracked`, `faces::POSE_OP` on the bus's private call `npu/body`, run by the
service's own `pose` path with the same model). It is not pinned in `os/crates/`: pai-npu takes it from the Store's
`pose/VIP9000NANODI_PID0X1000003B/` folder (`lamp-model.json`, `lamp-model.sig`, `movenet_lightning_i16.nb`), and
the signed manifest names its size and SHA-256 (`os/crates/npu/src/model.rs`).

- **The model:** Google's MoveNet `singlepose-lightning` (https://www.kaggle.com/models/google/movenet), Apache-2.0
  per the Kaggle model API, trained on COCO and Google's own "Active" set (#7415, c7006904218).
- `SHA256SUMS` and `SIZES`: `movenet_lightning_i16.nb`, as the Store serves it, 4,419,928 bytes, SHA-256
  `27b431dd308468997ac88f9b076cae72c24674cd8a78cbf6f995689cb8128298` (#7415, c7029448209; Backend3 checked the
  file it published against both, c7030647279 and c7031501908). The Store's manifest:
  `{"format":1,"kind":"npu-model","id":"movenet-lightning-i16-1","op":"pose","head":"movenet","board":"VIP9000NANODI_PID0X1000003B","file":"movenet_lightning_i16.nb","size":4419928,…,"licence":"Apache-2.0"}`.
- **What the `.nb` is** (docs/npu.md, "Models and heads"): converted for `VIP9000NANODI_PID0X1000003B` with int16
  dynamic fixed point outputs; 192x192 RGB bytes in, fed as they are, interleaved (the converter's `nchw` tag on
  its `[1, 192, 192, 3]` input is a label only); it stops before MoveNet's own decode and gives four maps on a
  48x48 grid, channels last: the person's centre (1), the keypoints' heat (17), their offsets in the cell (34) and
  their distance from the centre (34), at fl 15, 15, 10 and 8. The decode is MoveNet's own, on the CPU
  (`os/crates/npu/src/head.rs`, checked against `os/crates/npu/tests/fixtures/movenet/make.py`'s, within 0.0002 of the
  float model's output on 13 frames).
- **Why int16** (lamp-0c89, 19 Nov, #7415): the per-channel int8 conversion before it was too sensitive: a
  one-level change of one pixel moved a keypoint up to 11.9 px (25 px on the first check, c7008910026), against
  0.5 px for int16. Plain uint8 broke on MobileNetV2's depthwise layers (225 px error). With the int16 model on
  lamp-0c89: the NPU 6.0 ms a run, the whole path p50 14.9 ms, and 6.7 px mean from YOLOv8n-pose on the same
  frames (docs/npu.md, "Measured").

**Not here: the conversion's commands.** The App Only builder converted the model on 19 and 20 Nov and posted the
file, its hash and its checks on #7415; the scripts, calibration frames, ACUITY version, `.quantize` table and
`nbg_meta.json` were not kept in this repository or in the vision evals, and are not reproduced here. A conversion
done again should be recorded in this folder as `../convert_asd.sh` and `../asd/` record Light-ASD's.
