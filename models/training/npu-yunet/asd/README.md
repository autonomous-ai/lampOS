# Light-ASD's encoders for the A733's NPU (#9157)

The conversion's record for `lamp-npu`'s `asd_visual` and `asd_audio` ops (docs/npu.md): what
`../convert_asd.sh` wrote for the two models this build pins, so a test can check the pins and fixed
points against it (`os/crates/npu/tests/faces.rs`, `the_pinned_asd_models_are_the_converted_files`).

- `SHA256SUMS` and `SIZES`: the two `.nb` files, as converted (ACUITY 6.30.22, int16 dynamic fixed
  point, target VIP9000NANODI_PID0X1000003B).
- `*.nbg_meta.json`: each network's input and output tensors, their shapes, formats and fixed points
  (visual input fl 13, output fl 10; audio input fl 8, output float16).
- **The weights (9 Dec):** Light-ASD's AVA weights fine-tuned on 14 AMI meetings (56 close-ups; none with the
  held-out meetings' people), cut the way the lamp cuts frames (21 of 25, 1-s windows), the epoch chosen on a
  validation split. On the lamp's replay, at bars picked on validation only, the held-out IS1009a and ES2004a
  read 75.4 and 75.1% of speaking seconds (494 of 655 and 538 of 716) at 2.6 and 2.4% false (67 of 2,535 and 79
  of 3,334 silent seconds; gated by heard lines), against 69.3 and 68.4% (454 of 655 and 490 of 716) at 2.2 and
  1.7% (57 of 2,535 and 56 of 3,334) for the earlier 2-meeting fine-tune at its own bar 0.25 (the vision evals'
  `data/attention-climb-20261208/RESULTS.md`, counted in
  `docs/verification/attention-20261208-10/asd/per-second-counts.txt`). Earlier records:
  the 2-meeting fine-tune 24,700,752 / 529,776 bytes, fl 10 out; the AVA weights 24,627,024 / 521,328, fl 11.
- **These numbers need this fine-tune's own head and bar,** neither of which is in this folder:
  - the head (the GRUs and classifier, run by lamp-eyes on the CPU): `asd_head_f32.bin`, 793,624 bytes, SHA-256
    `20080c028d185a3ffeb83d31c4e9d20ff146a2c34b07637a6f0d1ec3f0065bcd`. The 2-meeting fine-tune's head was
    `72090f9e…`; that head beside these encoders scores wrong with no error;
  - the bar 0.4: a second reads speaking when at least half its 25 frames score over it. It was picked on
    validation only. Bar 0, gated, catches 80.5 and 81.7% of speaking seconds (527 of 655 and 585 of 716), but
    at 4.1 and 4.4% false (105 of 2,535 and 148 of 3,334), in the same file.
  - lamp-eyes pins the head by SHA-256, refusing any other, and reads at 0.4 (`asd::HEAD_SHA256`, `asd::ASD_BAR`,
    #9827).

The ONNX exports, calibration sets and lamp checks are in the vision evals
(`data/attention-climb-20261208/ASD-NPU.md`); calibration used synthetic data only (generated
talkers' crops, macOS voices' MFCCs).
