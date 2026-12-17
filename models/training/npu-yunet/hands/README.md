# MediaPipe's palm detector and hand landmarks for the A733's NPU (the gestures goal)

The conversion's record for `pai-npu`'s `palm` and `hand` ops (docs/npu.md, "`palm` and `hand`"): what
`../convert_hands.sh` wrote for the two models this build pins (`pai_npu::faces`, `PALM_MODEL_*` and
`HAND_MODEL_*`), so the pins can be checked against it.

- **The models:** OpenCV Zoo's 2023feb ONNX of Google MediaPipe's palm detector and hand landmarks, Apache-2.0:
  `palm_detection_mediapipe_2023feb.onnx` (3,905,734 bytes, SHA-256 `78ff51c3…fce7c`) and
  `handpose_estimation_mediapipe_2023feb.onnx` (4,099,621 bytes, `db0898ae…6d81c`). `../cut_hands.py` refuses any
  other bytes.
- `SHA256SUMS` and `SIZES`: the two `.nb` files, as converted (ACUITY 6.30.22, Vivante IDE 5.11.0, int16 dynamic
  fixed point, target VIP9000NANODI_PID0X1000003B), each with a pass-through pre-process node taking the crop's u8
  bytes, red, green and blue interleaved, dividing by 255 and making the planes.
- `*.nbg_meta.json`: each network's input and output tensors, their shapes, formats and fixed points:
  - **palm** (192): input u8 `[1, 192, 192, 3]`; outputs `regressors` `[1, 2016, 18]` at fl 7 (per anchor: box cx,
    cy, w, h, then 7 keypoints' x, y, in 192-px units, from the anchor) and `scores` `[1, 2016, 1]` at fl 10 (the
    score logits; the sigmoid is on the CPU). The anchors are in the eyes' order: stride 8's 24 × 24 cells × 2,
    then stride 16's 12 × 12 cells × 6.
  - **hand** (224): input u8 `[1, 224, 224, 3]`; outputs `landmarks` `[1, 63]` at fl 7 (21 points' x, y, z, in the
    crop's 224 px), `presence` and `handedness` `[1, 1]` at fl 15 (probabilities, the Sigmoid inside).
- **The cuts** (`../cut_hands.py`, each checked against the original on random inputs). Both leave out the models'
  first op, a Transpose from NHWC to NCHW, so ACUITY's RGB pre-process node has planes behind it. Each needed one
  change for a fault of the NPU's own, exact in float; ACUITY's own simulation was right both times, Vivante's
  simulator of the `.nb` was not:
  - **palm:** each of the two FPN steps' 1 × 1 Conv is moved before its bilinear Resize. Exported as it was, the
    `.nb` dropped the PRelu after that Conv: on Vivante's simulator it found 3 of 83 palms, with 171 extra. The two
    steps commute exactly (a 1 × 1 Conv mixes channels pixel by pixel; bilinear weights sum to 1). Difference from
    the original: 6e-5 at most.
  - **hand:** the world landmarks and their Gemm are dropped, and the 7 × 7 × 672 GlobalAveragePool becomes a
    depthwise 7 × 7 Conv of 1/49 weights. The NPU's own average divides by 49 as 21/1024, 0.49 % too much: every
    landmark × 1.0049, 0.72 px off. Difference from the original: 2.3e-5.
- **Licence, as ruled.** The weights are Google's, Apache-2.0. The PM cleared these two files, by the SHA-256s
  above, for the Store as Apache-2.0 on 15 Dec (#8964 c7734749010) and again on 16 Dec (#8964 c7758865118, item 3:
  "`expression`, `palm`, `hand` are cleared"); they are the two files of the draft release `models-2026-12-15`.
  HaGRID pictures set only the int16 fixed points (below); no weight was trained on them. HaGRID's licence (its
  licensor's reworking of CC BY-SA 4.0) allows commercial use, so the rule that keeps a model off customers' lamps,
  data whose terms rule out commercial use (#8964 c7758865118, item 1; Backend c7768224324), does not hold them.
  #10818's licence question is about its pose net, trained on HaGRID, not these files.
- **Calibration** (`make_hands_set.py` in the vision evals, seed 20261215). The calibration set: HaGRID 384p stills
  of 13 classes, split
  by `user_id` (a quarter of the people held out), none of the gesture test sets' pictures, and person-free desk
  pictures (COCO, as the look set names them). Palm: 300 calibration and 100 held-out inputs (whole picture,
  person's region, close hand, hard: far, dim or blurred, and no hand). Hand: 300 calibration and 100 held-out
  crops, cut from the float palm's detections. Only these 192 and 224 px u8 inputs went to the x86-64 host, and
  they were deleted there afterwards.
- **Checked** on the held-out inputs, the float ONNX given each input's bytes / 255 and the `.nb` the bytes
  (`compare_hands.py` in the vision evals; its report, `check_report.md`, is attached to the pre-release
  `lampos-rows-10791`), on Vivante's simulator of the `.nb`:
  - **palm:** all 83 palms the float model finds at score 0.5, none missed, none extra; box IoU 0.9979 mean
    (0.9907 least); the 7 keypoints 0.019 px mean, 0.047 p95 and 0.156 most (of 192); scores within 0.0084 on
    every anchor.
  - **hand:** landmarks 0.114 px mean, 0.472 p95 and 2.134 most (of 224); presence within 0.011 and handedness
    within 0.019, neither flipping at 0.5; the fingers' rules (`rules.hand_gesture`) the same on 100 of 100 crops.
    The worst landmarks are on the hard, small crops (0.22 px mean).
  - **uint8** was not made: int16 is good enough, and uint8 broke the mesh.
  - **Not yet measured on a lamp** when this was recorded: both NPU faults above were found on Vivante's
    simulator, so the lamp's VIPLite should be checked as lamp-6baf checked YuNet and the mesh.

The ONNX cuts, the `.quantize` tables, each `.nb`'s `tensors.json`, the inputs' scripts (`make_hands_set.py`,
`hands_npu_common.py`, which reproduce the vision evals' `tools/gestures/hands.py`), the comparison
(`compare_hands.py`) and `probe_palm.py`, which found the palm's fault by cutting the graph stage by stage, are in
the vision evals (`models/npu-hands/`, `npu-tools/`).

## From the conversion to a lamp

`convert_hands.sh` leaves each model as `<HN>/work/<label>/out/<label>.nb`, with its `.nbg_meta.json`, `.quantize`
and `.tensors.json`. Then, for each of the two:

1. **Rename** the `.nb` to the name the build pins (`pai_npu::faces::PALM_MODEL_FILE`, `HAND_MODEL_FILE`):
   `palm_detection_mediapipe_2023feb_192_int16.nb` and `handpose_estimation_mediapipe_2023feb_224_int16.nb`, and
   check it against `SHA256SUMS` and `SIZES` here (and so against the pins, which pai-npu checks at every load).
2. **Pack** it for the Store (docs/npu.md, the Store's three files), with the Store's signing key:

       pai-npu pack --key-file KEY --model palm_detection_mediapipe_2023feb_192_int16.nb \
         --id palm-mediapipe-2023feb-192-i16-1 --op palm --head palm-mediapipe --licence Apache-2.0 --out palm/
       pai-npu pack --key-file KEY --model handpose_estimation_mediapipe_2023feb_224_int16.nb \
         --id hand-mediapipe-2023feb-224-i16-1 --op hand --head hand-mediapipe --licence Apache-2.0 --out hand/

   `--board` stays the default, `VIP9000NANODI_PID0X1000003B`. Each folder then holds `lamp-model.json`,
   `lamp-model.sig` and the model.
3. **Upload** each folder to the Store under `npu-models/<op>/VIP9000NANODI_PID0X1000003B/`, beside `pose`'s, with a
   `LICENSE.txt` (Apache-2.0, Google MediaPipe, as OpenCV Zoo releases the ONNX; how it was converted). The Store's
   signing and publishing are its owner's (backend3); the request, with the manifests and licences ready, is
   `lamp-vision-evals/store-publish-hands-npu/REQUEST.md`. Until it is published, pai-npu answers `palm` and `hand`
   asks `unavailable` and the eyes have no hands; a lamp check passes the files by path (`--faces-palm-model`,
   `--faces-hand-model`).
