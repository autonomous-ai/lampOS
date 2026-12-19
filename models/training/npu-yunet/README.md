# YuNet for the lamp's NPU (#8964)

This folder converts the eyes' face detector to the network binary that
pai-npu's `faces` op runs. The detector is YuNet,
`face_detection_yunet_2023mar.onnx` (232,589 bytes, SHA-256 `8f2383e4…52fa4`,
MIT). The target is the A733's NPU, a VeriSilicon VIP9000 Nano that ACUITY
names `VIP9000NANODI_PID0X1000003B`.

The binary takes the eyes' fixed input: 320×256, B, G, R. Before the binary
leaves the build machine, the recipe checks it against the float model.

Nothing here runs on a lamp or ships in the image, and nothing in `os/crates/`
depends on it. The Python makes no network call and holds no credential, and
no picture is kept in the repository. That is the training exception in
`docs/joining.md`. The scripts run on an x86-64 Linux host, not the office
Mac, because ACUITY runs only on x86-64 Linux. Two shell steps download from
the network: the toolkit itself, and the Python packages.

## What it makes

| File | Bytes | SHA-256 |
|---|---:|---|
| `yunet_2023mar_320x256_int16.nb`, pinned by `pai_npu::faces` | 208,480 | `b51681db39c65ca83d9ca0539713b66292011e8bac146affe692ed5610cae291` |
| `yunet_2023mar_320x256_uint8.nb`, the 8-bit control (not used) | 134,536 | `537e65ceaba485fbe030bef16324c82d2ebdee686ad8a343238a287033b32fb3` |
| `yunet_2023mar_320x256_cut.onnx`, the float graph converted | 230,644 | `a2eb38808c63e9ec2795097426402d4927cb0bde9415a95b130574da91ba0507` |

Next to each `.nb` the recipe writes:
- its `nbg_meta.json` and ACUITY `.quantize` table;
- `<name>.tensors.json`: each tensor's shape, dtype, bytes, fixed-point `fl` or
  affine scale and zero point, calibrated range and layout.

It also writes `check_report.md` and `check_report.json`. None of these files
is committed: the model is placed on a lamp by hand (`docs/npu.md`, "faces").

**The input.** One u8 tensor `[1, 3, 256, 320]` with planes B, G, R and values
0..255 as they are, which is the eyes' `Picture.planes` as bytes. The int16
model gets its u8 input from a pass-through pre-process node. ACUITY's
`add_preproc_node` with `IMAGE_RGB888_PLANAR`, `reverse_channel: false`,
mean 0 and scale 1 keeps the planes in the order given. Without that node,
the int16 network's input would be int16 with fl 7, which `vip.rs` refuses.

**The outputs.** Twelve, in YuNet's order: cls, obj, bbox and kps at strides
8, 16 and 32. Each is `[1, C, H, W]`, with C = 1, 1, 4 and 10. In the int16
model all twelve are int16 dynamic fixed point, `q / 2^fl`:

| Outputs | fl |
|---|---|
| cls, obj | 15 |
| bbox at strides 8, 16, 32 | 13, 14, 13 |
| kps at strides 8, 16, 32 | 12, 14, 12 |

## The cut (`cut_yunet.py`)

- **Fixed input.** The input is fixed at `[1, 3, 256, 320]`.
- **No output reshaping.** The twelve output Transpose → Reshape chains are
  removed, so the head convolutions come out in NCHW. The eyes reorder them
  on the CPU before `faces::decode`.
- **Sigmoids kept on the NPU.** The six Sigmoids that followed the Reshapes
  are elementwise, so they move onto the convolutions and stay on the NPU. A
  0..1 range quantises far better than logits.
- **What is left:** Conv 53, Relu 15, Sigmoid 6, MaxPool 4, Resize 2 (nearest,
  ×2) and Add 2.
- **Check.** Reordered on the CPU, the cut graph's outputs equal the
  original's at 320×256, with a largest difference of 0.

## Calibration and check pictures (`make_set.py`)

None of these pictures shows a real person:
- **Faces:** generated ones, from a folder of `s0001.jpg`… (s0001–s0330
  calibrate, s0341–s0410 are held out), shrunk to 512 px.
- **Backgrounds:** public COCO desk pictures with no people, named
  `obj-01`…`obj-45` and `nolook-01`…`nolook-13` as the look set names them.
  Calibration uses 46 of them; the other 12 go with the held-out pictures.

How each picture is made:
- **Face size and count.** A face's box height is 10–35 % of the 256 rows,
  measured with the float model on each source face. A picture has no face
  10 % of the time, one face 80 %, and two faces 10 %.
- **Variation.** Faces go anywhere in the frame. Each picture varies the
  overall brightness (0.35–1.5×), the face's own brightness (0.8–1.2×), the
  white balance (±15 %), noise, sometimes blur, and JPEG quality 55–95.
- **Layout.** The pictures are laid out as `picture.rs` lays them out: a
  320×240 frame with black rows 240–255.
- **Counts.** 300 calibration pictures (seed 20261204) and 60 held-out
  pictures (seed 4120612). The same seeds give the same bytes.

## Run it

On an x86-64 Linux host:

```sh
models/training/npu-yunet/convert_yunet.sh <work dir> face_detection_yunet_2023mar.onnx <faces dir> <backgrounds dir>
```

The host needs no root and no Docker daemon, and touches nothing outside the
work dir. The script hides the GPUs and installs nothing system-wide. Each
stage is skipped when its result is already there, so delete
`<work dir>/work/run` to convert again. The stages, in order:

1. **A contained environment.** `env.sh` points HOME, the caches and
   `UDOCKER_DIR` into the work dir and sets `CUDA_VISIBLE_DEVICES` empty.
   `acu.sh` runs the container with only its work folder and
   `/dev/{null,zero,random,urandom}`.
2. **A venv in the work dir.** udocker 1.3.17, numpy 2.5.5, OpenCV headless
   5.1.0.95, onnx 1.23.2 and onnxruntime 1.32.0.
3. **The toolkit** (`fetch_toolkit.sh`, then `setup_toolkit.sh`):
   - **Source.** Allwinner's `docker_images_v2.0.x.zip`, from the public share
     that Radxa's A733 guide links (`netstorage.allwinnertech.com:5001/sharing/Mh23BhPHq`).
   - **Download.** One stream runs at 20–30 KB/s, so the archive is fetched
     in parallel 8 MiB ranges, each with its own fresh share session.
   - **Hashes.** The archive, 2,903,273,080 bytes, must have SHA-256
     `d876a96a…e87e287`, and the inner zip `c804d08e…`. The 7.88 GB
     docker-save TAR must have `7d150a62…`; it is hashed while it streams
     into `udocker load`.
   - **Container.** The image's layers are removed once the container
     exists. Disk use peaks at about 16 GB (estimated) and is 7.4 GB after.
   - **Image.** `ubuntu-npu:v2.0.10.2`: ACUITY 6.30.22, Vivante IDE 5.11.0,
     NBG generator 0x00010020, Ubuntu 20.04 and Python 3.8.
   - **Runtime.** Where unprivileged user namespaces are blocked (AppArmor),
     udocker's PRoot mode P1 runs the image.
   - **Licence.** Vivante's EULA allows use only. Never copy the archive,
     the image or the toolkit anywhere else.
4. **The cut** (`cut_yunet.py`).
5. **The pictures** (`make_set.py`).
6. **ACUITY import.** `pegasus import onnx`.
7. **Quantise, simulate and export**, three ways:
   - int16 dynamic fixed point, with the pre-process node;
   - uint8 asymmetric affine, which already takes raw bytes (input scale 1.0,
     zero point 0);
   - int8 dynamic fixed point, simulated only.

   All three calibrate with `--algorithm normal` on 300 pictures. Each is
   simulated by `pegasus inference --dtype quantized` on the 60 held-out
   pictures (`acuity_run.py`). Every simulated input is checked equal to the
   picture fed. int16 and uint8 are then exported with
   `export ovxlib --pack-nbg-unify --optimize VIP9000NANODI_PID0X1000003B`.
8. **The `.nb` itself on Vivante's NPU simulator.** The generated
   `_nbg_unify` app runs once per raw input (`nbg_sim.sh`, `nbg_io.py`),
   about 9 s per picture.
9. **Compare** (`compare.py`). Both simulators are compared against the
   float ONNX in onnxruntime, after the same CPU decode (`yunet_common.decode`,
   a port of `faces.rs`).
10. **Collect** the results into `<work dir>/work/run/out`.

## What was checked

Held out: 60 pictures with 60 pasted faces. The float model finds 59 of
them, and nothing else. Faces are matched one to one by IoU, best first, at
0.5 or more:

| Model | Found / missed / extra | IoU mean / min | Landmark drift px mean / max | Score diff max |
|---|---|---|---|---|
| int16, ACUITY simulation | 59 / 0 / 0 | 0.9998 / 0.9996 | 0.002 / 0.006 | 0.0004 |
| int16 `.nb`, NPU simulator | 59 / 0 / 0 | 0.9988 / 0.940 | 0.013 / 1.03 | 0.0004 |
| uint8, ACUITY simulation | 59 / 0 / 0 | 0.973 / 0.925 | 0.53 / 3.9 | 0.017 |
| uint8 `.nb`, NPU simulator | 59 / 0 / 0 | 0.969 / 0.878 | 0.57 / 3.9 | 0.011 |
| int8 dynamic fixed point, ACUITY simulation | 59 / 0 / 0 | 0.946 / 0.858 | 0.71 / 3.1 | 0.014 |

The int16 `.nb`'s one outlier is a tie. Two neighbouring cells both scored
0.91, and NMS kept the other cell's box.

On lamp-6baf (4 Dec, `vpm_run`), 150 frames from a recorded session were
made into input as the eyes make it. They never left that Mac and that lamp.
- **Runtime.** VIPLite took the NBG.
- **int16.** It found all 129 faces the float model found, with no misses
  or extras. Box IoU was 0.9988 mean (0.890 at least), landmark drift 0.020 px
  mean (1.87 px at most), and scores differed by 0.0005 at most. A run took
  1.8 ms p50 and 2.3 ms p95 on the NPU.
- **uint8.** It found all 129 too, with IoU 0.961 and drift 0.56 px mean
  (4.49 px at most), in 0.5 ms.
- **Why int16.** On real frames one landmark output, `kps_16`, reaches 2.05
  against a calibrated 1.47, which clips uint8. That is why int16 is the
  model pinned. If YuNet is converted again, give that output fl 13.

The EVAL is on #8964.

## The face mesh (`mesh`)

The same host and toolkit also convert Face Mesh V2
(`face_mesh_v2.onnx`, the eyes' `--mouth-model`, 4,915,552 bytes, SHA-256
`09d24504…131a`, Apache-2.0). Run `convert_mesh.sh` and then
`convert_mesh_hard.sh`, both after `convert_yunet.sh`, which makes the work
dir, the venv and the container:

```sh
models/training/npu-yunet/convert_mesh.sh <work dir> face_mesh_v2.onnx face_detection_yunet_2023mar.onnx <faces dir> <backgrounds dir>
models/training/npu-yunet/convert_mesh_hard.sh <work dir> face_detection_yunet_2023mar.onnx <faces dir> <backgrounds dir>
```

- **The cut** (`cut_mesh.py`):
  - The batch is fixed at 1.
  - The first op, a Transpose from NHWC to NCHW, is left out, so the input
    is `[1, 3, 256, 256]`. ACUITY's RGB pre-process node needs planes
    behind it, and it makes them from the u8 crop the eyes send interleaved.
  - Only the landmarks head is kept, `[1, 1434, 1, 1]`. The face-presence
    and score heads are dropped; the eyes never read them.
  - What is left: Conv 104, PRelu 69, Add 34, MaxPool 6 and Pad 3.
  - Checked against the original: difference 0.
- **The crops** (`make_mesh_set.py`, `mesh_common.py`) are cut as
  `pai_eyes::mesh::crop` cuts them: turned to the eye line, the box widened
  by a quarter, bilinear, 256 square. The Python port matches the eyes'
  Rust to 1.4e-5. They come from `make_set.py`'s pictures, with faces found
  by the float YuNet.
- **The hard crops** (`make_hard_set.py`) are the conditions a real session
  met that the plain crops lacked:
  - small faces (5–14 % of the rows);
  - dim frames (0.08–0.35 of the light, then sensor noise);
  - faces tilted down 20–45° or turned 30–60° (a perspective warp);
  - partly covered faces;
  - blurred frames.

  171 of them are added to the 304 plain crops.
- **The model.** int16 dynamic fixed point, `--algorithm normal`:
  `face_mesh_v2_256_int16_hard.nb`, 2,087,360 bytes, SHA-256
  `da9102e9a7227314c8308ae71f9275449a3b390713bc5b265d14e3a3ad5c3352`, pinned
  by `pai_npu::faces`.
  - **Input:** u8 `[1, 256, 256, 3]`, the crop × 255, rounded.
  - **Output:** int16 at fl 7.
  - **uint8 (per-tensor):** puts landmarks 21 px off on average, so it is
    not used.
- **Checked** against the float ONNX on each crop's own floats:
  - **The simulator,** on 132 held-out plain crops: landmarks 0.17 px mean
    and 0.42 p95; `mouth_open` within 0.006.
  - **lamp-6baf** (`vpm_run`, 252 crops from a recorded session, made with
    the eyes' own crop code): 4.5 ms p50.
    - **Faces with eyes 12 px or more apart** in the picture: 0.15 px mean,
      0.33 p95, and `mouth_open` within 0.0036.
    - **All faces:** 0.79 px mean and 3.1 p95 (0.98 and 4.2 before the
      hard crops).
- **Why the eyes gate at 12 px.** `emulate_dfp.py` emulates ACUITY's int16
  in onnxruntime from a `.quantize` table. It runs on the Mac, so a person's
  crops never leave it, and it reproduced lamp-6baf's errors to within a few
  percent.
  - **The u8 input** accounts for about two thirds of the error on the
    smaller faces: the float model given the rounded bytes alone is
    0.64 px mean.
  - **The six saturating tensors** account for the rest. The hard crops
    widened four of them.
  - **The CPU's mesh is unstable there too.** For one level of camera
    noise, the float model moves its own landmarks by more than the NPU
    does (p95 5–11 px in the dim and head-down steps).
  - **Neither path can be trusted for those faces, so** the eyes keep faces
    under 12 px on the CPU's mesh.

## The face print (`print`)

SFace (`face_recognition_sface_2021dec.onnx`, the eyes' `--recogniser`,
38,696,353 bytes, SHA-256 `0ba9fbfa…4e79`, Apache-2.0) is converted on the
same host and toolkit, from crops made on the Mac by the eyes' own code.

**The crops.** Run `make_print_sets.sh` on the Mac:

```sh
cargo build --release -p pai-eyes --example align_dump
models/training/npu-yunet/make_print_sets.sh <work dir> <align_dump> face_detection_yunet_2023mar.onnx <faces dir> <backgrounds dir>
```

- **Glasses:** `add_glasses.py` draws frames on each generated face at its
  YuNet eye marks. They vary in shape and colour, some with a tint or a
  glare.
- **Pictures:** `make_set.py` and `make_hard_set.py --face-rows 0.09,0.22`
  make them: dim, tilted, turned, covered, blurred, and small (near the
  eyes' `NEAR_ENOUGH`).
- **Alignment:** `make_print_set.py` finds the faces with the float YuNet.
  `crates/eyes/examples/align_dump.rs` (`Picture::from_rgb` and
  `who::align`) cuts them.
- **The sets:**
  - **calibration:** 748 crops of faces 1–330: plain, plain with glasses,
    hard, and hard with glasses;
  - **held out:** 337 crops of faces 341–410;
  - **kept:** 121 enrolment-like crops of faces 341–410, whose prints stand
    in for kept prints.

**The conversion.** Only these generated crops go to the host, and they are
deleted there afterwards.

```sh
cut_sface.py face_recognition_sface_2021dec.onnx sface_cut_raw.onnx --raw-input
INPUT=i16 convert_sface.sh <work dir> sface_cut_raw.onnx <sets dir>
```

- **The cut** (`cut_sface.py`) folds 28 BatchNormalizations into their Conv
  and Gemm, drops the Dropout, and fixes the batch at 1. It changes the
  output by 2.3e-6 at most.
- **With `--raw-input`**, the model's own `(x − 127.5) / 128` stays inside.
  With no pre-process node, ACUITY leaves the input unquantised, float16:
  the Sub after it is its first int16 layer.
- **The result:** `face_recognition_sface_112_int16_f16in.nb`, 16,334,640
  bytes, SHA-256 `d1697617…5041c`, pinned by `pai_npu::faces`.
- **The u8 control:** without `INPUT=i16` the cut drops the scaling and a
  u8 planar pre-process node does it. That makes the u8-input `.nb`.

**Why the input is half floats.** `who::align` is bilinear. Rounding its
values to bytes alone moves a likeness to kept prints by up to 0.043 on
hard generated crops (0.017 on the recordings), past the 0.02 the bars
allow. With bytes the int16 network adds nothing measurable. Half floats
keep each value to 1/16 at worst.

| | Δ likeness p99 / max | flips on the recordings |
|---|---|---|
| float16 input, generated held out (ACUITY) | 0.0005 / 0.0014 | |
| float16 input, recordings (emulated) | 0.0005 / 0.0019 | 1 |
| float16 input, recordings (lamp-6baf `vpm_run`) | 0.0006 / 0.0011 | 1: 0.0001 from 0.45 |
| u8 input, recordings | 0.0056 / 0.015 | 18 |

**Checked** with the comparison scripts:
- `compare_print.py` (generated crops, against kept prints of each
  generated person);
- `emulate_dfp.py` and `compare_print_lamp.py` (the recordings, on the Mac
  only). The emulator matches ACUITY's simulation to a cosine of 0.99999;
- the `.nb` itself on Vivante's simulator.

The recordings' crops come from `pai-eyes-replay`, with a scratch dump of
each check's aligned face and the CPU's print. `make_print_pack.py` packs
them for the lamp. `run_on_lamp.sh` runs the pack with `vpm_run`, and
`run_print_check.sh` runs it with `pai-npu print-check`, from
`/opt/pai/npu/current/pai-npu` (`/opt/lampOS/bin/lamp-npu` on a lamp not yet
moved to the new names, or `PAI_NPU_BIN`). Both scripts report both NPU
services' status. A pack holds a
person's faces: it goes only to the lamp the frames came from, and it is
removed there after the run.

## The hands (`palm` and `hand`)

MediaPipe's palm detector and hand landmarks (OpenCV Zoo's 2023feb ONNX,
`palm_detection_mediapipe_2023feb.onnx`, 3,905,734 bytes, SHA-256
`78ff51c3…fce7c`, and `handpose_estimation_mediapipe_2023feb.onnx`,
4,099,621 bytes, `db0898ae…6d81c`, both Apache-2.0) are converted on the
same host and toolkit as the mesh, from crops made on the Mac. The record of
what this build pins is `hands/README.md`, with the two `.nb` files' hashes,
sizes and tensors.

**The cuts**, on the Mac (a venv with `onnx` and `onnxruntime`):

```sh
python3 -I models/training/npu-yunet/cut_hands.py palm palm_detection_mediapipe_2023feb.onnx CUTS/palm_cut.onnx
python3 -I models/training/npu-yunet/cut_hands.py hand handpose_estimation_mediapipe_2023feb.onnx CUTS/hand_cut.onnx
```

- **palm:** each FPN step's 1 × 1 Conv moved before its bilinear Resize, or
  the `.nb` drops the PRelu after it; the outputs are the original's.
- **hand:** the world landmarks dropped, and the GlobalAveragePool made a
  depthwise Conv of 1/49 weights, as the NPU's own average is 0.49 % high.

**The inputs** (`SETS`, with `palm/` and `hand/`, each `calib/` and
`heldout/`) are 192 and 224 px u8 crops made on the Mac by the vision
evals' `npu-tools/make_hands_set.py` from HaGRID stills and person-free desk
pictures, seed 20261215 (`hands/README.md`, "Calibration").

**The conversion**, from the Mac, on the x86-64 host where
`convert_yunet.sh` made `~/scholes-npu` (its venv and container), in a work
dir of its own (`~/scholes-npu-hands`):

```sh
models/training/npu-yunet/run_remote_hands.sh <host> SETS CUTS RESULTS push
models/training/npu-yunet/run_remote_hands.sh <host> SETS CUTS RESULTS run     # convert_hands.sh, about 20 min
models/training/npu-yunet/run_remote_hands.sh <host> SETS CUTS RESULTS pull    # after both logs say "done"
models/training/npu-yunet/run_remote_hands.sh <host> SETS CUTS RESULTS clean   # deletes the inputs and their tensors
```

`convert_hands.sh` imports each cut, calibrates int16 dynamic fixed point
with `--algorithm normal` behind a u8 interleaved pre-process node
(`make_inputmeta_hands.py`, `hands_npu_io.py`), simulates in ACUITY
(`acuity_run.py`), exports with `--pack-nbg-unify --optimize
VIP9000NANODI_PID0X1000003B`, and runs the `.nb` on Vivante's simulator
(`nbg_sim.sh`, `nbg_io.py`), as `convert_mesh.sh` does. The comparison with
the float models (`compare_hands.py`) runs on the Mac, in the vision evals.

**The results**, pinned by `pai_npu::faces`:
- `palm_detection_mediapipe_2023feb_192_int16.nb`, 1,751,616 bytes, SHA-256
  `d01a969efdc5e75307bf46f28d976abfb96ee499ada5db7bbb8f4fe7e26b9623`;
- `handpose_estimation_mediapipe_2023feb_224_int16.nb`, 1,858,400 bytes,
  SHA-256 `d98b4db2a61cd36be36a75fce9075d077c09161122d17603e177ccb8a0054da3`.

On 100 held-out inputs each, on Vivante's simulator of the `.nb`: the palm
detector found all 83 palms the float model found, none extra, box IoU
0.9979 mean; the hand landmarks were 0.114 px mean and 0.472 p95 (of 224)
from float's, the fingers' rules the same on 100 of 100 (`check_report.md`,
attached to the pre-release `lampos-rows-10791`). Not yet measured on a lamp
when recorded.

## Intel's gaze (`gaze-adas`, converted, not yet on a lamp)

Intel's `gaze-estimation-adas-0002` from the Open Model Zoo is under Apache-2.0. Intel describes only its
validation set (60 people, internal); that it was trained on Intel's own data is our inference. Its weights
carry no non-commercial terms, so it is the candidate gaze model for "is the person looking at the lamp", in place
of the ETH-XGaze ResNet-18 (#10797's `gaze/`), whose training data is CC BY-NC-SA. Its pinned conversion was
calibrated on generated faces that most likely do (`gaze-adas/README.md`), so under Backend's rule it is not
published to customers' lamps until it is calibrated again on faces the product may use.

How the conversion is set up:
- **No ONNX from Intel.** Intel ships OpenVINO IR only. `gaze_adas_onnx.py` rebuilds that IR as ONNX op for op;
  in OpenVINO the result agrees with the IR within 8.2e-7.
- **Graphs from that ONNX:**
  - `one`: the whole network on one input (below). This is the one to pin.
  - `eyes`: one input, the two 60x60 eye squares side by side. It gives the eye features, and the head angles
    and the three small fully connected layers then run on the CPU (`gaze_adas_tail.npz`).
  - `3in`: the whole network with three inputs. Loading it needs a `vip.rs` that takes three inputs.
- **The scripts:**
  - `make_gaze_adas_sets.py` cuts the eye squares exactly as Intel's gaze demo does, from Face Mesh V2's eye
    corners. It uses generated faces only.
  - `convert_gaze_adas.sh` makes uint8 and int16 builds of each graph.
  - `compare_gaze_adas.py` checks each simulation against the float model.
- **One input for the whole network.** `one` carries the head's angles as bytes in a 121st column. So the whole
  network runs on the NPU from one input, as pai-npu loads models today, with no weight on the CPU.
  `make_gaze_adas_one_set.py` builds its sets from the `eyes` and `head` ones.
- **Converted, 16 Dec.** On the x86-64 host, `one` is int16, 3.3 MB, the one to pin, its gaze within 0.024
  degrees of float at p95. `eyes` was converted too, as uint8 (1.35 MB) and int16 (3.0 MB).
- **What `gaze-adas/` holds:**
  - the conversion's record: `SHA256SUMS`, `SIZES` and the `.nbg_meta.json` files;
  - `README.md`: the licence, the provenance and the hashes, the input and output conventions (checked with
    numbers), the proxy numbers, and what is left to measure (time on the lamp, and real people).

## The expression (`expression`)

HSEmotion's EfficientNet-B0 with eight AffectNet expressions
(`enet_b0_8_best_vgaf.onnx`, 16,039,595 bytes, SHA-256 `fa07e841…c898`,
Apache-2.0 weights trained on AffectNet and VGGFace2; the product owner
approved AffectNet-trained mood models on 15 Dec, as relayed on #10529:
https://github.com/autonomous-ai/physical-ai/issues/10529#issuecomment-7726443908)
is converted on the same host and toolkit, from faces
made on the Mac. The record of what this build pins is
`expression/README.md`, with the `.nb` file's hash, size and tensors.

**The inputs** (`<sets>/expr`: `224/calib/`, `224/heldout/` and
`heldout.tsv`) are RAF-DB faces shrunk to 66 px and enlarged to 224, u8,
made on the Mac by the vision evals' `npu-tools/make_expression_set.py`
(300 calibration faces from RAF-DB's train split, all 3,068 test faces held
out).

**The conversion**, on the x86-64 host where `convert_yunet.sh` made
`~/scholes-npu`, in a work dir of its own beside it (its `env.sh` and
`acu.sh` keep every file inside it), pushed, run and pulled from the Mac by
the vision evals' `npu-tools/run_remote_mc.sh`:

```sh
models/training/npu-yunet/convert_expression.sh <work dir> enet_b0_8_best_vgaf.onnx <sets>/expr
```

(`SIDES`, `"224 112"` by default, as it was run: the 112 conversions were
made and not used; `SIDES=224` makes only the 224 ones.) It cuts the
model (`cut_static.py`: batch 1, the input side fixed, timm's dynamic
padding and the BatchNorms folded), writes the IMAGE_RGB pre-process node
with ImageNet's mean and standard deviation per channel
(`make_inputmeta_rgb.py`), calibrates int16 dynamic fixed point and uint8
asymmetric affine with `--algorithm normal`, simulates every held-out face
in ACUITY (`acuity_run.py`, which takes a per-channel `--input-mean` and
`--input-scale`), exports with `--pack-nbg-unify --optimize
VIP9000NANODI_PID0X1000003B` and the driver's op table (`npu_targets.py`),
runs the first 40 faces as the `.nb` itself on Vivante's simulator
(`nbg_sim.sh`, `nbg_io.py`, `hands_npu_io.py`), compares each with float
(`compare_expression.py`) and describes the tensors (`mc_npu_io.py`).

**The result**, pinned by `pai_npu::faces`:
`hsemotion_enet_b0_224_int16.nb`, 7,387,344 bytes, SHA-256
`d222219c575ecbad4d6b8aeb840194fe1223ddfb7835ab6f9a257a752765e231`. Its top
class is the float model's on 3,060 of 3,068 RAF-DB test faces in ACUITY's
simulation, and on 40 of 40 as the `.nb` on Vivante's simulator; uint8 per
tensor on 702 of 3,068, so it is not used.

## The activity read's encoder (`activity`)

Meta's Perception Encoder Core B16 image tower at 256
(`pe_core_b16_image_256.onnx`, from timm's `vit_pe_core_base_patch16_224.fb`
made at 256 by `export_pe.py`, SHA-256 `ece6ed16…9950`, Apache-2.0) is
converted on the same host and toolkit as the expression model, from
Charades frames made on the Mac. The record of what this build pins is
`pe-b16/README.md`, with the `.nb` file's hash, size and tensors. It
replaced Core S16 at 256, the first pinned (`pe/README.md`, kept as its
record), which read 564 of the 712 items no head trained on where B16
reads 642.

**The inputs** (`<sets>/pe`: `calib/` and `heldout/`, u8 `[256, 256, 3]`,
with `calib.tsv`, `heldout.tsv` and the activity head as `head.json`) are
made on the Mac by the vision evals' `npu-tools/make_pe_set.py`, the same
sets for both: 319 calibration frames of 40 Charades segments and 476 check
frames of 60 others, none of the lamp kit's. The 60 were in the heads'
training, so they check the conversion against float, never the read's
accuracy: that is 642 of 712 items no head trained on (`pe-b16/README.md`).

**The conversion**, on the x86-64 host in the work dir the expression's
used, pushed, run and pulled from the Mac by the vision evals'
`npu-tools/run_remote_mc.sh` (its `pe` model):

```sh
python -I models/training/npu-yunet/export_pe.py vit_pe_core_base_patch16_224.fb 256 pe_core_b16_image_256.onnx
python -I models/training/npu-yunet/cut_static.py pe_core_b16_image_256.onnx pe_b16_cut.onnx 256
python -I models/training/npu-yunet/pe_block0_split.py pe_b16_cut.onnx pe_b16_b0split.onnx <sets>/pe/calib \
  --check-dir <sets>/pe/heldout
ONLY_SIM=1 models/training/npu-yunet/convert_pe.sh <work dir> pe_b16_b0split.onnx <sets>/pe <B16 head.json>
touch <work dir>/work/pe/i16/quantized.done
NOSIM=1 NBSIM=1 models/training/npu-yunet/pe_variant.sh <work dir> i16 dynamic_fixed_point int16
```

The first three run on the Mac: the export, the static cut, then block 0's
attention rewritten for int16 without changing what it computes
(`pe_block0_split.py`: each head's keys less their mean, and the product
and softmax per head; `pe/README.md` says why, first found in S16).
`convert_pe.sh` then cuts, imports, calibrates and simulates as below, and
`pe_variant.sh` exports with the driver's performance model on
(`NN_EXT_SHOW_PERF=1`, summed by `npu_perf.py`) and runs the `.nb` on
Vivante's simulator. `pe_variant.sh` also makes the other variants measured
(`--MLE`, float16, bfloat16, 8-bit, the hybrid with `HYBRID=`, other
calibration sets with `CALIB=`). S16's commands were the same from the cut
on, with `pe_core_s16_image_256.onnx` (timm's
`vit_pe_core_small_patch16_384.fb` made at 256) and S16's head.

It cuts the model (`cut_static.py`), writes the IMAGE_RGB pre-process node
with the model's mean 127.5 and scale 1/127.5 per channel
(`make_inputmeta_rgb.py`), calibrates int16 dynamic fixed point with
`--algorithm normal` (`ALGO=kl_divergence` for the control), simulates the
check frames in ACUITY in chunks (`acuity_run.py`), exports with
`--pack-nbg-unify --optimize VIP9000NANODI_PID0X1000003B` and the driver's
op table (`npu_targets.py`), runs 32 frames as the `.nb` itself on
Vivante's simulator (`nbg_sim.sh`, `nbg_io.py`), and compares each with
float, cosine and the activity head's read (`compare_pe.py`).

**The result**, pinned by `pai_npu::faces`:
`pe_core_b16_image_256_b0split_int16.nb`, 161,861,088 bytes, SHA-256
`657f54a5dd2a28556de72a7eef83768f50f61e2838f899afec14ae808cb6df7d`. Its
embeddings' cosine with float's is 0.9994 at the median and 0.9953 at
worst on the 476 check frames in ACUITY's simulation, and 0.9992 and
0.9941 on 1,557 frames of the activity read's test fold, where its reads
equal float's on 785 of 795 items. All 1,151 operations run on the NPU.

**Before it, S16** (`pe/README.md`): `pe_core_s16_image_256_b0split_int16.nb`,
47,276,976 bytes, SHA-256
`1209c0b1c4b21acad5b621a631b31f459cde16a0d3139b83eb3d836c5b3692c0`, cosine
with float 0.9997 at the median and 0.9991 at worst on the 476 check
frames (the first conversion without the rewrite: 0.977 and 0.920), and
0.9997 and 0.9969 on 3,082 frames of the activity read's wider test set,
where its reads equal float's on 1,543 of 1,558 items (the first
conversion's 1,408). All 1,109 of its operations ran on the NPU.
