# Intel's gaze-estimation-adas-0002 for the A733's NPU (converted, not yet on a lamp)

A gaze model whose weights carry no non-commercial terms, for "is the person looking
at the lamp": Intel's `gaze-estimation-adas-0002` from the Open Model Zoo, Apache-2.0. Intel's README
describes only its validation set ("an internal dataset containing images of 60
people"). That it was trained on Intel's own data is our inference: Intel names no
public dataset. It replaces ptgaze's ETH-XGaze ResNet-18 (#10797's
`models/training/npu-yunet/gaze/`), whose ETH-XGaze and MPIIFaceGaze training data
are CC BY-NC-SA (non-commercial).

**Not for customers' lamps yet.** Backend's rule (#8964 c7768224324 and c7819063471):
a model trained, or a conversion calibrated, on data whose terms rule out commercial
use is not published to customers' lamps. The pinned `.nb` was calibrated on generated
faces most likely made by a generator trained on FFHQ (CC BY-NC-SA; "The sets" below).
So it is a measuring tool on the test lamp until it is calibrated again on faces the
product may use; the scripts take the faces as an argument, and nothing else changes.

**Converted (16 Dec 2026)** with ACUITY 6.30.22 on the x86-64 host (`../convert_gaze_adas.sh`, "Run it"): the
`one` and `eyes` graphs, each as int16 and as uint8.
- `SHA256SUMS`, `SIZES` and the `.nbg_meta.json` files are their record.
- The `.nb` files and the tail are not committed. They are kept in the vision evals' `models/gaze-adas/npu/`.
- `3in` did not convert: its quantisation could not read the head-angle samples (below). `one` does what it does
  on one input.
- Nothing has run on a lamp yet.

| `.nb` | Bytes | Against float, 140 held-out generated faces |
|---|---:|---|
| **`gaze_adas_one_60x121_int16.nb`**, the one to pin | 3,290,552 | gaze p50 0.011°, p95 0.024°, max 0.038°; 0 crossed the 15° line |
| `gaze_adas_one_60x121_uint8.nb` | 1,479,544 | gaze p50 0.51°, p95 1.26°, max 2.07°; the angle to the camera p95 0.81°; 2 of 140 crossed |
| `gaze_adas_eyes_60x120_int16.nb` | 2,968,792 | gaze p50 0.011°, p95 0.024°, max 0.037°; 0 crossed |
| `gaze_adas_eyes_60x120_uint8.nb` | 1,351,384 | gaze p50 0.42°, p95 1.14°, max 2.12°; 1 of 140 crossed |

**`one`, the whole network on one input.**
- **Input:** `eyes_head` `[1, 3, 60, 121]`, u8 B, G, R planes.
  - Columns 0-119 hold the two eye squares, as `eyes` has them.
  - Column 120's top row holds the head's yaw, pitch and roll as bytes, one per plane: whole degrees plus 128.
- **Output:** `gaze_vector` `[1, 3, 1, 1]`, int16 dynamic fixed point at fl 14.
- **Why it is the one to use.** Nothing runs on the CPU, and no weight ships beside the `.nb`. pai-npu's `vip.rs`
  loads it as it is, since it takes one input.
- **The cost of whole degrees.** The head angles go in as whole degrees.
  - The float graph fed whole degrees is equal to the full graph fed the same.
  - Against exact angles, on the 140 held-out faces, whole degrees move the gaze p95 0.42°, max 0.57°, and none
    crosses the 15° line.
- **Why int16.** It is about float and 3.3 MB. uint8 is half the size, but its error (about 1.3° at p95) moved 2
  samples in 140 across the line.

**Eye squares at the demo's 1.8.** The eyes cut each square 1.8 times the corners' distance across, as Intel's
demo does. No data of ours chose it, and the pinned `.nb` was calibrated on 1.8 crops.
- **1.6 was measured, and does not ship.** Chosen held out by person on lamp-9e5f's re-record, all 15 folds picked
  it, and with the vote it read 86.4% against 81.6% at 1.8 (run 2).
- **Why it does not ship.** The re-record was frames of MPIIFaceGaze photos (CC BY-NC-SA 4.0), and a setting fitted
  on them is not one a sold lamp may take (Backend's rule, above). The consented sessions may choose it again.
- **The pinned int16 on 1.6 crops,** for that later choice, was checked too (`SCALE=1.6 make_gaze_adas_sets.py`,
  `WORK=` a fresh folder):

| Check, 140 held-out faces | Gaze against float | Crossed the 15° line |
|---|---|---|
| The pinned int16 (1.8 calibration), on 1.6 crops | p50 0.011°, p95 0.023°, max 0.042° | 0 |
| A new int16, 1.6 calibration | p95 0.022° | 0 |
| uint8, 1.6 calibration | p95 1.89° | 3 |

**On lamp-9e5f** (16 Dec). The material was 180 MPIIFaceGaze photos on a display: frames of photos, not people,
1,941 and 1,916 looks in the two runs. It ran with the float ONNX on the Mac, on the lamp's frames, not the `.nb`. Balanced per look:

| Reader | Run 1 | Run 2 |
|---|---|---|
| Intel at 1.8, the 15° line | 81.9% | 81.3% |
| **Intel at 1.8, with the held vote** (#10797's stack) | **83.2%** | **81.6%** |
| Intel at 1.6, the 15° line | not recorded | 83.7% |
| **Intel at 1.6, with the held vote** | not recorded | **86.4%** (per person 67-100%) |
| The stable product's `facing` | 52.3% | 51.7% |

- Per person, Intel at 1.8 runs from 44% to 100%.
- It **FAILS** the goal of 95%.
- The two runs differ by 1.6 points at 1.8 with the vote (83.2% and 81.6%).
- Each run's score lines are its `score.txt` in the pre-release `lampos-rows-11013` ("Sources", below).

**`eyes`** gives the eye features alone, with the rest of the network on the CPU from `gaze_adas_tail.npz`. It is
kept for comparison.

## The model and its licence

- **What it is.** A small VGG-like network, 0.139 GFLOPs and 1.88 M parameters
  (Intel's README). Inputs: the two eye squares and the head's angles. Output: a
  3D gaze vector.
- **Licence.** Apache License 2.0. The model's `model.yml` says
  `license: https://raw.githubusercontent.com/openvinotoolkit/open_model_zoo/master/LICENSE`.
  That file is the Apache License, Version 2.0 (11,357 bytes, SHA-256
  `c71d239d…0ab4`).
- **Training data.** Intel's README says only this: "Two random held out
  individuals from an internal dataset containing images of 60 people with
  different gaze directions". It gives MAE 6.95° (SD 3.58°) on those two
  people. Intel names no public dataset.
- **Source.** Open Model Zoo `models/intel/gaze-estimation-adas-0002`
  (`model.yml`, `README.md`, fetched 16 Dec 2026 from the `master` branch).
  - Intel ships the model only as OpenVINO IR (FP32, FP16, FP16-INT8).
  - Its files come from
    `https://storage.openvinotoolkit.org/repositories/open_model_zoo/2023.0/models_bin/1/gaze-estimation-adas-0002/FP32/`.
  - Both files match `model.yml`'s SHA-384:

| File | Bytes | SHA-256 |
|---|---:|---|
| `gaze-estimation-adas-0002.xml` (FP32 IR) | 68,724 | `4f413ad706a622a8f1411e3eec6f40e4d51f062a6eb76c22498970235195ffa0` |
| `gaze-estimation-adas-0002.bin` (FP32 IR) | 7,529,380 | `4947253671d1984f0c0b03392854b3af022bfca3b3dd055768db4531f031e1d4` |
| `model.yml` | 2,986 | `530b344466db5fd29a51f181250a13c707ed603947e233b49db32aa7f4218d8a` |
| `README.md` (the model's) | 3,159 | `eea58e3d8d4e363521aa975236cc130c0eba46f2d19a89d6c0ef28811cfc1404` |
| `LICENSE` (Open Model Zoo) | 11,357 | `c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4` |

- **No third-party ONNX.** PINTO_model_zoo's `091_gaze-estimation-adas-0002` is a
  215 MB archive of many formats, so it was not used.
  - `../gaze_adas_onnx.py` rebuilds the IR in ONNX itself, op for op, with the
    weights copied bit for bit. The same IR always gives the same bytes.
  - Against the IR in OpenVINO 2025.3 (CPU, f32), on 100 random inputs: largest
    difference 8.2e-7, largest angle 5e-5°.

| ONNX (made by `gaze_adas_onnx.py`) | SHA-256 |
|---|---|
| `gaze-estimation-adas-0002.onnx`, the IR as it is | `aab59d785fbe14e80cd1e717ed4f0b6ab6abbb957c0ccc269e345e6c9008e5f0` |
| `gaze_adas_eyes.onnx`, one input, the eye features | `831a326fd953d78c0fbba3fc2db0da34139a58d02531774c1014bfbcc625e7f9` |
| `gaze_adas_3in.onnx`, the whole network, three inputs | `a559db9d49d327d941aa5df9371ac05990b6772242ba7c6df0bb49a8c518dc86` |
| `gaze_adas_one.onnx`, the whole network, one input (the one pinned) | `a91ae5f66d57c88b18052d5a96e0db86ea87cfd2afbb03ef6ec9af0c5a958254` |
| `gaze_adas_tail.npz`, the CPU tail for `eyes` | `793e4fc5b62336ac0b7991ceacd1b466a4270f600451cb1ef924dbbab0ee5e53` |

## Inputs, outputs and conventions

These were read from the Open Model Zoo C++ gaze demo
(`demos/gaze_estimation_demo/cpp`) and checked with numbers. MPIIFaceGaze was
used to check them and to measure: nothing that ships is fitted on it.

**Inputs**
- **`left_eye_image`, `right_eye_image`:** `[1, 3, 60, 60]`, B, G, R planes,
  0..255 as they are. The network's first Multiply/Add normalises.
  - `left_eye_image` is the eye on the picture's left (the person's right eye;
    Face Mesh 33/133, as the demo's 98-point marks 60/64 give it). Swapping the
    eyes costs 11 points of balanced accuracy on MPIIFaceGaze.
- **`head_pose_angles`:** `[1, 3]` (yaw, pitch, roll), degrees, in the
  convention of head-pose-estimation-adas-0001.
  - **yaw:** the face's forward turned to the picture's right is positive.
  - **pitch:** turned down is positive.
  - **roll:** the eye line turned clockwise on the screen is positive.
  - These are lampface's signs, once lampface's pose is put back in the frame's
    axes (`frame_pose`: lampface fits its R in the mesh crop, turned by
    `crop_roll_deg`).
  - **Checked** on 3,766 MPIIFaceGaze photos against Intel's own
    head-pose-estimation-adas-0001 (run on our face box as the demo pads it):
    r +0.86 / +0.89 / +0.88, slopes +0.76 / +1.32 / +0.89. Our roll against
    MPIIFaceGaze's 2D eye line: r +0.98, slope 1.02.
  - Flipping the yaw sign costs 8.6 points, flipping pitch 2.9.
  - MPIIFaceGaze's own 3D head labels agree weakly with both us and Intel's
    network (r +0.42 and +0.38 in yaw), but with the same signs.

**Output: `gaze_vector`**
- `[1, 3]`, not unit length.
- **Axes:** x is to the picture's right, y is up. **Looking into the camera
  reads (0, 0, −1)**: the camera is at −z.
  - Intel's README words it as "z from the eyes to the camera". The network and
    the demo's `gazeVectorToGazeAngles` (which gives (0°, 0°) for (0, 0, −1))
    say −z.
  - Against MPIIFaceGaze's gaze: atan2(x, −z) has r +0.86 with the gaze's yaw
    to the right, and asin(−y) has r +0.62 with its pitch down.
- **"Looking":** the angle between the unit vector and −z (`to_camera_deg`) is
  15° or less.

**The eye squares** (the demo's `createEyeBoundingBox`, `gaze_estimator.cpp`
with roll alignment on, its default, and `ie_wrapper.cpp`):
1. Round each eye's two corners to whole pixels.
2. Cut a square of side `int(1.8 × |p1 − p2|)` about their rounded midpoint.
3. Turn it by the head's roll about `(side/2, side/2)`: bilinear,
   `BORDER_REPLICATE`.
4. Resize it to 60×60, bicubic.
5. Feed roll 0.
6. Turn the network's unit vector back by the roll:
   `x' = x cos r + y sin r`, `y' = −x sin r + y cos r`.

One change from the demo: where a square leaves the frame, the frame's edge
pixels are repeated (the demo would throw). On the lamp, a face near the top
edge does this: 19 of the probe's 90 faces did.

`gaze_adas_common.py` is that code (the scratch `intel_gaze.py`, word for word):
`IntelGaze(onnx).angles(frame_rgb, lampface.Face(models).read(frame_rgb))`.
The eyes port `frame_pose`, `demo_box` and `demo_eye`, then build `one`'s input
(nothing else: `one` holds the tail).

## The NPU graphs (`../gaze_adas_onnx.py`; `one` above)

**`eyes`, the eye features alone**
- **Input:** one `[1, 3, 60, 120]`: the left and right squares side by side,
  B, G, R planes, bytes through a pass-through pre-process node.
- **Output:** `eye_features [1, 512, 1, 1]`, the IR's tensor "122".
- **The CPU's part:** the head angles and three fully connected layers (fc1
  515→320, fc2 320→80, a folded batch norm, fc3 80→3; 0.19 M MACs) run from
  `gaze_adas_tail.npz`.
- **Ops:** Slice 2, Conv 14, Add 23, Mul 9, Relu 7, Concat 1.
- **One input:** pai-npu's `vip.rs` loads only models with one input ("the
  model has N inputs: one frame is taken") of shape `[1, 3, H, W]` or
  `[1, H, W, 3]`, so this one loads as it is; `one` does too, with nothing on the CPU.
- **Checked:** eyes + tail against the full ONNX, 100 random inputs: 4e-7.

**`3in`, the whole network**
- **Inputs:**
  - `left_eye_image`, `right_eye_image`: each through its own pass-through u8
    planar node;
  - `head_pose_angles` `[1, 3, 1, 1]`: float, no pre-process node, so ACUITY
    picks its type.
- **Output:** `gaze_vector [1, 3, 1, 1]`.
- **What changed from the IR:** the IR's Reshape, Unsqueeze, StridedSlice and
  Squeeze detour around the head angles is cut, so only Conv, Add, Mul, Relu
  and Concat remain. The difference is 0.
- **Before the lamp can use it:** `vip.rs` must take three inputs, and the eyes
  must feed the head port in the type that `nbg_meta.json` names (SFace's
  int16 without a node got float16).

## The sets (`../make_gaze_adas_sets.py`, generated faces only)

- **Faces:** the vision evals' `data/strangers-big`. s0001–s0330 calibrate;
  s0341–s0410 are held out.
- **Their source is not written down anywhere.** What we know:
  - 410 JPEGs, each 1024×1024, saved on 2 Dec 2026 between 19:57 and 20:49.
  - That is the same day and size as `data/strangers`, whose README says thispersondoesnotexist.com: a StyleGAN2
    trained on FFHQ, whose images are CC BY-NC-SA 4.0.
  - So they are most likely from the same generator.
- **What they are used for.** Here they only set the quantisation's ranges and the held-out check. No weight is
  trained on them, but under Backend's rule a conversion calibrated on them is not published to customers'
  lamps (above).
- **Setting:** each face goes in a 1280×960 frame at two sizes (eyes about 80
  and 55 px apart), with its light scaled 0.5–1.15.
- **Reading:** `lampface.Face` reads each face (YuNet on the 320 picture, Face
  Mesh V2, the Kabsch pose). `gaze_adas_common.py` cuts the eyes.
- **Counts:**
  - **calibration:** 659 faces (1 not read), 1,318 three-input samples. Each
    face appears twice: with its own head angles, and with random ones (yaw
    ±45°, pitch ±35°), so `3in`'s head input's range covers a turned head (`one` takes the faces' own angles);
  - **held out:** 140 faces, 280 samples.
- **Float references for the held-out samples:** `float_3in.tsv`,
  `float_eyes.npy`, `float_eyes_head.npy` and, from `../make_gaze_adas_one_set.py`,
  `float_one.tsv`. `../compare_gaze_adas.py` compares a simulation against them.
- **The eye squares' scale:** `SCALE`. The default is Intel's demo's 1.8, as the pinned `.nb`'s calibration;
  `SCALE=1.6` makes the measured variant's sets (above).
- **Size:** about 144 MB. Generated faces only; no picture of a real person.

## Proxy numbers (float, the Mac; MPIIFaceGaze only measures, and nothing that ships is fitted on it)

These numbers come from the scratch `tools/eval_mpii.py`, `analyse_mpii.py`,
`eval_probe.py` and `timing.py`.

**(a) MPIIFaceGaze photos as the lamp frames them** (`frame_of`: 4:3 cut, scale
1.0; lampface found every face)

| Set | Balanced @ 15° | Best line (in-sample) | Median angle, look / away |
|---|---:|---:|---:|
| The run's 180 plan photos (90 look under 8°, 90 away from 22°) | 85.6% | 88.3% @ 15.3° | 9.2° / 21.1° |
| list.tsv's 4,500 at scale 1.0: θ < 8° (1,158) vs ≥ 22° (1,072) | 87.9% | 88.1% @ 14.8° | 8.8° / 21.2° |

- **Gaze error** against MPIIFaceGaze's labels: median 7.1°, mean 8.0°.
  Intel's internal MAE is 6.95°.
- **Per person** (θ < 8° vs ≥ 22°, @ 15°): 77–96%, median 90%.
- **At θ < 10° vs ≥ 20°** (1,800 + 1,800): 82.8%.
  - For context only: ETH-XGaze alone scored 83.1% (#10797's `gaze/README.md`), with
    a different cut and protocol.

**(b) lamp-6baf's own frames** of the look-at-lamp probe (12 photos on a display,
6 look, 6 away; looks mapped as `score_replay.py` maps them, the first 0.75 s
left out; 33 + 33 looks)
- **Per look, this frame, @ 15°:** looking 33/33, away 32/33, **98.5%**
  balanced.
- **Median of the last second:** 100%.
- **Median angle:** looking 7.5°, away 24.8°.
- **A small set.** Without the edge padding above, the same frames gave 84.8%.

**(c) Time per face, float, Apple M1 Max CPU** (onnxruntime 1.19.2, one thread)
- **The network:** 3.7 ms at best, 5.2 ms p50.
- **The eye prep** (pose, two squares, turn, resize): 0.6 ms p50.
- **Total:** 4.0 ms at best, 8.9 ms p50.
- The machine was heavily loaded (load average about 160 on 10 cores), so take
  the best and p10 (4.5 ms total) as the cost.

**Crop sensitivity** (the list set, @ 15°)
- **The square's scale:** 1.6 gives 89.0%, the demo's 1.8 gives 87.9%, 2.0
  gives 84.8%. Not tuned on: the demo's 1.8 ships, and 1.6 is the measured
  variant above.
- **One bilinear warp** straight to 60×60, instead of the demo's cut, turn and
  bicubic: 87.3%.
- **No roll alignment:** 87.1%.

## Run it

**On the Mac**, from the repository's root:

```sh
python -I models/training/npu-yunet/gaze_adas_onnx.py gaze-estimation-adas-0002.xml gaze-estimation-adas-0002.bin <onnx dir>
python -I models/training/npu-yunet/make_gaze_adas_sets.py <strangers-big> <vision evals models/> <dir with lampface.py> <onnx dir> <sets dir>
python -I models/training/npu-yunet/make_gaze_adas_one_set.py <sets dir> <onnx dir>/gaze_adas_one.onnx
```

- The first command reads the FP32 IR, writes the four ONNX graphs (the full one, `one`, `eyes`, `3in`) and the
  tail, and checks them.
- The second writes `<sets dir>/{calib,heldout}`. Its default, 1.8, rebuilds the pinned `.nb`'s sets; `SCALE=1.6`
  makes the measured variant's.
- The third adds the `one` inputs and `heldout/float_one.tsv`.

**On the x86-64 host.** Copy `gaze_adas_one.onnx`, `gaze_adas_eyes.onnx`,
`gaze_adas_3in.onnx`, `gaze_adas_tail.npz` and the sets dir there. Then run, in
the same work dir that `convert_yunet.sh` made:

```sh
models/training/npu-yunet/convert_gaze_adas.sh <work dir> <onnx dir> <sets dir>
```

- **Order:** `one`, `eyes` and then `3in`, each as `u8` and `i16`. To pick, set
  `VARIANTS="one"` and `TYPES="i16"` (the pinned one). Each variant's graph must
  be in the onnx dir; `WORK=` names a fresh work folder.
- **Stages:** each stage is skipped when its result already exists.
  1. Import.
  2. Quantise (`--algorithm normal`, all calibration samples).
  3. Simulate the held-out samples in ACUITY. Each input dump is checked
     against the file it was fed, which catches a port fed the wrong eye.
  4. Compare with the float model (`<variant>_<type>_compare.txt`).
  5. Export with `--pack-nbg-unify --optimize VIP9000NANODI_PID0X1000003B`.
- **Failures:** every variant asked is required. A failed import, quantisation,
  simulation, comparison, export or copy stops that variant (each runs in a
  subshell with errexit on, never in an OR list, where errexit would be
  ignored); the others still run, and the script ends with `FAILED:` and the
  variants, and exits non-zero.
- **Results:** `<work dir>/work/run/$WORK/out/` (`gaze_adas` by default)
  - `gaze_adas_one_60x121_{uint8,int16}.nb`, `gaze_adas_eyes_60x120_{uint8,int16}.nb`, `gaze_adas_3in_{uint8,int16}.nb`
  - the `.nbg_meta.json` and `.quantize` files, the `.nb` files' `SHA256SUMS`, and the tail.
  - This folder's `SHA256SUMS` and `SIZES` also list the tail, hashed by hand.
- **Dry run:** on the Mac, against a stand-in for pegasus, the script's own
  steps ran end to end (port order, dataset lines, dump parsing, compare).
- **The `one` run, 16 Dec, about 2 minutes:** imported, quantised on 659 calibration samples
  (`../make_gaze_adas_one_set.py` builds them from the `eyes` and `head` sets), simulated on 140 held-out samples
  (all 140 input dumps equal to the files fed), compared with the float graph's gaze (`heldout/float_one.tsv`) and
  exported, as int16 and uint8 (the table above).
- **The first run, 16 Dec, ubuntu-4gpu, about 3 minutes:**
  - `eyes` imported, quantised on 659 calibration samples, simulated on 140
    held-out samples (all 140 input dumps equal to the files fed), compared and
    exported, as uint8 and as int16 (the table above).
  - `3in` imported (ports `left_eye_image`, `right_eye_image`,
    `head_pose_angles`, in that order), but its quantisation stopped with
    `cannot reshape array of size 1 into shape (1,3,1,1)` on the head-angle
    port's samples.

## What is still to measure

- **`3in`:** the head-angle samples need a format ACUITY's TEXT dataset
  reads for a `[1, 3, 1, 1]` port. That is only worth doing with a three-input
  `vip.rs`.
- **The `.nb` on the lamp:** time (`vpm_run`), and the error on the lamp's own
  crops.
- **The eyes' side:** a Rust port of the eye squares and `one`'s input (the next
  PR). Three-input support in `vip.rs` only if `3in` is wanted.
- **Real people at the lamp:**
  - every number above is a proxy: photos of the MPIIFaceGaze people, on file or
    on a display (lamp-9e5f's re-records, scored with the float model);
  - glasses, low light and closed eyes. The demo runs an eye-state network and
    skips closed eyes; this port does not.
- **The eye square's scale:** Face Mesh's corners are not Intel's landmark
  model's. The demo's 1.8 ships; 1.6 read better on MPIIFaceGaze material
  (above), and the consented sessions may choose it.
- **A turned head in `one`'s int16:** its calibration used the generated faces'
  own head angles, near frontal, so the head column's range was set by them. A
  head turned well past them (40° or more) may saturate there. Not measured
  yet; a check feeds random angles (yaw ±45°, pitch ±35°) to the `.nb` and its
  float graph.
- **The calibration faces:** calibrated again on faces the product may use,
  before any publish to customers' lamps (above).

## Datasets and licences (for a later clean-up)

Backend's rule (#8964 c7768224324 and c7819063471) decides what reaches customers' lamps: nothing trained, tuned
or calibrated on data whose terms rule out commercial use. Recorded here so the clean-up knows what to replace:

| What | Where it is used | Licence |
|---|---|---|
| Intel's gaze-estimation-adas-0002 (weights) | the model | Apache-2.0 (Open Model Zoo); training data: Intel's internal set, by inference |
| `strangers-big` (generated faces) | calibration and held-out sets: the pinned `.nb`'s calibration, so it stays a test-lamp tool until calibrated again | most likely thispersondoesnotexist.com (StyleGAN2 trained on FFHQ, CC BY-NC-SA 4.0); source not written down (above) |
| MPIIFaceGaze | the proxy numbers, the re-records' photos, and the choice of the 1.6 variant, which does not ship | CC BY-NC-SA 4.0, non-commercial scientific use |

## Sources

Every figure above comes from a file in the pre-release `lampos-rows-11013` (one zip, numbers, logs and scripts
only; local paths redacted). Where a run kept no file of its own (its scratch folder was deleted), its printout was
recovered word for word from the session that ran it, under `recovered/`, each with a header saying so.

| Figures | File in `lampos-rows-11013.zip` |
|---|---|
| The `.nb` table: gaze against float, crossings | `npu/{one,eyes}_{i16,u8}_compare.txt` |
| Bytes, 659 calibration and 140 held-out samples, `3in`'s stop | `npu/convert.redacted.log`, `npu/convert-one.redacted.log` |
| The pinned int16 and the new int16 and uint8 on 1.6 crops | `recovered/s16_recheck_host_logs.txt` |
| 1.6 chosen by all 15 folds, 86.4% against 81.6% | `recovered/scale_held_out_run2.txt` |
| lamp-9e5f runs 1 and 2: every reader's line, per person, `facing`, looks | `rerecord/run-20261216-151432/score.txt`, `rerecord/run-20261216-153037/score.txt` (method `rerecord/score.py`; deletions `kit.redacted.log`) |
| Whole degrees: p95 0.42°, max 0.57° | `sets/heldout/float_3in.tsv` against `float_one.tsv` (recomputed: 0.418°, 0.570°, 0 crossed) |
| The conventions (3,766 photos, r and slopes, sign and eye flips), proxy (a), crop sensitivity | `recovered/analyse_mpii.txt` |
| 82.8% and per person 77–96% | `recovered/mpii_context_per_person.txt` |
| Every MPIIFaceGaze face found | `proxy/eval_mpii.out.txt` |
| Proxy (b): 98.5%, 100%, 7.5° / 24.8°, and 84.8% without the edge padding (90 faces, 71 angles: the 19 at the edge) | `recovered/eval_probe.txt`, `recovered/eval_probe_no_edge_padding.txt`, `proxy/probe-plan.json` |
| Proxy (c): times and load | `recovered/timing.txt`, `recovered/timing_threads.txt` |
| ONNX against the IR (8.2e-7, 5e-5°), eyes + tail (4e-7), the graphs' hashes | `recovered/gaze_adas_onnx_checks.txt`, `recovered/gaze_adas_onnx_checks_one.txt`, `onnx/SHA256SUMS` |
| The sets' counts and size | `sets/make_gaze_adas_sets.out.txt`, `sets/make_gaze_adas_sets_s16.redacted.out.txt` |
| Licence, model card and hashes; the PINTO archive's size | `source/omz/`, `recovered/source_sizes_hashes.txt` |
| The conversion script's failures stop a variant | `checks/errexit-old-new.txt` |
| The scripts behind the proxy numbers | `tools/` |

No saved output holds: MPIIFaceGaze's head labels against Intel's head-pose network (r +0.38 in yaw; ours, +0.42,
is line 8 of `recovered/analyse_mpii.txt`), and the tool versions (ACUITY 6.30.22, onnxruntime 1.19.2, OpenVINO 2025.3),
which come from the hosts' installs.
