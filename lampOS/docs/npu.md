# The NPU service (`lamp-npu`)

The lamp's NPU has one owner: `lamp-npu` (`crates/npu`), the only process that
opens `/dev/vipcore`. Its first op is `pose`; its second, `faces`, runs the
eyes' face detector (YuNet) for lamp-eyes alone, and `mesh` and `print`
beside it their face mesh and face print ("`faces`: the eyes' face
detector", below). SFace and later app models are meant to move onto the same
service, so that two processes never fight over the NPU. Off unless `LAMP_NPU=on`
(switches.md), which the product units set (the first builder's DEFAULT-ON
of 20 Nov). Built for #7415 on the first builder's ruling of 16:48 on
19 Nov 2026 (`pose` first, App Only builds it, one owner of the NPU, `pose` on
the camera grant, the model kept out of the repository) and the owner's
decision on the model's delivery, with the first builder's four rules of 16:55.
App Only, who built it, is off. The vision builder owns the service (#9348, `crates/npu` with `crates/eyes`).

## What it does

- **`pose`.** One JPEG in, one person's 17 COCO keypoints out, each `x`, `y`
  in the picture's own pixels and a `score`, with the person's score, the
  model's id and the time each step took. Asked through lamp-control by a
  computer or an app that holds the `camera` grant (control.md, "Poses").
- **The model is not in the image.** The service fetches the board's model
  from the Store, checks it and keeps it ("When the model is fetched").
- **The NPU is opened when asked.** The model is loaded at the first `pose`
  after the service starts, or after it was let go, and let go after 3
  minutes with no ask (`--idle-s`). A load is about the model's size read
  from the disk and checked again.
- **It eases off with the board's heat.** It reads `board/heat`
  (`lamp_msgs::BoardHeat`, health.md): one client may ask 15 times a second
  at `ok`, 5 at `warm` and once at `hot` (`rate`, with `retry_ms`), and all
  clients together 20, 6 and 2 times (`busy`). At about 20 ms a run the NPU
  stays more than half free, which is the eyes' share when they move here.
- **Never while the lamp is private.** lamp-control refuses `pose` while its
  watch says the lamp is private, and again if it turned private before the
  answer came. The service itself also refuses while the bus's
  `voice/privacy` lease says the microphone is not permitted or the switch is
  muted, or the bus can't be read, and drops an answer if that changed during
  the run.
- **Bounded pictures.** A JPEG is at most 150 KiB (the same bound as
  lamp-control's `pose`) and at most 1280 pixels on a side, the camera's
  largest size (1280x720): a larger one is refused `bad_request` from its
  header, before it is decoded ("jpeg: WxH is too big: at most 1280 pixels
  on each side"). It is decoded and cropped before the NPU's lock is taken,
  so a slow picture never holds the others' runs.
- **A hung NPU restarts the service.** A run (about 3 ms) that takes more
  than 5 s (`RUN_DEADLINE`), or a model's load (under a second) that takes
  more than 30 s (`LOAD_DEADLINE`), has hung: a watchdog thread, looking
  each second, ends the process (status 70) and systemd starts it again
  (`Restart=on-failure`), since a hung run or load holds every ask behind
  it.
- **Nothing is kept of a picture.** The JPEG and the keypoints live only for
  the ask; the journal says the model's loads, fetches and failures, never a
  picture or a pose.

## Ops and answers

The socket is `/run/lampos-npu/npu.sock`, in the unit's own runtime folder
(0700, `lampos`'s): only lamp-control and the lamp's own parts reach it, and an
app only through lamp-control's grant check. One JSON line asked, one
answered (`crates/npu/src/serve.rs`).

- `{"op":"pose","client":"c_…","jpeg":"<base64>"}` →
  `{"ok":true,"pose":{"score","keypoints":[{"x","y","score"}…17]}|null,
  "width","height","model","ms":{"decode","npu","post","total"}}`, or
  `{"ok":false,"code","why","retry_ms"?}`, `code` one of `private`, `rate`,
  `busy`, `preparing`, `unavailable`, `bad_request`.
- Past 8 askers at once, one is answered `busy` (`retry_ms` 100) before its
  line is read, then its line is read and dropped, so it reads the answer
  rather than a closed socket; lamp-control reads that answer even when its
  own write was cut short. An asker has one 5 s deadline for its whole line,
  however slowly its bytes come.
- `{"op":"status"}` → the ops it answers, its board, and for `pose` the
  model's state (`absent`, `preparing`, `ready`, `unavailable` with why),
  whether it is loaded, and the kept model's id, head and licence.

`lamp-npu pose FILE.jpg` and `lamp-npu status` ask a running service from the
lamp's own shell, through the same socket.

## `faces`: the eyes' face detector (#8964, off unless set)

YuNet (2023mar) on the NPU, for lamp-eyes' `LAMP_EYES_NPU` (eyes.md, "YuNet
on the NPU"). `serve` runs it only with `--faces-socket PATH`, in one of two
ways (`faces::Settings`):

- **The product: the socket alone, the models from the Store.** The product
  unit gives `--faces-socket /run/lampos-npu/faces.sock` and no model. Then
  `faces` runs only while `LAMP_EYES_NPU`, read from lamp-npu's own
  environment exactly as the eyes read it, is `shadow` or `on`, and `mesh`
  beside it only with `,mesh` (`shadow,mesh`, `on,mesh`). Its models come from
  the Store as `pose`'s does ("When the model is fetched", below). With the
  switch unset, `off` or anything else (said once), nothing of it runs: no
  second socket, no fetch, no file. The switch is the same line in both
  units, `lamp-npu.service` and `lamp-eyes.service`: `on,mesh,print,asd` in
  both (`on,mesh,print` since #9746, `,asd` since #9157's switch-on; "The
  product unit", below).
- **Development: the models by path.** `--faces-model PATH` (and
  `--faces-mesh-model PATH` for `mesh`) names files copied by hand, for
  example to `/opt/lampOS/npu/models/`; then the flags alone decide, as
  before the Store, whatever the switch. A model without `--faces-socket`, or
  `--faces-mesh-model` without `--faces-model`, is refused at start.

- **A socket of its own.** One frame is 245,760 bytes, which in base64 is
  past `npu.sock`'s line. So `faces` takes raw bytes on its own socket, for
  example `/run/lampos-npu/faces.sock` in the unit's 0700 folder, mode 0600
  (`crates/npu/src/faces.rs`).
- **Only lamp-eyes.** A connection is taken only from
  `lamp-eyes.service` run as the service's own user (`lampos`), as the
  kernel names the connector (`SO_PEERCRED` and its pid's cgroup, as the
  eyes' frame link checks lamp-seen). Any other is closed unanswered and
  counted; the journal says the first and each hundredth.
- **The model, pinned.** The converted model,
  `yunet_2023mar_320x256_int16.nb`, 208,480 bytes, SHA-256
  `b51681db39c65ca83d9ca0539713b66292011e8bac146affe692ed5610cae291`
  (`faces::MODEL_BYTES`, `faces::MODEL_SHA256`). The file is checked against
  both at each load, before VIPLite reads it, whether it came from the Store
  or by path; another file is never loaded, and is tried again after 30 s.
  From the Store, only a manifest naming that size and SHA-256 is fetched
  (below). No crop: the eyes' own picture goes in as it is. The model takes one u8
  input, `[1, 3, 256, 320]`, planes of blue, green and red (OpenCV's order),
  and `crop()` (which writes red, green, blue) never feeds it. A model of
  any other input is refused at its load. How it is made and checked is in
  `training/npu-yunet/README.md`. Like the pose model, it is not in the
  image or the repository: the Store serves it, under `faces/<board>/`, with
  its licence's SPDX id (`MIT`, YuNet's) in its manifest.
- **Its own heat budget,** apart from apps' `pose`: at most one frame each
  100 ms at `ok`, 250 ms at `warm` and 1 s at `hot` (`rate`, with
  `retry_ms`). The eyes look at most four times a second with a face.
- **Never while the lamp is private,** read from the bus as `pose` reads it,
  at the ask and again after the run; a run that ends private is answered
  `private` and its outputs dropped.
- **Bounded.** The socket is served on one thread, one ask at a time, so one
  frame is in flight at most; the net is held during a run, and an ask that
  finds it held is `busy`, never queued. An asker has 500 ms for its line and
  its frame. A run longer than 2 s has hung, and the watchdog ends the
  process as for `pose`. The model is loaded when the service starts and
  kept while it runs, so VIPLite's `vip_init` and `vip_destroy` pair on that
  one thread.

One ask per connection:

- The ask: one line,
  `{"op":"faces","width":320,"height":256,"layout":"bgr_planar","bytes":245760}`,
  then exactly 245,760 bytes: the eyes' `Picture` planes as bytes. With
  `,asd` in the switch the line also says when the eyes' next look is due,
  `"next_ms":N` from the ask (#9157), read only with `LAMP_NPU_LOOKS_FIRST`
  ("Looks first" below), whose answers then also say `"looks_first":true`,
  with `"shares":true` (the eyes take a share: a `faces` answer may say
  `"next_after_ms":N`, the next look no sooner); a lamp-npu without it
  reads past both fields.
- The answer: one line,
  `{"ok":true,"op":"faces","model":"b51681db39c6","ms":{"input","npu"},
  "tensors":[{"dims":[1,C,H,W],"format":"i16","quant":{"dfp":FL}}…12],"bytes":N}`,
  then exactly N bytes: the twelve output tensors one after another,
  little-endian, in YuNet's order (cls, obj, bbox, kps, each at strides 8, 16
  and 32; C is 1, 1, 4 and 10). A `quant` is `{"dfp":FL}` (`q / 2^FL`),
  `{"affine":{"scale","zero"}}` or `null`. Or a refusal, one line
  `{"ok":false,"code","why","retry_ms"?}` and nothing after it, `code` one of
  `private`, `rate`, `busy`, `unavailable`, `bad_request`.
- **Raw tensors, not faces,** so the eyes decode them with `faces::decode`,
  the function their CPU detector's outputs go through. One decode (YuNet's
  prior cells, score 0.6, NMS 0.3, the sanity checks) serves both paths,
  and the service stays a runner that knows nothing of YuNet. The cost is
  53,760 bytes back instead of a few hundred, well under a millisecond on a
  local socket.

Measured on lamp-6baf, 4 Dec, by `vpm_run` with the vision builder's pack of
150 frames from a recorded session (the EVAL is on #8964): VIPLite took the
NBG (made by ACUITY 6.30.22, NBG 0x00010020). It found all 129 faces the
float model found, with no misses or extras, a mean box IoU of 0.9988
(least 0.890), landmark drift of 0.020 px mean (1.87 px largest) and scores
within 0.0005, in 1.8 ms p50 and 2.3 ms p95 on the NPU (2.0 and 2.6 ms wall).
The uint8 conversion was faster (0.5 ms) but drifted 0.56 px mean and 4.49 px
at most, so int16 is the one pinned. `faces` through lamp-npu then ran live on
lamp-6baf the same day, through drop-ins (eyes.md, "YuNet on the NPU"): in
`shadow` it agreed with the CPU on every face (IoU 1.000 mean and least,
landmark drift 0.00 px mean, 0.05 px largest), 7.0 ms p50 against the
CPU's 67 ms; in `on` it answered every look, 39 to 40 each 10 s, with no
fallback.

### `mesh`: the eyes' face mesh on the same socket (#8964, off unless set)

With `,mesh` in `LAMP_EYES_NPU` (the product, its model from the Store's
`mesh/<board>/` folder, licence `Apache-2.0`), or `--faces-mesh-model PATH`
beside `--faces-socket` and `--faces-model` (development), the `faces`
socket also answers `mesh`: Face Mesh V2, the eyes' `--mouth-model`,
converted at its 256x256 input.

- **The model, pinned:** `face_mesh_v2_256_int16_hard.nb`, 2,087,360 bytes,
  SHA-256 `da9102e9a7227314c8308ae71f9275449a3b390713bc5b265d14e3a3ad5c3352`:
  int16 dynamic fixed point, calibrated on 304 plain and 171 hard
  non-personal crops (small, dim, tilted, turned, covered, blurred), cut to
  its landmarks (`training/npu-yunet/README.md`, "The face mesh"). Checked at
  each load as YuNet's is, loaded at start beside it, and kept.
- **Its input:** one u8 tensor `[1, 256, 256, 3]`, the crop as
  `lamp_eyes::mesh::crop` cuts it (the face turned level, its box widened by
  a quarter, red, green and blue interleaved), each value times 255 and
  rounded; a pre-process node inside the `.nb` divides by 255 and makes the
  planes. A model of any other input is refused at its load.
- **The ask and the answer:** one line,
  `{"op":"mesh","width":256,"height":256,"layout":"rgb_interleaved","bytes":196608}`,
  then the crop's bytes; the answer as `faces`' with one tensor,
  `{"dims":[1,1434,1,1],"format":"i16","quant":{"dfp":7}}`: 478 points' x, y
  and z in the crop's pixels, the same 1434 numbers in the same order as the
  CPU's mesh gives them. Without its model (no `,mesh`, or no
  `--faces-mesh-model` by path), `mesh` is refused
  `bad_request` ("not served here").
- **The same rules as `faces`:** only lamp-eyes, the privacy rule before and
  after the run, one thread and one frame in flight, the watchdog. **Its
  own heat budget:** at most one crop each 50 ms at `ok`, 125 ms at `warm`
  and 500 ms at `hot` (the eyes mesh up to three faces a look).
- **Measured** on lamp-6baf, 4 Dec, by `vpm_run` with the vision builder's
  pack of 252 face crops from a recorded session, cut by the eyes' own crop
  code: 4.5 ms p50 a crop on the NPU (the CPU's mesh is about 150 ms a look).
  Against the float model on the same crops, faces with their eyes 12 px or
  more apart in the picture (131): landmarks 0.15 px mean and 0.33 px p95,
  the worst step 0.75 px p95, `mouth_open` within 0.0036 of the CPU's, never
  half the speaking bar (0.0075). Under 12 px, as far as 28 px off on single
  points: there the CPU's own mesh moves as much for one level of camera
  noise, and the eyes keep those faces on the CPU (eyes.md).
- **Live** on lamp-6baf the same day, through drop-ins: in `shadow,mesh`,
  12 faces compared, landmarks 0.43 px mean (4.33 px largest) and
  `mouth_open` within 0.0011; in `on,mesh` with a person at the desk, 200
  faces a minute meshed on the NPU with no fallback, a look 0.08 to 0.15 s
  instead of about 0.2 s, and lamp-eyes from about 70 % of one core to 51 %.

### `print`: the eyes' face print on the same socket (#8964, off unless set)

With `,print` (or `,print=shadow`) in `LAMP_EYES_NPU`, its model from the
Store's `print/` folder as the other two come, or for development with
`--faces-print-model PATH` (beside `--faces-socket` and `--faces-model`;
without them it is refused at start), the `faces` socket also answers
`print`: SFace, the eyes' `--recogniser`, converted at its 112x112 input.
Its Store manifest's head is `sface` (`faces::PRINT_HEAD`).

- **The model, pinned:** `face_recognition_sface_112_int16_f16in.nb`,
  16,334,640 bytes, SHA-256
  `d16976172f70aa009f7c022128d2a3b2aaec094315dba45c595dd8353365041c`:
  int16 dynamic fixed point inside, calibrated on 748 crops of generated
  faces (plain, with glasses, dim, turned, small, blurred), each cut by the
  eyes' own `who::align` (`training/npu-yunet/README.md`, "The face print").
  Checked at each load as YuNet's is (from the Store, also against its
  signature and manifest), loaded at start beside it, and kept.
- **Its input is half floats, not bytes:** one F16 tensor
  `[1, 3, 112, 112]`, the aligned face's red, green and blue planes, 0 to
  255 with their fractions. `who::align` is bilinear, and rounding its values
  to bytes alone moves a likeness to a kept print by up to 0.017 on the
  recordings and 0.043 on hard generated faces, past the 0.02 the identity
  bars allow. Half floats keep every value to 1/16. The model's own
  `(x − 127.5) / 128` is inside. `vip::frame_shape` takes a frame of half
  floats for this alone: an app's model of them is refused at its load.
- **The ask and the answer:** one line,
  `{"op":"print","width":112,"height":112,"layout":"rgb_planar_f32","bytes":150528}`,
  then `who::align`'s 37,632 values as little-endian f32, which the eyes
  clamp to 0..255 first: the bilinear sums overshoot 255 by float error
  (255.00002 in 1,381 of the 2,635 recorded faces). Here each is checked (a
  number, 0 to 255 within `PRINT_SLACK`, 0.5, and clamped; else
  `bad_request`, before any budget is spent) and made the nearest half float
  (`faces::half_frame`), so the eyes never learn the model's input type. The answer is `faces`' with one tensor,
  `{"dims":[1,128],"format":"i16","quant":{"dfp":12}}`: `fc1`, the print
  before it is made of length one, which the eyes do as for the CPU's.
  Without `--faces-print-model`, `print` is refused `bad_request` ("not
  served here").
- **The same rules as `faces`:** only lamp-eyes, the privacy rule before and
  after the run, one thread and one face in flight, the watchdog. **Its own
  heat budget:** at most one print each 250 ms at `ok`, 500 ms at `warm` and
  2 s at `hot` (the eyes print at most about two faces a second).
- **Measured** on lamp-6baf, 5 Dec, by `vpm_run` on all 2,635 recognition
  checks of four recorded sessions (one person, an exam, a live fix, two
  people), each face cut by the eyes' own code (`lamp-eyes-replay`), none
  failed: against the CPU's prints of the same faces, the likeness to each
  person's kept prints within 0.0006 (p99) and 0.0011 at most; the same
  face's two prints' cosine 0.9998 at least; one check on the other side of
  a bar, 0.0001 from #9601's strict 0.45. 6.2 ms a print on the NPU; the
  CPU's print takes 165 ms p50 on the look's thread. `print` through
  lamp-npu ran on lamp-6baf the same day through `print-check` (below): the
  1,254 faces with no overshoot printed as `vpm_run` did (the same face's
  prints' cosine 0.9998 at least, the likeness within 0.0011, no check
  across a bar); the other 1,381 were refused for 255.00002, which this
  build clamps (on the Mac, the same 2,635 faces through `print-check`: 0
  refused at the check).

**Saved faces.** Existing users keep their saved faces, memory and
settings, and nobody re-enrols when the NPU print ships.
- **What `print` touches:** it reads no file and writes none. The eyes
  judge its print against the people file as the product already wrote it,
  through `People::likeness_to` alone. Neither side touches the file, a
  person's id, their memory or a setting.
- **Remembering stays on the CPU** (`npu::print::may_ask`), so every print
  kept from now on is still the CPU's.
- **The test:** `npu::tests::saved_faces_are_read_unchanged_with_print_on_and_no_one_reenrols`
  writes a people file with today's `remember` and checks it with `on,print`.
  The file comes out byte for byte the same, with the same time, and the
  person is still known.
- **The evidence:** lamp-6baf's `print-check` on 5 Dec. PA's prints were
  made on the CPU on 2 Dec. They were checked against the NPU's prints of PA
  from 2, 3 and 4 Dec (1,254 checks):
  - the likeness to each person was within 0.0011 of the CPU's;
  - no check crossed a bar.

  The `vpm_run` leg agrees, on 2,635 checks. Its one flip is 0.0001 from the
  strict 0.45; in `on` the border guard (eyes.md) gives that check to the
  CPU's print.

### `lamp-npu print-check`: the print's lamp check with nobody at the lamp

`lamp-npu print-check --model PATH --crops DIR --out DIR [--library PATH]
[--device PATH]` runs aligned faces kept as files (each `<name>.f32`, 37,632
little-endian f32 values, as the eyes send them) through `print`'s own path
(`lamp_npu::print_check`): the pinned model's check and load, the values
checked and made half floats, the NPU's run and the answer's tensor read
back through its quantisation. All of it but the socket, with no heat
budget. It writes each print as `<name>.print` (128 f32), the times to
`prints.tsv` and a summary (the first print with the load, then p50 and p95
of a print and of the NPU's part) to `summary.txt`. The detector is never
loaded. `training/npu-yunet/run_print_check.sh` runs it over a pack and
removes the pack's faces after; `compare_print_lamp.py` compares the prints
with the CPU's (`check:` source).

### `asd_visual` and `asd_audio`: Light-ASD's encoders on the same socket (#9157, on in the product since its switch-on)

With `,asd` in `LAMP_EYES_NPU` (`on,mesh,print,asd`; the eyes take the same
line), the two models from the Store as the others come, each in its own
op's folder (`asd_visual/<board>/`, `asd_audio/<board>/`; manifests' heads
`light-asd-visual` and `light-asd-audio`), or for development with
`--faces-asd-visual-model PATH --faces-asd-audio-model PATH` (both, beside
`--faces-socket` and `--faces-model`; one alone, or either without them, is
refused at start), the `faces` socket also answers Light-ASD's two encoders.
The eyes ask them once a second of a heard line, the visual one for each of
up to two near faces, and run the model's GRUs and classifier on the CPU
(the contract between lamp-npu, lamp-voice and lamp-eyes:
`data/attention-climb-20261208/ASD-CONTRACT.md` in the vision evals; the
design and its measures beside it, `ASD-NPU.md`). The product's units ask
them from the Store (`,asd` in both); **the Store's `asd_visual/` and
`asd_audio/` must be published before the switch-on is promoted.** Without
them lamp-npu backs off, the eyes' reads fail, and the eyes' SPAN reads as
without it once the reads are lost (eyes.md, `asd::READS_LOST_AFTER_US`).

- **The models, pinned** (converted with ACUITY, int16 dynamic fixed point
  inside; `training/npu-yunet/convert_asd.sh`). Their weights are Light-ASD's AVA
  weights fine-tuned on 14 AMI meetings cut the way the lamp cuts frames
  (9 Dec; `training/npu-yunet/asd/README.md`). On the lamp's replay, at bars
  picked on validation only, the held-out IS1009a and ES2004a read 75.4 and
  75.1% of speaking seconds (494 of 655 and 538 of 716) at 2.6 and 2.4%
  false (67 of 2,535 and 79 of 3,334 silent seconds; gated by heard lines),
  against 69.3 and 68.4% (454 of 655 and 490 of 716) for the earlier
  2-meeting fine-tune, its own bar 0.25 (each counted in
  `docs/verification/attention-20261208-10/asd/per-second-counts.txt`, the
  folder the attention figures' docs fix adds).
  - `asd_visual_conv3d_int16.nb`, 24,684,624 bytes, SHA-256
    `d453045d2591532b3bad26d760b358a0e06f621b090de73c608a5d2470d86f8f`: the
    authors' Conv3d visual encoder, `[1, 1, 25, 112, 112]` in, `[1, 25, 128]`
    out;
  - `asd_audio_int16.nb`, 529,264 bytes, SHA-256
    `3dc7122c5540f4e053031da54fa898cdb9aa14cc889da8018f220fc1becdd846`: the
    audio encoder, `[1, 1, 13, 100]` MFCCs in, `[1, 25, 128]` out.
  - Checked at each load as the others are, loaded at start, kept.
  - **Their numbers need this fine-tune's own head and bar,** which
    lamp-eyes keeps, not this op (#9827, `asd::HEAD_SHA256` and
    `asd::ASD_BAR`):
    - the head, `asd_head_f32.bin`, 793,624 bytes, SHA-256
      `20080c028d185a3ffeb83d31c4e9d20ff146a2c34b07637a6f0d1ec3f0065bcd`.
      The 2-meeting fine-tune's head (`72090f9e…`) beside these encoders
      scores wrong with no error, so lamp-eyes refuses any head but the
      pinned one;
    - the bar 0.4: a second reads speaking with half its frames over it.
      It was picked on validation only; bar 0, gated, catches 80.5 and
      81.7% (527 of 655 and 585 of 716) at 4.1 and 4.4% false (105 of 2,535
      and 148 of 3,334), in the same `per-second-counts.txt`.
- **Their inputs are one int16 tensor each, not a frame** (`engine::Input`
  with `raw`; an app's model of such an input is refused at its load). The
  eyes send f32 values; lamp-npu makes each the model's int16 at its fixed
  point, rounded and clamped to int16's range (`faces::dfp16_frame`), and
  refuses a value that is not a number before any budget is spent:
  - `asd_visual`: `{"op":"asd_visual","frames":25,"width":112,"height":112,"layout":"gray_f32","bytes":1254400}`,
    then 25 grey crops, 112 square, each value already normalised as
    Light-ASD takes it, `(x / 255 - 0.4161) / 0.1688`; fl 13;
  - `asd_audio`: `{"op":"asd_audio","mfcc":13,"frames":100,"layout":"f32","bytes":5200}`,
    then 13 x 100 MFCCs, cepstrum-major; fl 8.
- **The answer is f32, not the raw tensor:** `{"ok":true,"op","model","ms",
  "shape":[25,128],"bytes":12800}`, then 25 x 128 little-endian f32: the
  visual encoder's int16 at its own fixed point (fl 10) and the audio encoder's half floats, each
  read back through its own format here (`faces::f32_answer`).
- **Their own budget, each:** one window each 250 ms, 1 s and 5 s at ok,
  warm and hot (`Config::asd_each`), the visual encoder's holding two runs
  (one for each of up to two faces) and the audio encoder's one; the same
  peer check (`lamp-eyes.service` alone), privacy rule and framing as
  `faces`.
- **Their own thread, and a look never waits behind them.** The NPU runs
  one network at a time: on lamp-6baf a YuNet run asked during the visual
  encoder's waited for it (`vpm_run`, 8 Dec, the probe script asking 200
  YuNet runs alone, then 200 beside 40 visual runs: YuNet alone p95 3.0 ms,
  beside the visual encoder p95 367 ms and max 396 ms). These three have no
  source to check: the probe's output, with the counts it printed, was not
  kept, and they are as #9821's comment of 8 Dec 15:58 quotes them. So:
  - Light-ASD's asks are read, loaded and run on a thread of their own,
    at most three waiting (`faces::ASD_QUEUE`; one more is `busy`), their
    25 MB models checked and loaded there, never on the socket's thread;
  - **a visual ask holds the NPU about 0.3 s** (the audio one about 2 ms).
    Meanwhile a look's ask (`faces`, `mesh`, `print`) is answered `busy` at
    once, with `retry_ms` 50 (`Spec::first`, `faces::ASD_BUSY_RETRY`), and the
    eyes do that look on the CPU, never against their breaker (`busy` is
    not a failure, eyes.md); a Light-ASD ask waits for a look's run, a few
    milliseconds, and at start, or after a look's model failed to load, for
    that look's load too, at most `LOAD_DEADLINE` (30 s): a look takes the
    NPU before its budget and its load, so its `busy` comes before any
    budget is spent;
  - each thread has its own watchdog clock (`Faces::hung`).
- **Looks first, with `LAMP_NPU_LOOKS_FIRST=on`** (#9157; off by default,
  development only; `looks_first.rs`). The eyes' looks go first on the one
  NPU, and Light-ASD's encoders run between them, against when the eyes
  say their next look is due:
  - **the eyes say it:** with `,asd` in `LAMP_EYES_NPU`, each `faces` ask's
    line carries `next_ms`, the next look's due in ms from the ask
    (`faces::NEXT_MS`, `lamp_eyes::npu::NextLook`): at their cadence while
    one face sits still (500 ms), four a second otherwise (250 ms, also
    while they look slower with nobody there). Each `faces` answer says
    `"looks_first":true` (`faces::LOOKS_FIRST`), and while it does the eyes
    never look before the due they said, so a quicker cadence decided after
    a look (a face that moved, a second face, a full look or remember asked)
    begins from the look after; with it off their loop is as without
    `,asd`. Any lamp-npu reads past the field (`check_ask` checks the
    fields it names); eyes that do not say it get exactly what off gives;
  - **an encoder starts only where the due look would wait for it at most
    100 ms** (`LooksFirst::hold`): never while a look's op is under way or
    within 120 ms of its answer (`burst`: its next op may follow, a `mesh`
    after the decode and crop, the check's `print` after the CPU's activity
    print), and only if its expected run ends by the due, less 5 ms
    (`early`), plus the hold. The expected run is the longest of its runs
    in the last 30 s (`runs_for`, at most 8), so one slow run ages out;
    with none, 400 ms for the visual one. Otherwise it waits for that look,
    woken at each look's answer, and is answered `busy` (never against the
    eyes' breaker) once the next look would come too late to leave the
    eyes' 1.2 s room for its run and answer (`asd_wait` less the run and
    150 ms, `asd_margin`); a second past a due with no look, the eyes have
    stopped looking and an ask still in time runs as it comes (a visual
    ask has about 650 ms, so one asked within about 350 ms after the
    missed due waits and is told `busy`);
  - **a look that finds an encoder running waits for it** while the run is
    expected to end within 100 ms of the look's arrival, inside the eyes'
    150 ms for the whole ask, trying the NPU at each wake; otherwise it is
    `busy` at once, as off;
  - so while the eyes look four times a second a visual run (0.3 to 0.4 s)
    never fits; twice a second (one face sitting still) leaves room for one
    after each look; the audio run (a few ms) fits almost anywhere;
  - **lamp-eyes' `LAMP_EYES_ASD_LOOK_WAITS` stands aside** while this
    answers `looks_first` (`lamp_eyes::npu::asd_look_waits`, said once in
    the eyes' journal): that one holds a due look while Light-ASD asks, up
    to 400 ms late, while this one holds Light-ASD for the look, so each
    would wait on the other. The product's lamp-eyes unit sets it on since
    #9157's switch-on, so this switch alone is enough on a product lamp;
  - each minute the journal says the looks' asks, those held behind an
    encoder (mean and most ms), those told `busy`, the encoder runs, those
    that waited for the looks (mean ms) and those told `busy` for them, and
    the longest a look's `mesh` or `print` came after the op before it, with
    how many came past the burst: the check on the burst (120 ms is a
    chosen margin, not sized from a count, since the line does not say how
    many gaps it measured; on lamp-6baf none came past it, below), the
    shares with the longest a look's answer put the next look off and how
    many were
    used (the shared ask's visual run went so as to end within its window,
    `Waiting::shared_until`; a share given in one minute
    and used in the next is counted in each, so one line may say one more
    used than given), the looks told `busy`
    behind a short run, and each encoder's run p95 and most
    (`Faces::looks_first_line`);
  - **a share while a line is heard** (on lamp-6baf looks first alone kept
    every face look on the NPU and Light-ASD read 0 seconds, the eyes
    looking four times a second at a talking face: 10 Dec 12:30 and 12:45,
    below): eyes that take one (`"shares":true` beside `next_ms`) get it at
    a look's answer when a
    visual ask waits that cannot fit before the due look and it is its turn
    in its read cycle (`looks_first::Cycle`: a cycle begins with the first
    visual ask 0.9 s or more after the last cycle began, `share_every`; one
    share in it; after two cycles in a row of two asks or more, as two faces
    read each second, the turn goes round them, so the second face is not
    left without), at least 0.75 s after the last share (`share_apart`),
    with a run expected at most 450 ms (`share_run_most`), and only if the
    encoder's heat budget (`asd_each`) would let it run: an ask it would
    refuse is told `rate` before it waits, and given none. Nor is one given
    to an ask whose run could not start in the window before its deadline
    (`Waiting::deadline`): the looks are not put off for nothing. The
    answer says `"next_after_ms":N`, the look's tail (150 ms: its mesh's
    lead of 30 ms and the burst, `share_tail`), the run and 40 ms (`share_margin`, for a
    run longer than expected): at most 640 ms (`longest_share`), which the
    eyes take whole (`lamp_eyes::npu::MOST_PUT_OFF_MS`, 650; a lamp-npu test
    reads it). The eyes put their next look there, and the run starts after
    the look's last op and its burst. A visual ask whose turn it is not and
    that can never fit at the eyes' said cadence (fast reads' other ask, a
    second face's) is told `busy` at once, so the next read is not held up
    behind it. A run expected at most 25 ms (`short`: the audio encoder's,
    a few ms, which the eyes ask before the visual one) goes as it comes
    between a look's ops, burst or not: an op that finds it running waits
    at most that, inside the hold; kept to the gaps, it would never go when
    every look prints (a look's ops and burst then outlast the 250 ms
    between looks). A minute of a heard line simulated with the planner
    (`looks_first::tests`: looks every 250 ms, the audio then a 380 ms
    visual run asked each second, a mesh 20 ms after a look's answer and a
    print 85 ms after the mesh in one look of eight): 60 reads, 0 looks on
    the CPU, the look after a share at most 328 ms later than due (402 ms
    with a 450 ms run), a look after one that also printed held at most
    51 ms, on the NPU; about three looks a second while a line is heard
    against four. Each run 25 ms longer than expected and the mesh 110 ms
    late: 60 reads, held at most 72 ms, none on the CPU. The simulation is
    arithmetic on instants, so it counts the same each time, and the two
    tests hold the 51 and 72 ms to within 5 ms. A print on every
    look 95 ms after its mesh: 60 reads, no audio run refused. Two faces
    read each second in the same order: about 30 reads each. Fast reads
    (a visual ask each 0.5 s, as a measurement build's eyes asked; not in
    lamp-eyes here): about 50, the other ask each second `busy`. While one
    face sits still (500 ms) no share, the run in the gap;
  - **on lamp-6baf, 10 Dec** (the monitor stand-in: AMI clips on the
    display the lamp faces and from the Mac's speakers, nobody at the
    desk; counted from lamp-eyes' and lamp-npu's journal lines, which are
    in `docs/verification/npu-share-lamp-6baf-20261210/` with each run's
    build and switches):
    - **looks first alone, before the share** (12:30 and 12:45, 10 minutes
      each of talk10, the eyes' 1 s reads at 12:30 and a measurement
      build's fast reads at 12:45; `LAMP_EYES_ASD_LOOK_WAITS` off): face
      looks on the NPU 2,326 of 2,326 and 2,334 of 2,334; of all of a
      look's ops 4,684 of 4,693 and 4,752 of 4,765, the rest prints on the
      CPU at a bar; Light-ASD read 0 seconds in either, lamp-npu telling
      its asks `busy` for the looks (566 and 756 times);
    - **the share, `LAMP_EYES_ASD_LOOK_WAITS` off** (21:26, 10 minutes of
      talk10, the eyes' 1 s reads; lamp-npu as at `d9d049b283`, before the
      deadline gate and the new count of shares used): face looks 1,591 of
      1,591 on the NPU; all ops 3,261 of 3,268 (99.79 %), the 7 others
      prints at a bar; Light-ASD read 552 seconds (55.2 a minute), 7 asks
      refused; 545 shares, 544 used, counted the old way (any visual run
      within 640 ms of a share); 544 of 1,095 encoder runs waited for the
      looks, 270 ms in the mean; no look held; the board at most 80.8 °C in
      its 121 heat reports;
    - **the share with `LAMP_EYES_ASD_LOOK_WAITS` on, as the product pairs
      them** (23:28, the 14-minute quiet monitor run, the eyes' 1 s reads;
      lamp-npu and lamp-eyes built at `3de7667306`, their code as here): face
      looks 2,322 of 2,322 on the NPU; all ops 4,622 of 4,639 (99.63 %),
      the 17 others prints, 16 at a bar and 1 as the NPU failed; Light-ASD
      read 754 seconds (53.9 a minute), 10 reads failed as lamp-npu told 10
      asks `busy`; 748 shares, 747 used, counted the new way; 751 of 1,505
      encoder runs waited for the looks, 270 ms in the mean; 2 of 4,585
      look asks held, at most 1 ms; the eyes' `LAMP_EYES_ASD_LOOK_WAITS`
      stood aside, said once;
    - in all four runs no look's `mesh` or `print` came past the burst
      (0 in each of the 44 minute lines).
- **The pinned files on lamp-6baf's NPU** (9 Dec 05:05, `vpm_run`, the
  same 12 one-second chunks of AMI's held-out IS1009a, 6 talking and 6
  silent): against the Mac's ONNX of the same weights, features within
  cosine 0.9999998 (visual and audio), the speaking score within 0.0013 and
  0 of 300 frames on the other side of bar 0 or of bar 0.4 (the nearest
  scores 0.043 and 0.03 from them); the visual run 299 ms at the
  median (354 ms p95), the audio run 2.1 ms, as the earlier weights took
  (298 ms and 2.1 ms).
- **Measured on lamp-6baf through this socket, with the AVA weights** (8 Dec, this build's
  lamp-npu with both models by path, on its own sockets and bus in
  `/var/tmp`, the asker in `lamp-eyes.service`'s cgroup; the running units
  untouched):
  - 12 one-second chunks of AMI's held-out meeting (6 talking, 6 silent),
    24 asks, all answered;
  - the features are bit for bit `vpm_run`'s on the same int16 inputs
    (largest difference 0), and within cosine 0.9999998 of the Mac's ONNX;
  - the NPU took 281 ms for a visual run and 2.1 ms for an audio one (p50),
    286 ms and 2.8 ms for the whole ask.
  - **A look beside them** (the same set-up, a look each 250 ms for 30 s
    alone, then 60 s with two faces' visual asks and the audio one each
    second):

    | | a look's round trip, p50 / p95 / max | answered |
    |---|---|---|
    | looks alone | 6.9 / 11.0 / 13.1 ms | 120 of 120 on the NPU |
    | looks beside Light-ASD | 3.8 / 9.3 / 11.7 ms | 64 on the NPU, 176 `busy` at once (their p95 7.4 ms: no source, below) |
    | `asd_visual` | 354 / 392 / 397 ms | 120 of 120 |
    | `asd_audio` | 4.0 / 6.8 / 7.8 ms | 60 of 60 |

    No look waited behind an encoder. The cost is the CPU: with two faces'
    visual asks a second the NPU is held about 0.7 s of each second of a
    heard line, so about three looks in four are told `busy` and run on the
    eyes' CPU meanwhile (with one face, about one in three). The eyes' read
    (part 3) is to measure that CPU against the NPU goal's bound.
- **The sources of these figures** are in
  `docs/verification/npu-light-asd-lamp-6baf-20261208/`, its README giving
  each figure's file and line: the lamp's `vpm_run` comparisons of 8 and 9
  Dec, the bar check at 0 and 0.4, and the socket run of 8 Dec; the held-out
  seconds are counted in `docs/verification/attention-20261208-10/asd/`. The
  two runs beside a look (the table above, and `vpm_run`'s YuNet beside the
  visual encoder) kept no output: their scripts are there, and their figures
  are as #9821's comment of 8 Dec 15:58 gives them. The `busy` looks' p95 of
  7.4 ms is not in that comment either: it was written here from the run's
  printed last line, so no file or comment holds it.

### When the NPU doesn't work (`faces`, `mesh`, `print`, `asd_visual`, `asd_audio`)

The eyes fall back to their CPU models for every op and every failure
(eyes.md, "When the NPU doesn't work", for the eyes' side, their breaker
and its journal lines). The table gives lamp-npu's side of each failure.

| What fails | What lamp-npu does | What the eyes do | How long |
|---|---|---|---|
| lamp-npu stopped or `LAMP_NPU` off | no socket: systemd removes `/run/lampos-npu` as it stops | CPU at once; the breaker opens after 3 failures | nothing a look |
| lamp-npu hung | nothing; its watchdog ends a run or load past its deadline (2 s, `RUN_DEADLINE`), and systemd restarts it (`Restart=on-failure`) | CPU after 150 ms; the breaker opens after 3 | 150 ms on 3 asks, then one each 30 s |
| a model missing or not the pinned one, or no `/dev/vipcore` | refuses `unavailable` at once, with `retry_ms`; tries the load again each 30 s | CPU; the breaker opens after 3 | nothing a look |
| the heat budget, a run under way, private | refuses `rate`, `busy` or `private` at once | CPU for that look; no breaker | nothing |
| Light-ASD's visual encoder holding the NPU (about 0.3 s) | a look's ask: `busy` at once, `retry_ms` 50; never queued behind it. With `LAMP_NPU_LOOKS_FIRST=on` and eyes that say their next look's due: held while the run is expected to end within 100 ms of the look's arrival, `busy` at once otherwise, and the encoder started only where the due look waits for it at most that | CPU for that look; no breaker | nothing, or up to 100 ms with looks first |
| With `LAMP_NPU_LOOKS_FIRST=on`, no gap between the looks before an encoder's answer is due | the encoder's ask: `busy`, `retry_ms` 250 | that second unread by Light-ASD; no breaker | nothing |
| a value off an aligned face (not a number, more than 0.5 past 0 or 255) | refuses `bad_request` before any budget | CPU for that check | nothing |
| an op it does not serve (no `--faces-mesh-model`, `--faces-print-model` or `--faces-asd-visual-model`, or its token not in the switch) | refuses `bad_request` ("not served here") | CPU; the breaker opens after 3; for Light-ASD, the speaking read without it (#9796's rule) | nothing |
| Light-ASD's own thread stopped (it panicked) | refuses its asks `unavailable` at once, with no `retry_ms`, never `busy`; the journal says `[lamp-npu] faces: Light-ASD's thread has stopped: N of its ask(s) answered unavailable` at the first and each hundredth (`crates/npu/src/faces.rs`); looks, meshes and prints are served as before | a failed read, counted toward the op's breaker (open after 3); the speaking read without Light-ASD (#9796's rule); with `LAMP_EYES_SPEAKING_SPAN`, its reads lost after 30 s | until lamp-npu restarts |

## Models and heads

A model is a network binary graph (`.nb`) converted for the NPU with its
normalisation baked in, so it takes one RGB frame of bytes, `n, h, w, 3` or
`n, 3, h, w`, read from the input's shape (the converter's layout tag,
`nchw` on MoveNet's `[1, 192, 192, 3]`, is a label and not trusted), and
gives its raw outputs. Each output is read through its own quantisation:
none, affine per tensor (`(q - zero) * scale`) or dynamic fixed point
(`q / 2^fl`, int8 or int16); a model with any other (per-channel affine,
say) is refused at its load. A region of the picture is scaled
into the model's frame, bilinear and black past the picture's edges, as
OpenCV's `warpAffine` makes it, and the keypoints are mapped back
(`crates/npu/src/image.rs`). A client's first frame is the whole picture,
centred on black to the frame's shape (a 640x480 picture in MoveNet's square
has black above and below). After it, the head may name the region to look
at next for that client (`PoseHead::next`): kept 1.5 s (`TRACK_FOR`), for a
picture of the same size, and forgotten when the lamp turns private or the
model is let go. A head reads the outputs (`crates/npu/src/head.rs`, the
`PoseHead` trait):

- `movenet`: MoveNet SinglePose (Lightning, 192x192; Thunder, 256x256),
  Apache-2.0, the model the lamp ships (the owner, 19 Nov). Converted for the
  NPU with int16 dynamic fixed point outputs (`movenet_lightning_i16.nb`,
  192x192 RGB bytes fed as they are, interleaved), it stops before MoveNet's
  own decode and gives four maps on a 48x48 grid, channels last: the
  person's centre (1), the keypoints' heat (17), their offsets in the cell
  (34) and their distance from the centre (34), each `q / 2^fl` (fl 15, 15,
  10 and 8). The int8 conversion before it was too sensitive to be used: a
  one-level change of one pixel moved a keypoint up to 11.9 px, against
  0.5 px for int16 (lamp-0c89, 19 Nov). The decode is MoveNet's own, as its
  float graph does it, on the CPU: the person is the centre map's highest
  cell times the centre weight `1 / (distance from the grid's middle +
  1.8)`, so of two people the one nearer the middle wins; each keypoint is
  the most heat divided by (its distance from where the centre's regression
  puts it + 1.8), plus its offset; its score is its heat. The
  person's score is the keypoints' mean. The next frame is cropped around
  the person, as the MoveNet tutorial does: a square on the hips' middle,
  1.9 times the torso or 1.2 times the body seen, whichever is wider; the
  whole picture when the shoulders or hips are not seen (score 0.2 or less)
  or the square would be wider than the picture. Checked against MoveNet's
  own decode (`make.py`'s, within 0.0002 of the float model's output on 13
  frames): its keypoints from the NPU's int8 maps of two frames, the same
  maps as int16 fixed point, its next crops of two frames and its crops of a
  made picture (`crates/npu/tests/fixtures/movenet/`, made by `make.py`
  there; no model, no picture of a person).
- `yolov8-pose`: YOLOv8-pose cut before its decode, as the reference
  conversion cuts it (box 64 / class 1 / keypoints 51 at strides 8, 16 and
  32): the most confident anchor is the person. Kept for comparison only: its
  weights are AGPL-3.0, so no lamp is sent them and none is in the
  repository.

Which head a model has is its manifest's `head`, so the Store swaps a model
without a lampOS release; a new kind of model is one more head. A score under
0.2 is no person (`pose: null`).

The NPU is reached through VeriSilicon's VIPLite (`/usr/lib/libNBGlinker.so`,
2.0.3.2-AW on the A733, target `VIP9000NANODI_PID0X1000003B`), opened at run
time (`crates/npu/src/vip.rs`, the crate's only unsafe code), so the build
needs no vendor file. A lamp without the library or the device answers
`unavailable` ("this lamp has no NPU"), never a crash.

## When the model is fetched

The image carries no model. The service fetches one:

- at the first `pose` (the ask is answered `preparing`, with `retry_ms`
  2000, until the model is kept: never an error loop), and
- when an installed app names `pose` in its manifest's `npu` (apps.md),
  looked at once a minute, so the owner's first session doesn't wait on the
  download.

A lamp with no such app and no ask fetches nothing.

The eyes' two models (`faces` and `mesh`, #8964) come the same way, with
three differences (`crates/npu/src/faces.rs`):

- **When.** At the service's start, while `LAMP_EYES_NPU` asks for them and
  none is kept (above, "`faces`"): each on its own thread, so the socket
  serves on, an ask meanwhile answered `unavailable` with `retry_ms` 2000,
  and the eyes use the CPU's detector and mesh for those looks. Once kept,
  the next ask loads the model; a restart loads the kept one with no
  download. With the switch off, nothing is fetched.
- **The pin on top.** Only a manifest that names this build's pinned size and
  SHA-256 (`faces::MODEL_SHA256`, `faces::MESH_MODEL_SHA256`) is fetched,
  after its signature is checked: any other model the Store offers is never
  downloaded ("the Store offers … this build runs only …: not fetched"),
  tried again after 30 s, doubled each time up to 30 minutes. So the Store
  can't change what the eyes run without a lampOS build that pins it,
  and there is no 6-hour update check for them.
- **The heads.** A `faces` manifest's `head` is `yunet` and a `mesh`
  manifest's `face-mesh-v2` (`model::heads_for`): the eyes decode their raw
  outputs themselves.

They are kept beside `pose`'s, in `/var/lib/lampos-npu/models/faces/` and
`/var/lib/lampos-npu/models/mesh/`, each with its manifest and signature,
checked again at every load (signature, size, SHA-256 and the pin); a kept
file changed on the disk is removed and fetched again.

**The face print joins the same way** (SFace on the NPU, #8964, its op
`print` still being built on `scholes/eyes-npu-print`). Its Store files
can be made and signed now: this build reads a `print` manifest whose head
is `sface` (`model::PRINT_OP`, `model::PRINT_HEAD`), and its folder is
`print/<board>/`, `face_recognition_sface_112_int16_f16in.nb`, 16,334,640
bytes, SHA-256
`d16976172f70aa009f7c022128d2a3b2aaec094315dba45c595dd8353365041c`
(Apache-2.0), under the 20 MB bound (`model::most_model_bytes`).
Whichever lands first, the op joins
the delivery with no new mechanism: its slot is built with `Origin::Store`
when `--faces-socket` is given alone and the switch asks for the print
(`Wanted` read as the eyes read `,print`), or with `Origin::Path` from
`--faces-print-model PATH`; its pin is its own (`Slot::pin`), the fetch,
checks, kept folder (`models/print/`) and waits are this section's, and the
units' one line becomes `LAMP_EYES_NPU=on,mesh,print`. The reset already
wipes `models/print/` with the rest.

**The CPU stays the fallback, always** (the person's rule, 5 Dec). The eyes'
CPU models stay in the image, placed by install from `models.json` and
passed on the eyes' line (`--model`, `--recogniser`, `--mouth-model`),
whatever the switch; and the eyes' unit names lamp-npu nowhere, so nothing
waits for it, starts or stops with it
(`the_eyes_keep_their_cpu_models_and_never_depend_on_lamp_npu`). A Store
fetch that fails, hangs or offers another SHA-256 runs on its own thread
and leaves no model: each ask meanwhile is refused at once (`unavailable`),
and the eyes use the CPU for that look. No NPU (no `/dev/vipcore`), a load
that fails, lamp-npu stopped or switched off: no socket or a refusal, and
the same. The one wait is the eyes' own 150 ms bound on an ask, while
lamp-npu loads a model it has just fetched (about a second, once).

In the Store, a model is three files under `<base>/<op>/<board>/`:
`lamp-model.json` (format 1, kind `npu-model`: `id`, `op`, `head`, `board`,
`file`, `size`, `sha256`, `licence`), `lamp-model.sig` and the model file.
In order, and nothing is written before the last step
(`crates/npu/src/model.rs`):

1. The base is https on the pinned Store host (`--models-url` on
   `--models-host` exactly: no other host, no user, no port of its own);
   `lamp_update::fetch`'s client follows redirects only to https.
2. The manifest (at most 4 KiB) and its signature are fetched into memory.
   The signature is checked before the manifest is read, with the Store's
   keys as the image ships them (`lamp_skills::package::store_keys`: the
   build's `store-key.pub` in the skills folder, else the factory's), the
   same check and format as an app's `lamp-skill.sig`, never a key the
   manifest names.
3. The manifest is checked: this op, a head this build reads for it
   (`model::heads_for`), this board, a plain file name, at most 20 MiB, or
   32 MiB for Light-ASD's visual encoder, whose `.nb` is 24.6 MB
   (`model::most_model_bytes`).
4. The file is fetched into memory, at most its manifest's size, and its
   size and SHA-256 checked.
5. Only then are the three written into a staging folder beside the kept
   one, synced, and swapped in by renames.

A failed step leaves nothing behind, and the ask is answered `unavailable`
with when it is tried again: 30 s, doubled each time up to 30 minutes. What
is kept is checked again, signature and SHA-256, at every load; a file
changed on the disk is removed, never run, and fetched again after the wait.

A load the NPU can't take now (`vip_init`, or the driver's
`vip_create_network`, `prepare` or buffer setup failing: no memory, busy)
keeps the model and marks nothing: the ask is answered `unavailable`, and
the kept model's load is tried again after 30 s, doubled each time up to
30 minutes, with nothing fetched. A failed `vip_init` is such a failure,
never taken as no NPU.

A model the NPU refuses for good at its load (a format, a shape or a
quantisation this build can't read) is removed and marked by its SHA-256
(`/var/lib/lampos-npu/models/pose.refused`, kept across restarts). Each try
after it reads only the Store's manifest and signature (a few KiB, nothing
written): while the Store still offers that SHA-256 it stays `unavailable`,
"the NPU refused model …", and the wait keeps doubling; a model of another
SHA-256 is fetched whole.

**Updates.** A kept model is checked against the Store's every 6 hours
(`REFRESH_EVERY`, from the service's 10 s tick; the first check once a model
is kept, 6 hours after one was just fetched): the manifest and signature
alone, and when they name another model (another SHA-256, a re-conversion
or a new version) its file is fetched and checked as above, then swapped in
under the NPU's lock. The loaded model is let go and the next ask loads the
new one, so a lamp that keeps v1 gets v2 without a reset. An ask that was
decoding its picture during the swap loads the new one too: it reads the
kept model again under the NPU's lock, so the swap never reads as a lost
model. A model the NPU
refused is never taken again.

`lamp-npu pack --key-file KEY --model FILE --id ID --head HEAD --licence SPDX
[--op pose|faces|mesh|print] --out DIR` makes the three files on the Store's side,
signed as `lamp-skills pack --key-file` signs a package.

**What the Store hosts** (read from it on 5 Dec 2026): `pose`'s MoveNet
(`movenet-lightning-i16-1`, Apache-2.0); no AGPL model is served to lamps at
all (the first builder's third rule). The eyes' `faces`, `mesh` and `print`
folders are not published yet: the Store's signing and publishing are its owner's
(backend3, the Store's cloud side), for #8964. Until they are, a lamp with
`LAMP_EYES_NPU` on is answered "the Store has no lamp-model.json" at each
try, 30 s to 30 minutes apart, and the eyes keep the CPU's detector and
mesh.

## Removal and reset

When the last pose-using app is removed, the model stays: it is a few MB,
and the next app or ask uses it without a download. The eyes' models stay
too when `LAMP_EYES_NPU` is turned off (2.3 MB for `faces` and `mesh`, 16 MB
more with the print), and are used again with no download when it is
turned on. A reset wipes them all with the
service's state, `/var/lib/lampos-npu` (setup.md): its `models/pose/`,
`models/faces/` and `models/mesh/`, each with its manifest and signature,
and `pose.refused`. None of them holds anything of a person.

## The product unit

`deploy/product/lamp-npu.service`: installed and enabled on every lamp, as
`lampos` in `lampos-parts.slice`, under the keeper, its state in
`/var/lib/lampos-npu` (0700) and its socket in `/run/lampos-npu` (0700),
`/dev/vipcore` its only device (`DevicePolicy=closed`). The device is the
`video` group's, 0660, by the image's udev rule
(`robots/lamp/rootfs/etc/udev/rules.d/99-lamp-device.rules`), and the unit
adds `SupplementaryGroups=video`, so `lampos` opens it. An update reloads
udev's rules but triggers nothing, so the rule applies from the next boot.
**Not yet run as the product unit**: the lamp-0c89 runs were as the normal
user, from a temporary folder. It sets `LAMP_NPU=on`, as `lamp-npu.service` does (the first
builder's DEFAULT-ON of 20 Nov, on the coach set's ROW), and the Store's
host, `--models-url https://cdn.autonomous.ai/production/skills-store/npu-models`
on `--models-host cdn.autonomous.ai` (Backend3's, 20 Nov): the pose model is
read from `…/pose/VIP9000NANODI_PID0X1000003B/` (`lamp-model.json`,
`lamp-model.sig`, `movenet_lightning_i16.nb`). With `LAMP_NPU` unset (a
drop-in that clears it), `serve` idles and touches nothing: no socket, no
file, no NPU, no network.

Since #8964's delivery it also gives `--faces-socket /run/lampos-npu/faces.sock`
and no model by path, and both units set
`Environment=LAMP_EYES_NPU=on,mesh,print,asd`, the same line (`on,mesh,print`
since #9746, `,asd` since #9157's switch-on)
(`the_product_units_turn_the_faces_on_in_both_with_every_model_from_the_store`
in `crates/npu/tests/faces.rs`): lamp-npu fetches the pinned models from the
Store's `faces/`, `mesh/`, `print/`, `asd_visual/` and `asd_audio/` folders
and serves the socket, and the eyes ask it. A drop-in with `LAMP_EYES_NPU=off` (or the line cleared) in both
units turns it off: no second socket, no fetch, no file. Off in lamp-eyes
alone, nobody asks the socket; off in lamp-npu alone, the eyes find no socket
and use the CPU, counted. On a lamp that has never fetched them, or with the
Store unreachable, the eyes see with the CPU until each model is fetched
(lamp-6baf, 8 Dec: all three within 11 s; with the Store unreachable, the
CPU throughout and each fetch tried again every 30 s, 0 restarts).

## Measured

See the pull request for #7415's first run on lamp-0c89. With the int16
model on lamp-0c89 (19 Nov): the NPU 6.0 ms a run, the whole path p50
14.9 ms, a one-pixel change moving keypoints 0.5 px (int8: 11.9 px), and
6.7 px mean from YOLOv8n-pose on the same frames. Unit tests cover the
fetch's checks with a fake Store, the service's rules with a fake NPU and its
own clock, both heads, the picture's fit and the VIPLite struct's layout.
