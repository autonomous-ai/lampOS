# The NPU service (`pai-npu`)

[Camera and inference services](eyes-npu-services.md) describes the bus calls.

The lamp's NPU has one owner: `pai-npu` (`crates/npu`), the only process that
opens `/dev/vipcore`. Its first op is `pose`; its second, `faces`, runs the
eyes' face detector (YuNet) for pai-eyes alone, and `mesh` and `print`
beside it their face mesh and face print ("`faces`: the eyes' face
detector", below), and `palm` and `hand` their hands for the gestures. SFace and later app models are meant to move onto the same
service, so that two processes never fight over the NPU. Off unless `PAI_NPU=on`
(switches.md), which the product units set (the first builder's DEFAULT-ON
of 20 Nov). Built for #7415 on the first builder's ruling of 16:48 on
19 Nov 2026 (`pose` first, App Only builds it, one owner of the NPU, `pose` on
the camera grant, the model kept out of the repository) and the owner's
decision on the model's delivery, with the first builder's four rules of 16:55.
App Only, who built it, is off. The vision builder owns the service (#9348, `crates/npu` with `crates/eyes`).

## What it does

- **`pose`.** One JPEG in, one person's 17 COCO keypoints out, each `x`, `y`
  in the picture's own pixels and a `score`, with the person's score, the
  model's id and the time each step took. Asked through pai-control by a
  computer or an app that holds the `camera` grant (control.md, "Poses").
- **The model is not in the image.** The service fetches the board's model
  from the Store, checks it and keeps it ("When the model is fetched").
- **The NPU is opened when asked.** The model is loaded at the first `pose`
  after the service starts, or after it was let go, and let go after 3
  minutes with no ask (`--idle-s`). A load is about the model's size read
  from the disk and checked again.
- **It eases off with the board's heat.** It reads `board/heat`
  (`pai_msgs::BoardHeat`, health.md): one client may ask 15 times a second
  at `ok`, 5 at `warm` and once at `hot` (`rate`, with `retry_ms`), and all
  clients together 20, 6 and 2 times (`busy`). At about 20 ms a run the NPU
  stays more than half free, which is the eyes' share when they move here.
- **Never while the lamp is private.** pai-control refuses `pose` while its
  watch says the lamp is private, and again if it turned private before the
  answer came. The service itself also refuses while the bus's
  `voice/privacy` lease says the microphone is not permitted or the switch is
  muted, or the bus can't be read, and drops an answer if that changed during
  the run.
- **Bounded pictures.** A JPEG is at most 150 KiB (the same bound as
  pai-control's `pose`) and at most 1280 pixels on a side, the camera's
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

pai-control asks on the bus's private call `npu/app`
(`pai_msgs::NpuApp`, `pai_msgs/NpuAppRequest` and `…Reply`;
bus.md, "Private calls"), #10152's step for `npu.sock`, which is gone.
Not `npu/infer`: released builds serve `npu/infer` public (#10823's
by-reference `pose`, which no product part asks), and the bus refuses a
public server on a call another build made private. A private
`npu/infer` would leave a released lamp-npu, after a rollback, refused
at start ("NPU bus services: permission denied") and down until a reboot
cleared `/run` (lamp-9e5f, 17 Dec). So this build never declares
`npu/infer`, and a released build finds it as it left it; its
by-reference `pose` is asked on `npu/app` too.
The call's body is the ask, and the app's JPEG goes beside it as an
attachment: a sealed memory file, never base64 and never a path
(bus.md, "Attachments"). The answer is the call's reply
(`crates/npu/src/serve.rs`, `crates/npu/src/services.rs`).

- `{"op":"pose","client":"c_…"}`, the JPEG attached →
  `{"ok":true,"pose":{"score","keypoints":[{"x","y","score"}…17]}|null,
  "width","height","model","ms":{"decode","npu","post","total"}}`, or
  `{"ok":false,"code","why","retry_ms"?}`, `code` one of `private`, `rate`,
  `busy`, `preparing`, `unavailable`, `bad_request`. A pose with no JPEG
  attached, or one over 150 KiB, is `bad_request`.
- `{"op":"status"}` → the ops it answers, its board, and for `pose` the
  model's state (`absent`, `preparing`, `ready`, `unavailable`), whether it
  is loaded, and the kept model's id, head and licence.
- **Only pai-control asks, only pai-npu answers.** pai-npu takes a call
  only from `pai-control.service` run as `pai`, as the kernel names the
  caller (`NpuApp::CALLERS`; anyone else is answered `not allowed` and
  nothing of it runs), and pai-control takes the reply only from
  `pai-npu.service` run as `pai` (`pai_msgs::NPU_SERVER`). The request
  reaches only the service's own socket, and the reply only the caller's:
  no other part on the bus sees either. So an app reaches `pose` only
  through pai-control's grant, local-only and privacy checks.
- **One at a time.** The calls are answered on one thread, in order; an ask
  still waiting when pai-control's 5 s has passed is passed over unrun
  (its `expires_ms`). The rate and heat budgets above are unchanged. The
  per-connection rules of the old socket (8 askers at once, a 5 s line) are
  gone with it: an ask comes whole, in one datagram.
- **The cost.** The JPEG is decoded from base64 once, in pai-control, and
  never encoded again: about a quarter fewer bytes moved for each pose.

`pai-npu pose FILE.jpg` and `pai-npu status` ask a running service from the
lamp's own shell, on the same call: as pai-control is its only caller, run
them as `pai` in `pai-control.service`'s cgroup (for example
`sudo sh -c 'echo $$ > /sys/fs/cgroup/pai.slice/pai-parts.slice/pai-control.service/cgroup.procs; exec setpriv --reuid=pai --regid=pai --init-groups pai-npu status'`);
asked from anywhere else they say `no answer: npu/app answers only
pai-control.service run as pai`. `--socket`, which units from before
#10152 pass, is taken and ignored.

## `faces`: the eyes' face detector (#8964, off unless set)

YuNet (2023mar) on the NPU, for pai-eyes' `PAI_EYES_NPU` (eyes.md, "YuNet
on the NPU"). `serve` runs it only with `--faces-socket PATH`, in one of two
ways (`faces::Settings`):

- **The product: the socket alone, the models from the Store.** The product
  unit gives `--faces-socket /run/pai-npu/faces.sock` and no model. Then
  `faces` runs only while `PAI_EYES_NPU`, read from pai-npu's own
  environment exactly as the eyes read it, is `shadow` or `on`, and `mesh`
  beside it only with `,mesh` (`shadow,mesh`, `on,mesh`). Its models come from
  the Store as `pose`'s does ("When the model is fetched", below). With the
  switch unset, `off` or anything else (said once), nothing of it runs: no
  second socket, no fetch, no file. The switch is the same line in both
  units, `pai-npu.service` and `pai-eyes.service`:
  `on,mesh,print,asd,gaze,expression,activity` in both (`on,mesh,print` since
  #9746, `,asd` since #9157's switch-on, `,gaze` since #10529's,
  `,expression` since #1671's, `,activity` since #10529's; "The product
  unit", below).
- **Development: the models by path.** `--faces-model PATH` (and
  `--faces-mesh-model PATH` for `mesh`) names files copied by hand, for
  example to `/opt/pai/npu/models/`; then the flags alone decide, as
  before the Store, whatever the switch. A model without `--faces-socket`, or
  `--faces-mesh-model` without `--faces-model`, is refused at start.

- **A socket of its own.** One frame is 245,760 bytes, which in base64 was
  past the line the old `npu.sock` took. So `faces` takes raw bytes on its own socket, for
  example `/run/pai-npu/faces.sock` in the unit's 0700 folder, mode 0600
  (`crates/npu/src/faces.rs`).
- **Only pai-eyes.** A connection is taken only from
  `pai-eyes.service` run as the service's own user (`pai`), as the
  kernel names the connector (`SO_PEERCRED` and its pid's cgroup, as the
  eyes' frames socket checks pai-control). Any other is closed unanswered and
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
  `models/training/npu-yunet/README.md`. Like the pose model, it is not in the
  image or the repository: the Store serves it, under `faces/<board>/`, with
  its licence's SPDX id (`MIT`, YuNet's) in its manifest.
- **Its own heat budget,** apart from apps' `pose`: at most one frame each
  100 ms at `ok`, 250 ms at `warm` and 1 s at `hot` (`rate`, with
  `retry_ms`). The eyes look at most four times a second with a face. With
  `on`, a look's `faces` refused with a wait of 40 ms or less (`retry_ms` 39
  or less) waits it out and asks again before the CPU's detector, and the
  eyes' next look comes as much later; a `mesh` `rate` is the CPU's, as before
  (`docs/eyes.md`, "Waiting out the pace").
- **Never while the lamp is private,** read from the bus as `pose` reads it,
  at the ask and again after the run; a run that ends private is answered
  `private` and its outputs dropped.
- **Bounded.** The socket is served on one thread, one ask at a time, so one
  frame is in flight at most; the net is held during a run, and an ask that
  finds it held is `busy`, never queued. An asker has 500 ms for its line and
  its frame. A run longer than 2 s has hung, and the watchdog ends the
  process as for `pose`. The model is loaded when the service starts and
  kept while it runs, so VIPLite's `vip_init` and `vip_destroy` pair on that
  one thread. Light-ASD's asks and the eyes' body (`pose`, below) are
  handed to threads of their own, so a look is never read or run behind
  them.

One ask per connection:

- The ask: one line,
  `{"op":"faces","width":320,"height":256,"layout":"bgr_planar","bytes":245760}`,
  then exactly 245,760 bytes: the eyes' `Picture` planes as bytes. With
  `,asd` in the switch the line also says when the eyes' next look is due,
  `"next_ms":N` from the ask. The service ignores that hint and `shares`.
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
at most, so int16 is the one pinned. `faces` through pai-npu then ran live on
lamp-6baf the same day, through drop-ins (eyes.md, "YuNet on the NPU"): in
`shadow` it agreed with the CPU on every face (IoU 1.000 mean and least,
landmark drift 0.00 px mean, 0.05 px largest), 7.0 ms p50 against the
CPU's 67 ms; in `on` it answered every look, 39 to 40 each 10 s, with no
fallback.

### `mesh`: the eyes' face mesh on the same socket (#8964, off unless set)

With `,mesh` in `PAI_EYES_NPU` (the product, its model from the Store's
`mesh/<board>/` folder, licence `Apache-2.0`), or `--faces-mesh-model PATH`
beside `--faces-socket` and `--faces-model` (development), the `faces`
socket also answers `mesh`: Face Mesh V2, the eyes' `--mouth-model`,
converted at its 256x256 input.

- **The model, pinned:** `face_mesh_v2_256_int16_hard.nb`, 2,087,360 bytes,
  SHA-256 `da9102e9a7227314c8308ae71f9275449a3b390713bc5b265d14e3a3ad5c3352`:
  int16 dynamic fixed point, calibrated on 304 plain and 171 hard
  non-personal crops (small, dim, tilted, turned, covered, blurred), cut to
  its landmarks (`models/training/npu-yunet/README.md`, "The face mesh"). Checked at
  each load as YuNet's is, loaded at start beside it, and kept.
- **Its input:** one u8 tensor `[1, 256, 256, 3]`, the crop as
  `pai_eyes::mesh::crop` cuts it (the face turned level, its box widened by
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
- **The same rules as `faces`:** only pai-eyes, the privacy rule before and
  after the run, one thread and one frame in flight, the watchdog. **Its
  own heat budget:** at most one crop each 50 ms at `ok`, 125 ms at `warm`
  and 500 ms at `hot`.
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
  instead of about 0.2 s, and pai-eyes from about 70 % of one core to 51 %.

### `print`: the eyes' face print on the same socket (#8964, off unless set)

With `,print` (or `,print=shadow`) in `PAI_EYES_NPU`, its model from the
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
  eyes' own `who::align` (`models/training/npu-yunet/README.md`, "The face print").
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
- **The same rules as `faces`:** only pai-eyes, the privacy rule before and
  after the run, one thread and one face in flight, the watchdog. **Its own
  heat budget:** at most one print each 250 ms at `ok`, 500 ms at `warm` and
  2 s at `hot` (the eyes print at most about two faces a second).
- **Measured** on lamp-6baf, 5 Dec, by `vpm_run` on all 2,635 recognition
  checks of four recorded sessions (one person, an exam, a live fix, two
  people), each face cut by the eyes' own code (`pai-eyes-replay`), none
  failed: against the CPU's prints of the same faces, the likeness to each
  person's kept prints within 0.0006 (p99) and 0.0011 at most; the same
  face's two prints' cosine 0.9998 at least; one check on the other side of
  a bar, 0.0001 from #9601's strict 0.45. 6.2 ms a print on the NPU; the
  CPU's print takes 165 ms p50 on the look's thread. `print` through
  pai-npu ran on lamp-6baf the same day through `print-check` (below): the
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

### `pai-npu print-check`: the print's lamp check with nobody at the lamp

`pai-npu print-check --model PATH --crops DIR --out DIR [--library PATH]
[--device PATH]` runs aligned faces kept as files (each `<name>.f32`, 37,632
little-endian f32 values, as the eyes send them) through `print`'s own path
(`pai_npu::print_check`): the pinned model's check and load, the values
checked and made half floats, the NPU's run and the answer's tensor read
back through its quantisation. All of it but the socket, with no heat
budget. It writes each print as `<name>.print` (128 f32), the times to
`prints.tsv` and a summary (the first print with the load, then p50 and p95
of a print and of the NPU's part) to `summary.txt`. The detector is never
loaded. `models/training/npu-yunet/run_print_check.sh` runs it over a pack and
removes the pack's faces after; `compare_print_lamp.py` compares the prints
with the CPU's (`check:` source).

### `expression`: the eyes' expression read on the same socket (#1671, on in the product)

With `,expression` in `PAI_EYES_NPU` (the eyes take the same line), the
model comes from the Store's `expression/` folder as the others come, and
the same socket answers `expression`. With `--faces-expression-model PATH`
beside `--faces-model PATH` it comes by path, for development.

- **The model.** HSEmotion's EfficientNet-B0 (`enet_b0_8_best_vgaf`, eight
  AffectNet expressions, the order anger, contempt, disgust, fear, happiness,
  neutral, sadness, surprise), converted with ACUITY for the A733's NPU at
  224 square, int16 dynamic fixed point inside, every op on the NPU:
  `hsemotion_enet_b0_224_int16.nb`, 7,387,344 bytes, SHA-256
  `d222219c575ecbad4d6b8aeb840194fe1223ddfb7835ab6f9a257a752765e231`
  (`faces::EXPRESSION_MODEL_SHA256`), its manifest's head `hsemotion-8`.
  The product owner approved AffectNet-trained mood models for the product
  on 15 Dec, as relayed on #10529
  ([c7726443908](https://github.com/autonomous-ai/physical-ai/issues/10529#issuecomment-7726443908)). The 8-bit conversion
  matched the float model's top class on 23% of faces and is not used; the
  int16 one on 3,060 of 3,068 RAF-DB faces (lamp-vision-evals
  `models/npu-expression/check_report.md`, attached to the pre-release
  `lampos-rows-10790`). The conversion:
  `models/training/npu-yunet/convert_expression.sh`; its record, with the
  `.nb` file's hash, size and tensors, is
  `models/training/npu-yunet/expression/README.md`, and the commands are
  that folder's README, "The expression".
- **The ask.** `expression_ask_line()`: `{"op": "expression", "width": 224,
  "height": 224, "layout": "rgb_interleaved", "bytes": 150528}`, then the
  near face as the eyes cut it for this read: the detector's box, square on
  its longer side (`expression::cut`, or `expression::cut_full` from the
  full frame), enlarged to 224
  square and sent as red, green and blue bytes interleaved, as the mesh's
  crop is. The model's ImageNet normalisation is a pre-process node inside
  the `.nb`.
- **The answer.** The one tensor, `[1, 8]`, int16 at fl 10, sent raw with
  its quantisation as the other ops' (`Answered::Tensors`): the eight
  scores, which the eyes make shares and read (eyes.md, "The mood: the
  expression model beside Blendshape V2").
- **Its budget.** At most 2 a second at `ok`, 1 at `warm` and one each 4 s at
  `hot` (`Config::expression_each`): the eyes ask at most one every 2 s.
  Same peer check, privacy rule and framing as `faces`, but not a look's
  op (`Spec::first` false): served on a thread of its own
  (`faces-expression`, at most `EXPRESSION_QUEUE`, 1, waiting; one more is
  `busy`), where its model is checked and loaded too
  (`Faces::preload_expression`), so neither its 7.4 MB load (at the start,
  once the Store's fetch ends, or a retry) nor its run ever makes a look
  wait: a look that comes while it holds the NPU (one run each 2 s at most) is
  answered `busy` and made on the CPU, as behind Light-ASD.
  It waits for the NPU there, behind a Light-ASD encoder's run (354 ms at
  p50, 397 ms at most, below), within the eyes' 900 ms
  (`npu::EXPRESSION_WAIT`); the watchdog keeps its own clock for it.
- **Until the Store has it**, the op is answered `unavailable` (the fetch
  waits and tries again as the others do), and the eyes' read is Blendshape
  V2's alone, as before: nothing about the mood falls back to the CPU.

Tests (`crates/npu/tests/faces.rs`): a face in gives its eight scores out on
the same socket, and where it is not served it is refused unrun; the switch
reads `,expression` and refuses it twice, alone or after `off`; from the
Store only with `,expression`, by path only beside the detector's; the
product units' line asks for it.

### `activity`: the eyes' activity read on the same socket (#10529, on in the product)

With `,activity` in `PAI_EYES_NPU` (the eyes take the same line), the
model comes from the Store's `activity/` folder as the others come, and the
same socket answers `activity`. With `--faces-activity-model PATH` beside
`--faces-model PATH` it comes by path, for development.

- **The model.** Meta's Perception Encoder Core B16 image tower
  (`facebook/PE-Core-B16-224`, made at 256; its weights Apache-2.0: the
  model card's licence and facebookresearch/perception_models'
  `LICENSE.PE`; trained by Meta on web image-text pairs and synthetic video
  captions), at 256 square, converted with ACUITY for the A733's NPU, int16
  dynamic fixed point inside: `pe_core_b16_image_256_b0split_int16.nb`,
  161,861,088 bytes, SHA-256 `657f54a5dd2a28556de72a7eef83768f50f61e2838f899afec14ae808cb6df7d` (`faces::ACTIVITY_MODEL_SHA256`), its manifest's head
  `pe-core-b16-image`. The conversion: `models/training/npu-yunet/export_pe.py`,
  `convert_pe.sh` on the model with its first block rewritten
  (`pe_block0_split.py`, below), and `pe_variant.sh` for the export; its
  record, with the `.nb` file's hash, size and tensors, is
  `models/training/npu-yunet/pe-b16/README.md`. It replaced Core S16
  (`pe/README.md`, 47.3 MB), which read 564 of the 712 unseen items where
  B16 reads 642 (eyes.md, "The activity read"). Its 93 M parameters at
  int16 are far more than the 20 MiB other ops keep, so `activity` alone
  may keep up to 155 MiB (`model::MOST_ACTIVITY_MODEL_BYTES`), what the
  161.9 MB `.nb` needs, as Light-ASD's visual encoder may keep 32 MiB.
- **Its first block, rewritten for int16.** As first found in S16: in the
  first attention block the heads' query-key products sit on large
  per-row offsets (in S16 one head attended one-hot with products up to
  about 150,000), and one int16 tensor held all the heads, so its step came
  from the largest and erased the others' attention: S16's first
  conversion agreed with float at cosine p50 0.977 (min 0.920). The
  rewrite changes nothing in float (largest difference 3.0e-6 of B16's
  output): each head's keys less their mean (softmax ignores a constant
  added to a row), and the product and softmax per head, so each gets its
  own step. B16's int16 agrees with float at p50 0.9994, min 0.9953 on 476
  check frames, and p50 0.9992, min 0.9941 on the activity read's test
  fold (1,557 frames), where its reads equal float's on 785 of 795 items.
  All 1,151 operations run on the NPU (NT 611, SP 388, NN 113, GEMM 37,
  SH 2: the pre-process and the keys' subtraction).
- **Its run.** On lamp-9e5f (16 Dec, `vpm_run`, 200 runs; lamp-vision-evals
  `data/activity-npu-20261216/kit`, `timing`): 435.2 ms at p50 and 447.0 ms
  at p95 (438.2 M cycles; the driver's performance model had put it at
  615.1 M, about 228 ms by Light-ASD's ratio), 3.3 times S16's 132.4 ms. At
  one run each 5.25 s that is 8.3% of the NPU, at one each 10 s 4.4%. The
  eyes hold a due look for the run while their ask is in flight, only
  when the run is expected to end (470 ms from the ask's start) within
  400 ms of the look's due
  (eyes.md, "The activity read"), so a run doesn't make a look fall to the
  CPU; a look that comes anyway is answered `busy` and made on the CPU
  (below). Its embedding agreed with float's there at cosine 0.9981 or more
  on the pack's three frames. Loaded by `vpm_run` alone, the board's
  available memory fell 312 MB (S16's 154 MB), leaving 4,388 MB; a cold
  load and first run took 832 ms (413 ms of it the load), within the eyes'
  900 ms first ask.
- **Its memory.** The network is made from the file by the NPU's driver
  (`CREATE_FROM_FILE`), so its weights live in the driver's memory, about
  the file's size, 161.9 MB, while it is loaded, with its working buffers
  a few MB more (257 tokens of 768 numbers). pai-npu reads the whole
  file into its own memory at each load and each retry, twice one after
  the other (the Store's check of the kept file, then the pin's), so about
  162 MB more for those moments, never held. The lamp check measures the
  board's free memory with it loaded (FAIL under 300 MB).
- **The ask.** `activity_ask_line()`: `{"op": "activity", "width": 256,
  "height": 256, "layout": "rgb_interleaved", "bytes": 196608}`, then the
  picture as the eyes make it: the square 7 face heights wide around the
  look's tallest face (with none, the look's middle square), scaled to 256
  (bilinear, as Pillow scales it), red, green and blue bytes interleaved
  (u8 `[1, 256, 256, 3]`; eyes.md, "The activity read"). The model's own
  `(v / 255 - 0.5) / 0.5` is a pre-process node inside the `.nb`.
- **The answer.** The one tensor, `[1, 768]`, int16 at fl 12, sent raw with
  its quantisation as the other ops' (`Answered::Tensors`): the picture's
  embedding, not yet of length one, which the eyes make of length one and
  read with their own linear head (eyes.md, "The activity read").
- **Its budget.** One run each 5 s at `ok`, each 10 s at `warm` and each
  30 s at `hot` (`Config::activity_each`): the eyes offer at most one
  picture every 5.25 s, while a face is in view. Same peer check, privacy
  rule and framing as `faces`, but not a look's op (`Spec::first` false):
  served on a thread of its own (`faces-activity`, at most
  `ACTIVITY_QUEUE`, 1, waiting; one more is `busy`), where its model is
  checked and loaded at the first ask, not at the start: the eyes ask only
  with the owner's seen-activity yes, so a lamp whose owner said no never
  loads its 161.9 MB. That first ask may outlast the eyes' 900 ms and count
  one failure on their breaker (it opens at 3). Neither the load (the first
  ask, once the Store's fetch ends, or a retry) nor a run ever makes a
  look wait here: a look that comes while it holds the
  NPU (one run each 5.25 s) is answered `busy` and made on the CPU, as
  behind Light-ASD. The eyes themselves hold a due look for the run while
  their ask is in flight, only when the run is expected to end (470 ms
  from the ask's start) within 400 ms of the look's due, and never while
  Light-ASD asks (eyes.md, "The activity read"). It waits for the NPU there, behind a Light-ASD encoder's run
  or the expression read's, within the eyes' 900 ms; the watchdog keeps
  its own clock for it.
- **Until the Store has it**, the op is answered `unavailable` (the fetch
  waits and tries again as the others do), and the eyes make no activity
  read: nothing of it falls back to the CPU.

Tests (`crates/npu/tests/faces.rs`): a picture in gives its embedding out
on the same socket, a look still answered beside it, a second picture at
once refused `rate`, and where it is not served it is refused unrun; a
look's preload never loads its model; the switch reads `,activity` and
refuses it twice, alone or after `off`; from the Store only with
`,activity`, by path only beside the detector's; the product units' line
asks for it.

### `asd_visual` and `asd_audio`: Light-ASD's encoders on the same socket (#9157, on in the product since its switch-on)

With `,asd` in `PAI_EYES_NPU` (`on,mesh,print,asd`; the eyes take the same
line), the two models from the Store as the others come, each in its own
op's folder (`asd_visual/<board>/`, `asd_audio/<board>/`; manifests' heads
`light-asd-visual` and `light-asd-audio`), or for development with
`--faces-asd-visual-model PATH --faces-asd-audio-model PATH` (both, beside
`--faces-socket` and `--faces-model`; one alone, or either without them, is
refused at start), the `faces` socket also answers Light-ASD's two encoders.
The eyes ask them once a second of a heard line, the visual one for each of
up to two near faces, and run the model's GRUs and classifier on the CPU
(the contract between pai-npu, pai-voice and pai-eyes:
`data/attention-climb-20261208/ASD-CONTRACT.md` in the vision evals; the
design and its measures beside it, `ASD-NPU.md`). The product's units ask
them from the Store (`,asd` in both); **the Store's `asd_visual/` and
`asd_audio/` must be published before the switch-on is promoted.** Without
them pai-npu backs off, the eyes' reads fail, and the eyes' SPAN reads as
without it once the reads are lost (eyes.md, `asd::READS_LOST_AFTER_US`).

- **The models, pinned** (converted with ACUITY, int16 dynamic fixed point
  inside; `models/training/npu-yunet/convert_asd.sh`). Their weights are Light-ASD's AVA
  weights fine-tuned on 14 AMI meetings cut the way the lamp cuts frames
  (9 Dec; `models/training/npu-yunet/asd/README.md`). On the lamp's replay, at bars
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
    pai-eyes keeps, not this op (#9827, `asd::HEAD_SHA256` and
    `asd::ASD_BAR`):
    - the head, `asd_head_f32.bin`, 793,624 bytes, SHA-256
      `20080c028d185a3ffeb83d31c4e9d20ff146a2c34b07637a6f0d1ec3f0065bcd`.
      The 2-meeting fine-tune's head (`72090f9e…`) beside these encoders
      scores wrong with no error, so pai-eyes refuses any head but the
      pinned one;
    - the bar 0.4: a second reads speaking with half its frames over it.
      It was picked on validation only; bar 0, gated, catches 80.5 and
      81.7% (527 of 655 and 585 of 716) at 4.1 and 4.4% false (105 of 2,535
      and 148 of 3,334), in the same `per-second-counts.txt`.
- **Their inputs are one int16 tensor each, not a frame** (`engine::Input`
  with `raw`; an app's model of such an input is refused at its load). The
  eyes send f32 values; pai-npu makes each the model's int16 at its fixed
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
  peer check (`pai-eyes.service` alone), privacy rule and framing as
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
- **The pinned files on lamp-6baf's NPU** (9 Dec 05:05, `vpm_run`, the
  same 12 one-second chunks of AMI's held-out IS1009a, 6 talking and 6
  silent): against the Mac's ONNX of the same weights, features within
  cosine 0.9999998 (visual and audio), the speaking score within 0.0013 and
  0 of 300 frames on the other side of bar 0 or of bar 0.4 (the nearest
  scores 0.043 and 0.03 from them); the visual run 299 ms at the
  median (354 ms p95), the audio run 2.1 ms, as the earlier weights took
  (298 ms and 2.1 ms).
- **Measured on lamp-6baf through this socket, with the AVA weights** (8 Dec, this build's
  pai-npu with both models by path, on its own sockets and bus in
  `/var/tmp`, the asker in `pai-eyes.service`'s cgroup; the running units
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

### `gaze`: the eyes' gaze model on the same socket (#10529, on in the product)

With `,gaze` in `PAI_EYES_NPU` (its model from the Store's `gaze/<board>/`
folder), or `--faces-gaze-model PATH` beside `--faces-model` for
development, the faces socket also answers `gaze`: ptgaze's ETH-XGaze
ResNet-18 (trained on ETH-XGaze, CC BY-NC-SA 4.0, used under the product
owner's direction of 16 Dec to set licences aside for now), for whether a
face looks at the lamp (eyes.md, "Whether a face looks at the lamp"). The
Store has no `gaze/` folder: Backend won't publish the model (#8964,
c7768224324). So on a product lamp pai-npu answers `gaze` `busy` or
`unavailable`, and the eyes read the mesh alone (`gaze::Blend` without the
model's answer); the model runs only where it is given by path.

- **The model, pinned:** `xgaze_resnet18_224_uint8.nb`, 7,375,528 bytes,
  SHA-256 `fb24973a8adda212b4027b7d86856c4f615979e58930bb1a86d5a956c91ed31f`,
  uint8 asymmetric affine, a pre-process node doing ImageNet's mean and
  standard deviation on the patch's bytes; its manifest's head is
  `eth-xgaze-resnet18` (`models/training/npu-yunet/gaze/`).
- **The ask:** `{"op":"gaze","width":224,"height":224,"layout":"rgb_interleaved","bytes":150528}`
  and the face's patch as `pai_eyes::gaze::patch` cuts it from the frame:
  red, green and blue bytes, interleaved, the face normalised as ETH-XGaze
  takes one (a camera looking straight at its centre, 0.6 m away, focal 960
  on 224). **The answer:** `{"ok":true,"op":"gaze","shape":[1,2],"bytes":8}`
  and two little-endian f32, the gaze's pitch and yaw in radians in the
  patch's own camera, `(0, 0)` straight into it: plain bytes in and two
  numbers out.
- **The same rules as `faces`:** only pai-eyes, the privacy rule before and
  after the run, one thread and one frame in flight, the watchdog. **Its own
  heat budget:** one patch each 200 ms at `ok` (under the looks' 250 ms, so
  a look's jitter never meets it), 1 s at `warm` and 4 s at `hot`; the
  eyes' gaze thread asks one after a look for its largest face
  (eyes.md, "Whether a face looks at the lamp"), and with no answer reads
  its gaze from the mesh alone, never on the CPU.
- **Loaded beside the looks:** `gaze` and `gaze_mesh` are asked beside the
  looks, not by them (`Spec::aside`), so their models are loaded on a
  thread of their own (`faces-aside`), as the socket starts and again
  whenever an ask finds one not loaded (a Store model fetched later, a
  load that failed), never on the socket's thread: a load of about a
  second never holds a look's `faces`, `mesh` or `print`. Until it is
  loaded their asks are `busy` (`retry_ms` 1000) while its load or Store
  fetch is under way or due, which the eyes' breakers never count, so a
  pai-npu restart with a face in view doesn't keep the gaze off; and
  `unavailable` after a load or fetch failed, until it is tried again. Its
  own watchdog clock ends a load past its deadline as the socket's does.
  The runs themselves stay on the socket's thread, one ask at a time: on
  a thread of their own they would hold the NPU while a look's `faces`
  came, and a look never waits for the NPU (`busy`, the CPU's look). The
  eyes end every gaze ask by 200 ms after its look began instead (eyes.md).
- **`gaze_mesh`, the gaze's mesh:** with `,gaze` beside `,mesh` (or
  `--faces-gaze-model` beside `--faces-mesh-model`) the socket also answers
  `gaze_mesh`: `mesh`'s crop, answer, model and Store folder under its own
  op, for the face the eyes cut from the frame at its own size for the gaze
  (`{"op":"gaze_mesh","width":256,"height":256,"layout":"rgb_interleaved","bytes":196608}`).
  It has its own net and its own budget, one crop each 200 ms, 1 s and 4 s,
  so the gaze never spends the mouth's `mesh` budget (50, 125 and 500 ms).
  A Store model comes through the mesh's own fetch and kept file.
- **Measured** on lamp-6baf, 15 Dec, by `vpm_run` (lamp-vision-evals
  `data/look-at-lamp-20261215/npu/run.sh`, 20 generated faces' patches, 200
  loops): 2.88 ms p50 and 3.49 p95 a run, within 0.71 degrees of the float
  model. The int16 conversion took 8.50 ms (10.07 p95), within 0.11 degrees:
  uint8 is pinned for the NPU's time beside the faces, mesh, print and
  Light-ASD. In ACUITY's simulation of 140 held-out patches uint8 was within
  0.9 degrees at p95 and 6.6 at worst; adding those errors to MPIIFaceGaze's
  reads moved the fused reader's score at the desk from 88.3% to 88.2%.

### `palm` and `hand`: the eyes' hands on the same socket (the gestures goal, on with `faces`)

The `faces` socket also answers `palm` and `hand`: MediaPipe's palm detector
and hand landmarks (OpenCV Zoo's 2023feb conversions, Apache-2.0; the PM
cleared these two `.nb` files for the Store on 16 Dec, #8964 c7758865118
item 3, and their int16 fixed points were calibrated on HaGRID stills, whose
terms allow commercial use: `models/training/npu-yunet/hands/README.md`), the eyes'
hands for `humans/gestures` and `humans/hands/tracked` (eyes.md,
"Gestures"). No switch of their own: they are served wherever `faces` is (the
product, their models from the Store's `palm/<board>/` and `hand/<board>/`
folders), or with `--faces-palm-model PATH` and `--faces-hand-model PATH`,
both or neither, files copied by hand, wherever `faces` is served, its other
models by path or from the Store (development, and a lamp check before the
Store serves them).

- **The models, pinned:** `palm_detection_mediapipe_2023feb_192_int16.nb`,
  1,751,616 bytes, SHA-256
  `d01a969efdc5e75307bf46f28d976abfb96ee499ada5db7bbb8f4fe7e26b9623`, and
  `handpose_estimation_mediapipe_2023feb_224_int16.nb`, 1,858,400 bytes,
  SHA-256 `d98b4db2a61cd36be36a75fce9075d077c09161122d17603e177ccb8a0054da3`
  (`faces::PALM_MODEL_*`, `faces::HAND_MODEL_*`): int16 dynamic fixed
  point, converted and checked against the float models with the mesh's
  recipe (`models/training/npu-yunet/convert_hands.sh`; the record is
  `models/training/npu-yunet/hands/README.md`, and the commands are that
  folder's README, "The hands").
  Each needed one change the NPU's own fault called for, exact in float: in
  the palm detector each 1x1 convolution moved before its bilinear resize
  (the `.nb` dropped the PRelu between them, 3 palms of 83 found), and in the
  hand landmarks the global average pool made a depthwise convolution of
  1/49 weights (the NPU's mean was 0.49% high, 0.7 px on the points). On 100
  held-out inputs each in Vivante's simulator of the `.nb`: the palm
  detector found all 83 palms the float model found, none extra, box IoU
  0.9979 mean (0.9907 least), points 0.019 px mean and 0.156 px most (of
  192); the hand landmarks 0.114 px mean, 0.472 px p95 and 2.13 px most (of
  224), presence within 0.011, and the fingers' rules the same on 100 of
  100 (the report, `check_report.md`, is attached to the pre-release
  `lampos-rows-10791`). Not yet measured on a lamp. Checked at each load, loaded at start
  beside YuNet, and kept. Until the Store serves them, the asks are answered
  `unavailable` and the eyes have no hands (no CPU fallback, below).
- **Their inputs:** one u8 tensor each, `[1, 192, 192, 3]` and
  `[1, 224, 224, 3]`, red, green and blue interleaved, 0 to 255, the
  normalisation (a division by 255) baked into the `.nb`: the palm
  detector's square as `pai_eyes::hands::palm_input` cuts it from the
  look's frame, and a hand's crop, turned upright from its palm, as
  `hands::HandCrop::input` cuts it. A model of any other input is refused at
  its load.
- **The asks and the answers:** `{"op":"palm","width":192,"height":192,"layout":"rgb_interleaved","bytes":110592}`
  then the bytes, answered as `faces` is with its two raw outputs, the 2016
  anchors' 18 numbers (a box and seven points each, from the anchor;
  `[1, 2016, 18]`, int16, fl 7) and their score logits (`[1, 2016, 1]`, fl
  10); `{"op":"hand","width":224,"height":224,"layout":"rgb_interleaved","bytes":150528}`
  then the bytes, answered with the 21 points' 63 numbers in the crop's
  pixels (`[1, 63]`, fl 7), how sure it is of a hand and which hand (each
  `[1, 1]`, fl 15, a probability). The eyes decode both
  (`hands::decode_palms`, `hands::decode_hand`): pai-npu stays a runner.
  Without `faces` served, nothing of them runs; `palm` or `hand` asked of a
  socket that doesn't serve them is refused `bad_request` ("not served
  here").
- **The same rules as `faces`:** only pai-eyes, the privacy rule before and
  after the run, one thread and one frame in flight, the watchdog. **Their
  own heat budget,** each: two runs each 250 ms at `ok`, 500 ms at `warm`
  and 2 s at `hot` (the eyes look at most four times a second, for at most
  two places and two hands, and only while someone is near). At `hot` that
  is fewer runs than a gesture's looks, so no gesture is said while the
  lamp is hot (eyes.md, "Gestures").

### When the NPU doesn't work (`faces`, `mesh`, `print`, `gaze`, `palm`, `hand`, `asd_visual`, `asd_audio`, `expression`, `activity`)

The eyes fall back to their CPU models for every op and every failure
(eyes.md, "When the NPU doesn't work", for the eyes' side, their breaker
and its journal lines), but those that have no CPU path. A failed `palm`
or `hand` ask leaves that look without hands, behind the same kind of
breaker. For `expression` the seems read is Blendshape V2's alone; for
`activity` there is no read at all, and nothing goes on `humans/doing_now`.
These two each have their own breaker, opening after 3 failures, for 5
minutes each time while pai-npu answers `unavailable`
(`EXPRESSION_COOL_OFF`, `ACTIVITY_COOL_OFF`) and 30 s for any other
failure, a refusal kept at each try said once (eyes.md, "The mood" and
"The activity read"). The table gives pai-npu's side of each failure.

| What fails | What pai-npu does | What the eyes do | How long |
|---|---|---|---|
| pai-npu stopped or `PAI_NPU` off | no socket: systemd removes `/run/pai-npu` as it stops | CPU at once; the breaker opens after 3 failures | nothing a look |
| pai-npu hung | nothing; its watchdog ends a run or load past its deadline (2 s, `RUN_DEADLINE`), and systemd restarts it (`Restart=on-failure`) | CPU after 150 ms; the breaker opens after 3 | 150 ms on 3 asks, then one each 30 s |
| a model missing or not the pinned one, or no `/dev/vipcore` | refuses `unavailable` at once, with `retry_ms`; tries the load again each 30 s | CPU; the breaker opens after 3 | nothing a look |
| the heat budget, a run under way, private | refuses `rate`, `busy` or `private` at once | CPU for that look; no breaker; with `on`, a look's `faces` refused `rate` with a wait of 40 ms or less waits it out and asks once more before the CPU's (`docs/eyes.md`, "Waiting out the pace") | nothing, or that wait |
| Light-ASD's visual encoder holding the NPU (about 0.3 s) | `busy` at once, `retry_ms` 50 | CPU for that look, no breaker | no queue |
| a value off an aligned face (not a number, more than 0.5 past 0 or 255) | refuses `bad_request` before any budget | CPU for that check | nothing |
| an op it does not serve (no `--faces-mesh-model`, `--faces-print-model`, `--faces-gaze-model` or `--faces-asd-visual-model`, or its token not in the switch; for `palm` and `hand`, faces by path without `--faces-palm-model` and `--faces-hand-model`) | refuses `bad_request` ("not served here") | CPU; the breaker opens after 3; for Light-ASD, the speaking read without it (#9796's rule); for `gaze`, the mesh's gaze alone; for `palm` and `hand`, no hands that look (no CPU path) | nothing |
| the gaze's model or the gaze's mesh not loaded yet (it loads on its own thread) | refuses `gaze` or `gaze_mesh` `busy` at once, `retry_ms` 1000, while its load or Store fetch is under way or due, nudging the aside thread to load it; `unavailable` after a load or fetch failed, until it is tried again | no gaze that look (`gaze_mesh`), or the mesh's gaze alone (`gaze`); `busy` never counts toward the gaze's own breakers, and 3 `unavailable` open them, never the look's | until loaded |
| the activity read: its model not yet fetched, or not the pinned one | refuses `unavailable` at once, with `retry_ms`; fetches it from the Store's `activity/` folder, and tries the load again each 30 s | no activity read; its breaker opens after 3, for 5 minutes each time, said once | nothing a look: it runs off the look |
| the activity read: a second picture inside its window (5 s at `ok`, 10 s `warm`, 30 s `hot`) or one already waiting | refuses `rate` or `busy` at once | no read this time; no breaker | nothing |
| the activity read: late (behind Light-ASD's encoders and the expression read), or its thread stopped | answers after the eyes' 900 ms, or refuses `unavailable` ("the activity read's thread has stopped") until pai-npu restarts | no read; the breaker opens after 3, for 30 s, or 5 minutes for `unavailable` | 900 ms of the activity thread, never a look |
| Light-ASD's own thread stopped (it panicked) | refuses its asks `unavailable` at once, with no `retry_ms`, never `busy`; the journal says `[pai-npu] faces: Light-ASD's thread has stopped: N of its ask(s) answered unavailable` at the first and each hundredth (`crates/npu/src/faces.rs`); looks, meshes and prints are served as before | a failed read, counted toward the op's breaker (open after 3); the speaking read without Light-ASD (#9796's rule); with `PAI_EYES_SPEAKING_SPAN`, its reads lost after 30 s | until pai-npu restarts |

### `pose` on the faces socket (the eyes' body in view)

The eyes' faces socket also answers `pose` (`faces::POSE_OP`), for their
`humans/bodies/tracked` ([eyes.md](eyes.md), "The body in view"): the ask
line `{"op":"pose","width":192,"height":192,"layout":"rgb_interleaved",
"bytes":110592}` and then MoveNet's input as the eyes fit it from a frame;
the answer, one line with `bytes` 0, the service's own `pose` answer
(`pose`: the person's `score` and 17 `keypoints` in the input's pixels, or
`null`; `model`; `ms`).

- **Never on the socket's thread:** its line is checked there (another
  shape is `bad_request`, a socket served without the service's `pose` is
  `unavailable`), then the ask is handed to a thread of its own,
  `faces-pose` (`faces::serve_posing`), which reads its bytes and runs it.
  One more may wait for that thread (`faces::POSE_QUEUE`); past that it is
  `busy` at once (`retry_ms` 100), and `unavailable` if the thread has
  stopped. One that waited 300 ms for the thread (`faces::POSE_STALE`) is
  dropped unread and unrun when its turn comes, unanswered: the eyes gave
  up on it at 300 ms, and its run would spend their rate and apps' share
  for nothing. A body can wait on the service (MoveNet's first load when
  someone comes, an app's run, a model swap): a look is never read or run
  behind it (`a_look_is_answered_at_once_while_a_slow_body_runs`: three
  looks answered under 150 ms while a body takes 800 ms, and the body
  waiting behind it dropped).
- **The service's own `pose`:** it is no slot of this socket; the input
  goes to the service's `pose` path (`Service::pose_rgb`, no JPEG to
  decode): the same Store model, privacy check before and after the run,
  watchdog and heat budget as an app's `pose`, as the client `eyes`, so at
  `ok` 15 a second at most, 5 at `warm` and 1 at `hot` (`rate` past that);
  the eyes ask with each look, 2 to 4 a second. Its runs share apps' `all`
  budget, 20 a second at `ok`, 6 at `warm` and 2 at `hot` among every
  client: an app asking often makes some of the eyes' runs `busy`, and the
  eyes' runs some of an app's (`the_eyes_fitted_picture_keeps_the_apps_rules`).
- **MoveNet on every lamp:** the eyes ask whenever someone may be at the
  lamp, so every lamp with the NPU's faces on fetches the Store's `pose`
  model at the first presence after it starts, not only one with a
  pose-using app; it is loaded at the first ask and let go 3 minutes after
  the last, then loaded again at the next (on the body's thread: no look
  waits for it).
- **Cost** on pai-npu's CPU, apart from MoveNet's run on the NPU (about
  6 ms): 0.54 ms a run on the Mac (`examples/pose_rgb_cost.rs`, the median
  of 2,000: the input copied, cut to MoveNet's input and its four maps
  decoded), so about 0.9 ms on the lamp at its 1.66 times the Mac's, 0.2 to
  0.4% of a core at the eyes' 2 to 4 a second. On lamp-6baf it was more:
  pai-npu's CPU over the presence kit's block went from 1.7% of a core to
  3.8% at the eyes' 2.0 a second (15 Dec, 18:37), about 10 ms of CPU a run,
  so most of it is outside what the example times (the NPU's run and its
  wait, the socket and the answer); not yet split.

Only pai-eyes may ask, as for every op of the socket.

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
  192x192 RGB bytes fed as they are, interleaved; its record, with the
  Store file's size and SHA-256, is
  `models/training/npu-yunet/movenet/README.md`), it stops before MoveNet's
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

- **When.** At the service's start, while `PAI_EYES_NPU` asks for them and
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

They are kept beside `pose`'s, in `/var/lib/pai-npu/models/faces/` and
`/var/lib/pai-npu/models/mesh/`, each with its manifest and signature,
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
units' one line becomes `PAI_EYES_NPU=on,mesh,print`. The reset already
wipes `models/print/` with the rest.

**The CPU stays the fallback, always** (the person's rule, 5 Dec). The eyes'
CPU models stay in the image, placed by install from `models.json` and
passed on the eyes' line (`--model`, `--recogniser`, `--mouth-model`),
whatever the switch; and the eyes' unit names pai-npu nowhere, so nothing
waits for it, starts or stops with it
(`the_eyes_keep_their_cpu_models_and_never_depend_on_lamp_npu`). A Store
fetch that fails, hangs or offers another SHA-256 runs on its own thread
and leaves no model: each ask meanwhile is refused at once (`unavailable`),
and the eyes use the CPU for that look. No NPU (no `/dev/vipcore`), a load
that fails, pai-npu stopped or switched off: no socket or a refusal, and
the same. The one wait is the eyes' own 150 ms bound on an ask, while
pai-npu loads a model it has just fetched (about a second, once).

In the Store, a model is three files under `<base>/<op>/<board>/`:
`lamp-model.json` (format 1, kind `npu-model`: `id`, `op`, `head`, `board`,
`file`, `size`, `sha256`, `licence`), `lamp-model.sig` and the model file.
In order, and nothing is written before the last step
(`crates/npu/src/model.rs`):

1. The base is https on the pinned Store host (`--models-url` on
   `--models-host` exactly: no other host, no user, no port of its own);
   `pai_update::fetch`'s client follows redirects only to https.
2. The manifest (at most 4 KiB) and its signature are fetched into memory.
   The signature is checked before the manifest is read, with the Store's
   keys as the image ships them (`pai_skills::package::store_keys`: the
   build's `store-key.pub` in the skills folder, else the factory's), the
   same check and format as an app's `lamp-skill.sig`, never a key the
   manifest names.
3. The manifest is checked: this op, a head this build reads for it
   (`model::heads_for`), this board, a plain file name, at most 20 MiB, or
   32 MiB for Light-ASD's visual encoder, whose `.nb` is 24.6 MB, or
   155 MiB for the activity read's, whose `.nb` is 161.9 MB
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
(`/var/lib/pai-npu/models/pose.refused`, kept across restarts). Each try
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

`pai-npu pack --key-file KEY --model FILE --id ID --head HEAD --licence SPDX
[--op pose|faces|mesh|print|expression|activity|asd_visual|asd_audio] --out DIR` makes the three files on the Store's side,
signed as `pai-skills pack --key-file` signs a package.

**What the Store hosts** (read from it on 5 Dec 2026): `pose`'s MoveNet
(`movenet-lightning-i16-1`, Apache-2.0); no AGPL model is served to lamps at
all (the first builder's third rule). The eyes' `faces`, `mesh` and `print`
folders are not published yet: the Store's signing and publishing are its owner's
(backend3, the Store's cloud side), for #8964. Until they are, a lamp with
`PAI_EYES_NPU` on is answered "the Store has no lamp-model.json" at each
try, 30 s to 30 minutes apart, and the eyes keep the CPU's detector and
mesh.

## Removal and reset

When the last pose-using app is removed, the model stays: it is a few MB,
and the next app or ask uses it without a download. The eyes' models stay
too when `PAI_EYES_NPU` is turned off (2.3 MB for `faces` and `mesh`, 16 MB
more with the print), and are used again with no download when it is
turned on. A reset wipes them all with the
service's state, `/var/lib/pai-npu` (setup.md): its `models/pose/`,
`models/faces/` and `models/mesh/`, each with its manifest and signature,
and `pose.refused`. None of them holds anything of a person.

## The product unit

`deploy/product/pai-npu.service`: installed and enabled on every lamp, as
`pai` in `pai-parts.slice`, under the keeper, its state in
`/var/lib/pai-npu` (0700) and its socket in `/run/pai-npu` (0700),
`/dev/vipcore` its only device (`DevicePolicy=closed`). The device is the
`video` group's, 0660, by the image's udev rule
(`robots/lamp/rootfs/etc/udev/rules.d/99-lamp-device.rules`), and the unit
adds `SupplementaryGroups=video`, so `pai` opens it. An update reloads
udev's rules but triggers nothing, so the rule applies from the next boot.
**Not yet run as the product unit**: the lamp-0c89 runs were as the normal
user, from a temporary folder. It sets `PAI_NPU=on`, as `pai-npu.service` does (the first
builder's DEFAULT-ON of 20 Nov, on the coach set's ROW), and the Store's
host, `--models-url https://cdn.autonomous.ai/production/skills-store/npu-models`
on `--models-host cdn.autonomous.ai` (Backend3's, 20 Nov): the pose model is
read from `…/pose/VIP9000NANODI_PID0X1000003B/` (`lamp-model.json`,
`lamp-model.sig`, `movenet_lightning_i16.nb`). With `PAI_NPU` unset (a
drop-in that clears it), `serve` idles and touches nothing: no socket, no
file, no NPU, no network.

Since #8964's delivery it also gives `--faces-socket /run/pai-npu/faces.sock`
and no model by path, and both units set
`Environment=PAI_EYES_NPU=on,mesh,print,asd,gaze,expression,activity`, the
same line (`on,mesh,print` since #9746, `,asd` since #9157's switch-on,
`,gaze` since #10529's, `,expression` since #1671's, `,activity` since
#10529's activity read)
(`the_product_units_turn_the_faces_on_in_both_with_every_model_from_the_store`
in `crates/npu/tests/faces.rs`): pai-npu fetches the pinned models from the
Store's `faces/`, `mesh/`, `print/`, `asd_visual/`, `asd_audio/`, `gaze/`,
`expression/` and `activity/` folders, and `palm/` and `hand/` with `faces` (no token of their own), and serves the
socket, and the eyes ask it. A drop-in with `PAI_EYES_NPU=off` (or the line cleared) in both
units turns it off: no second socket, no fetch, no file. Off in pai-eyes
alone, nobody asks the socket; off in pai-npu alone, the eyes find no socket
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
