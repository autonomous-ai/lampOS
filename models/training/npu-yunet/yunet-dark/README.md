# The dark detector for the A733's NPU

This is the record of what `../convert_yunet_dark.sh` wrote for the model this build pins. pai-npu answers a lifted
look's `faces` ask with `"model":"dark"` with it (`os/docs/npu.md`, "The dark detector"). A test checks the pin
against this record (`os/crates/npu/tests/faces.rs`, `the_pinned_dark_detector_is_the_converted_file`).

- **The model.** YuNet 2023mar's cut graph with the weights `../../yunet-dark/` trained: the mean of the last four
  checkpoints of a 6,000-step run.
- **`SHA256SUMS` and `SIZES`:**
  - the `.nb`: 209,248 bytes;
  - the cut ONNX it was converted from: 230,644 bytes, the same size as YuNet's cut.
  - The conversion: ACUITY 6.30.22, int16 dynamic fixed point, the u8 planar pass-through input node,
    `--algorithm normal`, target VIP9000NANODI_PID0X1000003B.
- **`yunet_dark_320x256_int16.nbg_meta.json`:**
  - its one input: u8 `[1, 3, 256, 320]`, B, G, R planes;
  - its twelve int16 outputs, with each output's fixed point.
- **Calibration:** 300 lifted dark pictures, made by `make_dark_set.py --calibrate` (seed 20261216). They are DARK
  FACE training images, cut around a face 16 to 110 px tall and lifted as the eyes lift a dark picture.
- **The check:** the first 60 of DARK FACE's held-out desk-framed crops, lifted. That is 94 faces found by the float
  graph. The faces are matched one to one at IoU 0.5 or more after the eyes' decode:

  | Model | Found / missed / extra | IoU mean / min | Landmark drift px mean / p95 / max | Score diff mean / max |
  |---|---|---|---|---|
  | int16, ACUITY simulation | 94 / 0 / 0 | 0.9996 / 0.9991 | 0.006 / 0.015 / 0.041 | 0.0001 / 0.0006 |
  | int16 `.nb`, Vivante's NPU simulator | 94 / 0 / 0 | 0.9996 / 0.9991 | 0.006 / 0.015 / 0.052 | 0.0002 / 0.0005 |

- **Its NPU time.** The driver's performance model sums its per-operation cycle counts at export (`NN_EXT_SHOW_PERF`).
  - The dark detector: 88 operation blocks, 2,698,457 cycles, 2.68 ms at 1008 MHz.
  - YuNet 2023mar's int16 conversion, exported the same way: 2,698,168 cycles.
  - It is the same graph, so the same work. YuNet's measured time on lamp-6baf was 1.8 ms p50 and 2.3 ms p95
    (`vpm_run`, `../README.md`), so the model's estimate runs high.
  - The lamp kit measures the dark detector's ask on the lamp.

The `.nb` itself, its `.quantize` table, the check's JSON and the pictures are not in the repository. The `.nb` and
the table are in the vision evals (`data/dim-detector-20261216/model/`). The pictures were made on the conversion
host and deleted there.
