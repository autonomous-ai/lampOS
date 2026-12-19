# The virtual lamp: a lamp that runs on a desktop

> The updater `lamp-update` keeps its original program name, paths and settings.

Design for the first builder's yes, by sim-1 and sim-2. Built since: `pai-sim`, the twin and the SDK path run (`crates/sim/README.md` says what is there and what is not); this page keeps the design and its open questions.

Goal: a lamp that runs on a desktop, looks and moves like the real one, and is
indistinguishable to the SDK (Python, JS) and pai-mcp.

## CI for robots with fewer parts

Run the same test as **lampOS robots beyond the lamp** from the repository root:

```sh
docker buildx build --load --target robot-test -f os/tools/virtual-lamp/Dockerfile -t lampos-robot:test .
docker run --rm --init --network none lampos-robot:test
```

The [fixture](../tools/virtual-lamp/robot/voice-ears/robot.toml) declares voice and ears.
Its [ROBOT.md](../tools/virtual-lamp/robot/voice-ears/ROBOT.md) describes those parts.
The test stages empty markers from the installed robot reader and uses
`systemd-analyze condition` on the product units' hardware triggers. Voice,
name, Phonon and ears must be selected. The container supervises processes
directly, without running systemd or installing a product release.

The health service starts with all eight hardware candidates. Before any
audio reports arrive, only voice and ears may be missing. Both must then
report OK. The simulator feeds silence to the real ears service and checks
`ears/level`. The test compares the skills CLI with every bundled manifest
and checks the running service's tools. A question goes to the offline
think stand-in and its answer to the simulator's say socket. The test
checks `voice/line` and spoken completion with the speaker silent. It tests
neither recognition nor acoustic quality. The published images and the
full lamp's hardware smoke test do not use this target.

## Decided by the first builder (PM), 10 Nov 17:20, on #5385
- The body is the real `pai-body` on a simulated servo bus (a small crate, `crates/sim`), not a
  copy of the body core in pai-sim: one body, no second copy to drift. `pai-body`'s runtime
  was made portable (so macOS runs it) in ten's crate: #6931, #6953, #6965.
- First step: Linux only, the `pai-sim` skeleton, the sockets and the twin. macOS after.
- The test is the conformance script (the SDK's tour steps against the fake, the sim and a real lamp).
- The design is yes; open the first PR. Questions 3 to 10 were not answered one by one: the
  answers assumed in the code are marked in section 8.

## 1. Principle
The SDK, pai-mcp and the SDK examples/tests run UNCHANGED, no "sim mode": the virtual
lamp answers the same protocol (control.schema.json), events, refusals, limits and
timings. Everything the developer can observe on the wire must come from the same code
as on a real lamp, so: run the real lampOS parts on the desktop wherever they build
(pai-control, msgs, bus, ring logic, body logic), and replace ONLY the hardware edge.

## 2. What runs where 
The seam is already there: `pai-control` (the real protocol server, WebSocket+TLS :7731,
pairing, grants, leases, rates, refusals) touches the rest of the lamp ONLY through Unix
datagram sockets and the bus directory, never hardware. Its flags: `--mood-socket` (body
gesture/move), `--lease-socket` (body lease, look), `--say-socket` (voice say/sound/stop/
turn/listen), `--actions-socket` (volume), `--bus-root` (events in, `light/request` out),
`--camera-image-folder` (camera: the eyes' `camera/image` frames, their file read from that folder), `--manage-socket` (skills).
- Real, unchanged, on the host: `pai-control`, `pai-bus`, `pai-msgs`, `pai-ipc`
  (Linux+macOS; the bus is Unix datagrams + hard links, so NOT native Windows: WSL/container
  or a later bus port).
- Real body logic: `pai-body` (limits, caps, gestures, lease, `body/joint_states`, refusals), with a real V1 lamp's reach: its own reach map (written by pai-sim, the V1 map with the virtual lamp's frame), the app's reach and 75c9's stored servo spans around the virtual lamp's home (`crates/sim/README.md`).
  Its core `MotorControl<P: BusPort, C: Clock>` is generic over a 3-method `BusPort`; its
  supervised runtime (runtime/native, linux/motion.rs, worker) is Linux-only. Two ways:
  (b) Linux v1: a simulated STS3215 servo (packets in docs/hardware-contract.md) on a pty,
  the real `pai-body` binary pointed at it with `--device`: zero body changes;
  (a) portable: our own `BusPort` + clock behind the core, which needs the supervisor/
  channels made non-Linux. Recommend (b) first, (a) if macOS needs it (open question 1).
- One new process, `pai-sim` (ours), is the hardware edge and owns the rest:
  servo simulator (above); light: reads `light/request`, applies the ring's real ceiling and
  quiet-hours policy (reuse `pai-ring` encoding/limits), keeps 32 pixels; voice stand-in on
  the say socket (answers say/sound/stop with the same `done` outcomes, speaks via host TTS
  or plays the clip, publishes `voice/state`, `speaker/volume`); `camera/image` + frames
  from the host webcam; `mic1/audio` from the host mic; fakes for presence/hand topics
  (`humans/faces/tracked`, `humans/hands/tracked`) from the twin's buttons in v1.
  It also says `room/presence` as pai-eyes does (once a second; someone while `DIR/people` is 1 or more or a line was
  heard on `voice/heard`, each counted from when it was heard, and for 20 s after; a voice that stopped renews
  nothing), and pai-body runs with the product's presence: a
  standing lamp stays up while someone is there and makes its own small shifts every 20-60 s, instead of folding
  90 s after the last request. pai-body also gets `--gaze-socket DIR/gaze.sock --gaze 428,341` (the MuJoCo head
  camera's turn) and the product's default gaze: only the MuJoCo world sends faces there, and so does a skill's look
  at a face (pai-skills runs as no `pai-skills.service` here, so the body could not name it on `body/gaze_command`;
  it goes on this socket, #10709); the body turns to one only while the lamp listens or speaks. With `--real-voice`, the voice gets `PAI_BODY_MOOD_SOCKET=DIR/mood.sock`
  (as the product routes it), so the body listens and speaks with it and the gaze can turn. The voice's ring eye (its
  breath and blink) is not in the sim: its worker writes only to the ring's SPI device, so pai-sim never starts it
  (no `--ring-channel-ceiling`, no `PAI_RING_EYE`).
  The 3D view needs no feed of its own: it is the JS SDK's twin, a program paired like any other (section 3). Real eyes/ears (face, hand, sound-class models
  in `models/`) can run on the host feeds later; v1 does not need them for the protocol.
- Senses the developer kit's programs listen to (`crates/sim/src/senses.rs`), with no model and no microphone:
  `ears/level` ten a second (a quiet room at -55 dBFS, `own_voice` while the lamp speaks and half a second after;
  not said with `--real-voice`, whose microphone is real); `pai-sim clap DIR` is one loud tenth there and one short
  `ears/sudden` (with `--real-voice` only the latter; two given at once are two, a quiet tenth apart); `room/activity` once a second and at
  once on a change, from the `people` count (`away` or `at_desk`, never leaning in or head down; a gap under 120 s
  keeps the sitting); `room/stood_up` once, 2 s after the last one left (no side); `pai-sim sat MINUTES DIR`
  makes this sitting that old. A program that senses these has not been tried on a real room.
- The stand-in voice (`crates/sim/src/voice.rs`, only where the real voice does not run) says `voice/state`
  (`speaking` while it plays, else `resting`), each word-for-word line on `voice/line`, and a `voice/privacy` lease
  every 10 ms saying the lamp is not private.
- A MuJoCo body (`pai-sim run DIR --mujoco SOCKET`, `crates/sim/src/mujoco.rs`, off unless given): the five
  simulated servos keep their registers, goals and speed caps, and after each step take their present position
  and load from a MuJoCo world (`tools/mujoco`) listening on SOCKET. So the real `pai-body` reads what the
  physics did: a joint held by the desk or a hand shows as one. One JSON line each way, about 50 a second, in
  servo order (ids 1 to 5: base yaw, shoulder, elbow, head roll, head pitch):
  - pai-sim sends `{"goals": [5 counts], "torque": [5 bools], "camera": bool}`, where `goals` is each servo's target: the step its own profile (speed cap, acceleration, stored range) takes it to, at most 60 counts ahead of the world's joint, not the bare goal register;
  - the world answers `{"positions": [5 counts], "loads": [5, 0.1% of the drive]}`.
  - `camera` says whether the eyes want a picture. With `--mujoco`, pai-sim does not open the host's camera; the
    world writes its head camera's render to `DIR/sight.jpg` (pai-sim's own picture file, which its stand-in eyes say on `camera/image`)
    while it is wanted.
  - With no answer for 500 ms (`mujoco::FRESH`: the world answers in a few ms; a late answer means pai-sim's own link thread was starved), the servos follow pai-sim's own model again, and pai-sim says
    so once in its log. A late answer is waited for on the same link; the link is dropped only when the world
    ends it, on a real error, or when no whole answer has come 2 s after the ask (`mujoco::SILENT`, however its
    bytes trickle in), and is then made again at once. With no
    world there, pai-sim tries the socket every second, and says once when the world answers.
  - `--mujoco-world W --mujoco-python PY` (what `tools/native-sim.sh --mujoco` gives) has pai-sim start and watch the world
    itself; if it does not come up or ends, the lamp runs with its own model. With a world and `--kit`, a program listening to
    `camera/jpeg` makes the head draw with no `--camera`.
  - Product lamps never see this: it is pai-sim's flag, and no product unit runs pai-sim.
- v1 left the real `pai-voice` out. Since: with a relay key it runs, a browser or the host its
  microphone and speaker; with none, Phonon or a stand-in speaks `say`.

## 3. The 3D view
Spike result (10 Nov 16:10, throwaway): lamp.glb loads in three.js (GLTFLoader) and the five
bones move from a joint list with the rule below; headless Chrome renders it (the whole lamp,
base to head, fits in a 0.45 m box). Nothing new needs modelling.
- Model: `robots/lamp/hardware/cad/glb/lamp.glb` (22 MB; one skinned armature, bones base_yaw,
  base_pitch, elbow_pitch, wrist_pitch, wrist_roll; static 0_base). The viewer loads it from
  the repo file, it is not copied or committed twice.
- Kinematics: `os/docs/lamp.model.json` (bone, axis, sign, zero_deg per joint, already in
  the repo with copies in both SDKs). Rule: bone.quaternion = rest_quat * axisAngle(axis,
  sign*(deg - zero_deg)). The viewer does NO limiting, easing or clamping: the numbers come
  from the body, so ranges, speed, acceleration and refusals are the body's.
- Reuse, don't rebuild: `os/tools/sim-control/examples/twin/` (eighth's #4564) already is
  this viewer: a three.js page that loads lamp.glb, applies the rule above from the SDK's
  `body.state` event (12.5/s, eased in the page), shows the light's colour as a glow, has joint
  sliders that send `joints` under a body lease, a "Calibrate" panel that sets each joint's zero
  and sign against a real lamp (for lamp.model.json), and a token + origin guard on localhost.
  It talks to the lamp through the SDK, so the virtual lamp needs NO view feed of its own:
  `node examples/twin/server.js` against pai-sim is the 3D view, and it doubles as an SDK
  conformance test. Our view work is additions, upstream into the twin (eighth owns it, ask first):
  (1) the real 32 pixels (no state or event carries them today: `get light.shows` and `body.state`'s
  light are only {on, colour, level}; v1 shows one colour like the twin does; for 32 pixels we propose
  to the first builder an additive `shows.pixels` (hex x32, from `light/drawn`) in `get light` and
  `body.state`, question 10, not a back door), (2) private/speaking/
  listening indicators from events the SDK already has, (3) touch/face/hand inputs back to the
  lamp (later), (4) a desktop window around it, (5) three.js vendored (it imports from unpkg
  today) so the app works offline.
  Today pai-control takes `joints` for yaw and pitch only (roll/shoulder/elbow refused until the
  body's goal stream): the sim inherits whatever the real pai-control does, which is the point.
- Joint degrees: whatever `body.state` carries (the body's own, through its calibration);
  per-lamp ranges come from the lamp config (question 7), never from the view.
- Light ring: the twin's glow becomes 32 emissive points on the head's opening (the glb has no
  ring mesh and generic mesh names, so the circle is found by eye once and stored: centre,
  normal, radius in the head bone's frame), coloured by the ring's 32 pixels.
- Window: v1 a browser tab (`pai-sim` starts the twin server and opens the browser). Later a small
  desktop shell (Tauri, or a Rust webview) with the same page; native window = packaging only.
- Tech: the twin's own (plain JS ES modules + three.js); JS is already in the repo.
- Risks found: (1) lamp.model.json says zero and sign are CAD guesses "until measured on a lamp":
  the sign of shoulder/elbow must be checked (the pitch's -1 is measured: lamp-52e6's folded head met its base at 2,010 counts, 18 Nov) against a real lamp's pose (a [hand-off] with
  eyes.sh on lamp-75c9: command a pose, compare its photo with the render); until then the
  view could fold the wrong way for a joint. (2) How far the model moves depends on the body
  config copied for the virtual lamp (question 7): the dev lamps now give apps about 90% of their
  range, a smaller range moves the model little, and the view offers an exaggeration slider
  (display only) so a small move can be seen.

## 4. Host camera / mic / speaker 
All three plug in at the bus, so the real consumers (pai-control's `camera.snapshot/
stream`, `microphone.stream`, privacy rules) run on them unchanged.
- Camera: `pai-sim` captures the host webcam (v1: Linux V4L2 via the existing `pai-camera`
  Linux backend, macOS AVFoundation, through one small capture helper; or ffmpeg as a child
  process, which is one code path for all OSes) into pai-sim's own picture file (`DIR/sight.jpg`;
  the MuJoCo head camera and the page's camera write there too), and pai-sim's stand-in eyes
  (`crates/sim/src/eyes.rs`) do what eyes does at the edge (#10152): each new picture, whole and at most
  a second old, is written to the eyes' file under the lamp's own `/run`
  (`DIR/run/pai-eyes-image/camera.jpg`, beside it and renamed over it, 0640) and said on
  `camera/image` by `eyes`. Every reader takes its pictures from that topic and nothing reads
  `DIR/sight.jpg` but the stand-in eyes: pai-control is given their folder
  (`--camera-image-folder DIR/run/pai-eyes-image`, made before it starts) and takes a snapshot's
  frame and a stream's frames from it as on a lamp (control.md, "The camera"), the real voice its
  look, the developer kit's bridge `camera/jpeg` (`DIR/kit-run/pai-eyes-image` leads to the same
  folder; it reads only while the kit's switch pai-sim gives it, pai-control's
  `--kit-flag DIR/kit-switch/on/developer.conf`, is on and the lamp is not private, and sends a frame
  only within a second of the ring stand-in saying it drew the bridge's camera mark, `bridge:camera`,
  as it says for every asker's). The stand-in eyes run on every pai-sim lamp, and say a frame only while a permission to
  see is in force: the real voice's yes on their socket, a client's camera mark on the ring
  (`--camera`, `--page`), `--camera=always`, or a kit program reading `camera/jpeg` (the bridge's
  `PAI_BRIDGE_CAMERA_WANTED` file, with `--kit` and `--page`, a MuJoCo head camera or no camera
  asked for; the container's `PAI_SIM_CAMERA_WANTED`). Without one nothing is written or said, and
  the file goes the moment it ends. pai-control already refuses the camera while private. Pictures with
  people: local only, never committed. The camera is off unless `--camera=always` or `--camera`
  is given. `--camera=always` keeps it open for the lamp's whole life, as the eyes' is (the host's
  camera light stays on). `--camera` opens it only while a computer's camera mark (or, with `--kit`,
  the bridge's while a kit program reads `camera/jpeg`) is on the ring
  (closed about 10 to 11.5 s after the last: a mark counts for 1.5 s after it was drawn, then the
  camera's own 10 s hold), so the host's camera light means someone is looking. That needed one
  change in pai-control's own `camera.rs`: it looked for a picture before it asked the ring for the
  mark, so a closed camera could never be asked to open. The change is
  `--camera-opens-on-demand` (#6095), off by default so real lamps behave as before; pai-sim
  passes it with `--camera`. Each picture still goes to a computer only while the ring shows the
  camera's mark.
- The kit's test card (`--kit` with no camera asked for: no `--camera`, `--camera=always` or MuJoCo
  head camera; with `--page`, while no page holds a camera): `lm sim`'s still test picture
  (`crates/sim/src/kit_stand_ins.rs`), said by the stand-in eyes on `camera/image` as their own
  frame (source `eyes`, their file in `DIR/run/pai-eyes-image`, written beside it and renamed,
  its time the write's, twice a second) only while a kit program reads `camera/jpeg`, and removed
  the moment it stops. While the kit watches, the card is the simulated lamp's camera picture for
  every reader: pai-control's snapshot and stream and the voice's look get it as the kit does. The
  host's camera is not opened for it, and `DIR/sight.jpg` stays unwritten.
- Real faces (`--faces[=mouth,seems,who]`, with `--camera=always`, off unless asked for): the stand-in's one fixed
  face (people.rs) stays the default. With the flag, the lamp's own picture (`sight.jpg`, the host's webcam)
  is read about five times a second by the eyes' own code, as a lamp's eyes read their camera: YuNet finds the
  faces (CPU, pure Rust ONNX, on x86 and aarch64), and `humans/faces/tracked`, `room/presence` and
  `eyes/near` say what was found, with passing ids, yaw and `facing` from the five marks. `mouth` (the
  default with the flag) runs Face Mesh V2 on the largest face so each face's `speaking` is judged from its lips;
  `seems` adds Blendshape V2 on the near face, said on `humans/seems` at most every 2 s (it reads a person's
  expression, which a lamp reads only on its owner's yes: here the flag is the developer's own yes). The weights
  are not in the image or the repository: they are fetched once, on first use, into the lamp's folder
  (`models/`, or `--faces-models DIR`), from the same release URLs, sizes and SHA-256 the product pins in
  `deploy/product/models.json`, and kept only when those match (curl does the transfer). Without `who`, no
  picture, print or name is kept or said, and no face is recognised. `who` is its own word (no other implies it)
  and the only one that keeps anything about a person: it runs the eyes' SFace recogniser and print store behind
  `eyes/who` and `eyes/known` on the run's bus (#10152; the real voice, given `PAI_EYES_WHO_SOCKET` as its
  on-switch, asks there), so `remember_my_face`, `forget_my_face` and who is at the lamp work as on a lamp
  (`{"known":true}` is answered, and the voice's waits for who is known, as the eyes do, from memory alone). A print is kept only when the person asks the lamp to remember them, as the voice's consent
  rules require; it is 128 numbers, never a picture (no camera frame is written anywhere by this), in
  `DIR/faces/people.json` (0600) on the developer's own computer, and `pai-sim forget-faces DIR` removes
  every print and name with one command. The speaker-bound, photo and visits asks of the product are not in the
  simulator. The MuJoCo person is a capsule and a head with no face on it, so a detector finds nothing in the head camera's picture
  (the flag says so at start): faces are found on the host's webcam (the plain body), never in the MuJoCo room. The
  head does not follow a found face yet. A container has no webcam, so there the flag changes nothing useful.
- Real room sounds and the name follow the microphone (`--microphone`, or the page's with `--page`/`--page-audio`): when `pai-ears` and
  `pai-name` are beside pai-sim, it starts the product's own `pai-ears` (`--device bus:mic1`: YAMNet scores speech, music, laughter,
  door and footsteps on `ears/classes`) and the
  product's own `pai-name`
  (`--microphone mic1`, the unit's thresholds: "Hey Lamp" on `name/heard`, which the body turns to, see below). Both read the microphone off the bus (`mic1/audio`). Turning the microphone on is the developer's own yes to hearing their room
  and voice, said once at start, and kept as the yes the product's code asks for in the lamp's own folder
  (`DIR/consent/room-sounds.json`, mode 0600), never under `/var/lib`
  (pai-ears is told where by `PAI_EARS_ROOM_SOUNDS_FILE`, which it reads only with `--device bus:mic1`). The microphone lease is the voice's, as on a
  lamp (pai-ears' no-slide route): the real voice's when it runs, and with no key the stand-in voice's, which says exactly
  the same lease (no slide, permitted, renewed every 10 ms) and nothing more, so a keyless virtual lamp hears too. Their weights (about
  18 MB) are fetched once. None of these ends the lamp, and each is said in one line: a program that is not there (the container does
  not carry them yet), weights that cannot be fetched (offline, a proxy; start again to retry);
  a host microphone that cannot be read (none there, a refusal ffmpeg reports, no `ffmpeg`; with or without
  the two programs) leaves the lamp's microphone silent until the next start. On macOS a refused permission may give silence with
  no line (not tested, and nothing here detects it): if nothing is heard, check System Settings > Privacy > Microphone. Nothing is recorded: pai-ears keeps only its two-second
  classifier window in memory, no raw export (`PAI_BUS_AUDIO` is removed from both programs' environment even when the
  developer's shell has it on, and pai-ears refuses `bus:mic1` with it on), pai-name keeps no sound. While they run, pai-ears
  says `ears/level`, so the stand-in's level stops (a hand clap still tells `ears/sudden`). The weights (YAMNet's graph and
  its 14.9 MB data, and the name's three files) are fetched once, on first use, into `models/` by the product's own pins in
  `deploy/product/models.json` (size and SHA-256 kept or not kept, as for `--faces`).
  A call is answered as a lamp answers it: with them running the real pai-body is given `--look-at-name on` (the product
  unit's own flag, `deploy/product/pai-body.service`), so it turns to a fresh `name/heard` and takes the call as being spoken
  to for 2 s (`body.rs` `CALLED_FOR`), at most one call in 10 s; the real
  pai-expression already reads `name/heard`. With `--real-voice` the voice also gets the unit's switches for hearing a call
  (`real_voice.rs` `NAME_SWITCHES`: "Hey Lamp" at a line's start, a line within 20 s of the lamp's words, the name's near and
  second signs, and the other switches listed there, not the ones about naming people), read from the unit itself, so one the
  unit drops is not set, and a test fails when the unit gains a `PAI_NAME*` or `PAI_CALL_*` line that is neither listed nor left out. That keyed path is unit-tested only here (no key was used). The keyless
  stand-in voice has no call logic of its own and is given none: the body's turn is what a keyless lamp shows. Sleep wake by
  name is not wired (it needs the second microphone's sleep audio).
- Mic: capture host mic, resample to 16 kHz mono S16, 20 ms blocks (320 samples), publish
  `mic1/audio` as the ears do (`json+pcm`, 50/s). `microphone.stream` and `hear` then work.
  Needs the OS mic permission on macOS (one prompt); say so in the README.
- Speaker: `say` text -> host TTS (`say`/`espeak`/SAPI, or a TTS service later) and `sound`
  clips -> host audio out (cpal, already a workspace dep), with the voice's state and done
  events and the lamp's volume (`speaker/volume`) applied. Echo of the lamp's own voice
  into the host mic is the user's to manage in v1 (headphones), an AEC later.
- Privacy/mute: the viewer has a switch (private / camera off / mic off) that publishes the
  same privacy lease the voice does, so the grants and refusals match the real lamp.
- Packaging: capture via ffmpeg needs it installed; native helpers avoid that. Decide with
  the first builder (question 5).

## 5. Packaging
v1: Linux only: `pai-sim run DIR` starts everything from the lampOS binaries built for the host
(`crates/sim/README.md`). macOS: `pai-body`'s runtime is portable (#6931, #6953, #6965) and runs there; pai-sim's own side
builds and is tested on macOS arm64 since sim-3-P2 (13 Nov), what is missing there is in the README's
"Known gaps". Windows and a desktop shell (single installer) later.

### In a container (30 Nov, for a hackathon laptop that is a Mac)
**Two images (8 Dec).** The default build is **lite**: the lamp, its voice, the developer kit, the MuJoCo body and its camera, with the programs' symbols stripped. **Full** (`--build --full`, or `docker build --target full`) adds the lamp's own agent, OpenClaw, which only starts on a lamp with a relay key, and pai-mcp. On a lite lamp with a key the start says the agent is not in it.

`tools/virtual-lamp-docker.sh` runs the image built by `tools/virtual-lamp/Dockerfile` (the parts `pai-sim`, `pai-body`,
`pai-control`, `pai-skills`, `pai-actions`, `pai-schedule`, `pai-voice`, `pai-controls`, `pai-memory` and `pai-tasks` in release, Node, the SDK and the try-it page, the rigged CAD baked in so no Git LFS is needed):
one command on Docker Desktop (Apple silicon or Intel) or Linux, no 20 to 25 minute build on the laptop. `--build` compiles with one job per 3 GB of the memory Docker has (2 on Docker Desktop's default 6 GB, where 4 ran out of memory; at most 4); `LAMPOS_BUILD_JOBS=N` sets it. The door (7731, for
the SDK, pai-mcp and OpenClaw) and the page (8737) are published on the host's `127.0.0.1` only, so the lamp is not open to the
venue's network; inside the container the door listens on `0.0.0.0` (`--door-host`), because a loopback socket is not reachable
through `-p`. A program of yours pairs the way it pairs with a real lamp, `lamp pair CODE --pin PIN --host 127.0.0.1 --port 7731 [--name NAME]` (sdk/js/README.md): the
launcher prints that line once the lamp is up, `tools/virtual-lamp-docker.sh pair [--name N] [--grants a,b]` (and `tools/virtual-lamp.sh pair` natively) prints a fresh
one, and the page's corner has an "add a computer" button. A code lives five minutes; it gives body, light, speak, speech, look, hear, sound, air, device, notes and
skills, and no camera, microphone or speaker unless `--grants` asks. The code and pin are shown in your terminal and on that page only: never in `docker logs`, never in
a file (`pair.mjs` mints one with the lamp's own `pai-sim code`; the smoke checks they are not in the container's output). The page itself pairs by itself, as the
lamp's own viewer. The lamp's sockets and bus
stay inside the container: a Mac's mount carries neither Unix sockets nor hard links. The door listens on `0.0.0.0` inside, with `PAI_CONTROL_REMOTE=on` (a program on the host arrives from Docker's bridge, not the lamp's own network): on Linux another container on the same bridge could reach it, so the container is for a developer's laptop, not a shared server; pairing still needs the one code. No camera and no microphone are passed in.
On a Linux computer without a container, `tools/virtual-lamp-voice.sh` starts the lamp with the real voice in one command. It needs node 20 or newer; on a checkout with no `tools/sim-control/node_modules/ws` it first runs `npm install --prefix sdk/js` (once, needs npm and the network), and stops with a line saying what to run if it cannot.

The real voice runs in the container too, for a computer with no build of its own (a Mac runs it natively too, with the browser as microphone and speaker: no host microphone, no systemd): the image holds
`pai-voice` (release, with `sim-paths`: take a look below) and `pai-controls` (release) and a stand-in `/usr/bin/systemctl` (`is-active` answers "no such unit", exit 3, which is all
`pai-voice`'s start asks of it), and the entrypoint starts the lamp with `--page-audio --controls --real-voice=second`, so the BROWSER on
your computer is the microphone and the speaker (the page asks its own permission; it is served on `127.0.0.1`, a secure context) and the
team's relay key comes from the keys folder (`tools/virtual-lamp-docker.sh keys set relay`: a hidden prompt, kept in
`$LAMPOS_VIRTUAL_HOME/keys`, mode 0600). With no key pai-sim says so in one line and the stand-in voice answers. An image you built with `--build` is `lampos-virtual:local`, and the launcher runs (and sets the key in) that one
unless `LAMPOS_VIRTUAL_IMAGE` names another. Built here (x86_64): the first build took 31 minutes on a loaded 20-core machine; the smoke
starts the voice with a dummy key and an address that never resolves, and it starts on its first try and holds (three runs of 40 s). A
spoken turn needs the real key and a browser microphone: not tried.
Multi-arch (`linux/amd64`, `linux/arm64`), each built natively. Not run on macOS by its author.

Same voice (with `--real-voice=second`, so in the container): the real voice's same-voice check, set as the product's pai-voice.service sets it
(`PAI_SAME_VOICE_MODEL`, `PAI_SAME_VOICE_FOR=services`, `PAI_JOIN_SAME_VOICE=on`). The voice starts `pai-same-voice` beside itself, which
prints each line it answered (CAM++, 3D-Speaker, pure Rust), and a line whose voice is plainly not the conversation's is no part of it; one
person's cut words join. It shows only with two voices in the room: with one speaker the lamp answers as without it. The model (about 30 MB) is
not in the image or the repository: it is fetched once, on first use, from the product's pinned release (`deploy/product/models.json`: size and
SHA-256 checked) into the lamp's `models` folder (`--models DIR`; the launcher keeps it in `$LAMPOS_VIRTUAL_HOME/models`). If the model or the program cannot be had, the lamp says so and the voice runs without the check. Nothing about a voice is
written: the prints stay in the voice's memory and go with it.

Take a look (the real voice with the camera grant and `--camera`; in the container `--body mujoco` gives it): the voice is given the stand-in eyes
(`PAI_EYES_PERMIT_SOCKET=voice/camera_permit`: its camera grant on the lamp's bus, which they subscribe to with no writer list, #10152), so it offers take a look, and takes the look's picture as a lamp's voice does, the first `camera/image` frame after the
head settles (#10152). pai-sim's stand-in eyes (`crates/sim/src/eyes.rs`, on every lamp) say those frames with the eyes' own code (`pai_eyes::camera_image`):
while the camera is permitted, each new picture of the lamp's camera (`DIR/sight.jpg`, the MuJoCo head camera's while the voice permits it) is
written to `DIR/run/pai-eyes-image/camera.jpg` and said on `camera/image` by `eyes`. A desktop has no `/run` of the lamp's, and the container runs
the voice as `lamp`: `DIR/run` stands for it. The voice reads it only when built with its `sim-paths` feature (the image, the native bundle and
`tools/virtual-lamp-voice.sh` build it so; by hand, `cargo build --release -p pai-voice --features sim-paths`) and told the folder
(`PAI_SIM_RUN_DIR=DIR/run`); it keeps its still in `DIR/run/pai-voice/look.jpg`. A product build has no `sim-paths` and reads only `/run`.
Either says once at start, in its journal, a `PAI_SIM_RUN_DIR` it does not take: a `sim-paths` voice one it refuses (not absolute, with `..`, or
making a path longer than 200 bytes) and the `/run` paths it uses instead; a product build that the variable is ignored, as it has no sim paths.

Policy: the real `pai-policy` runs beside `pai-skills` with the product unit's arguments (`--hello --act hello --gate --hello-by-rule --rules`). It
answers one thing, Welcome back's hello, by hard rules in code (never over talk, 20 minutes between hellos, one an hour to a person, the people's quiet-hours
rules), so the virtual lamp says its hello on arrival when a lamp would. Every other skill acts at once and asks nothing (`PAI_SKILLS_ASK=skip`, as on a lamp).
The judge model, which a lamp asks in shadow, is not here: its key is the product's alone, the key file is a placeholder (in the container's private folder, never
a key, never sent) and the judge's address is a closed port on this computer, so nothing leaves it; the judge's question fails and is logged. The decisions are
on `policy/decisions`, the log in the container's private folder.

A lamp with no relay key talks with Phonon, a voice with no key (not started with a relay key, where the real voice speaks, or on a silent unattended run, `PAI_SIM_SPEAKER=silent`): the image holds `pai-phonon` (the product's binary, `crates/phonon`, pure Rust, built for the machine the image is built on), and the entrypoint starts it as `pai-phonon.service` does: the voice's choice (`Freya`, or `LAMPOS_PHONON_VOICE=Name`), one tensor thread, and a ceiling of 600 MB (the unit's `MemoryMax`; a container has no cgroup of its own here, so the entrypoint ends the process above it and starts it again, at most five starts). The first start fetches the model (about 65 MB, from its pinned Hugging Face commit, each file checked against its pinned SHA-256) into `$LAMPOS_VIRTUAL_HOME/phonon`, so later starts do not fetch. pai-sim is told its socket (`PAI_SIM_PHONON_SOCKET`); the STAND-IN voice then makes each line it is asked to say through `pai-phonon` and puts the sound on `speaker1/play` at the clock's pace, which the page plays as it plays the real voice. So a lamp with no key really talks: a program's `say` is heard in the browser. Until `pai-phonon` has first served (the first start downloads the voice), a `say` is not spoken and answers `dropped` with `not ready: downloading the voice`, and the launcher says so once before that first start. Afterwards, for a line it cannot say, and if the container gives `pai-phonon` up (five failed starts), the stand-in speaks as before (the host's engine, else a silent wait as long as the line). The real voice (a relay key) keeps the relay's speech: this is the keyless lamp's voice. Phonon speaks English only. Measured on an x86_64 Linux server, 10 Dec 2026 (the files are in `sdk/tests/phonon-sim-run-2026-12-10/`, named for each figure): the first start fetched the model in 30.0 s (`direct-run.txt`) and 31.5 s (`container-phonon.log`), n=2, both from an empty state folder; in the direct run each file's size and SHA-256 were checked against its pin by the script, 64,512,352 bytes for the weights, all three equal (`direct-run.txt`); a short line's first sound came 149 to 163 ms after the ask (n=4: three direct tries, one through the stand-in voice) and a longer one's at 360 to 368 ms (n=4 the same way) (`direct-run.txt`, `container-run.txt`), at a real-time factor of 0.25 to 0.26 (n=6 direct tries, `direct-run.txt`); `pai-phonon` peaked at 225,408 kB (n=1 run) against the 614,400 kB ceiling (`container-run.txt`); and the page's audio socket received every block of both lines, 2.16 s and 5.60 s of speech (n=1 each, `container-run.txt`). A lamp's Arm board is slower than that server: its figures are not these.

What runs today, beside pai-sim (the entrypoint starts each as the product's unit does, with the unit's `PAI_*` lines it can use; the lines left out are named in the entrypoint's comments and in PR #9474): the lamp's 45 built-in skills are installed (`pai-skills install`, as lamp-update does) and `pai-skills` serves them, so the voice offers them through `use_skill`; `pai-actions` is the executive, which offers the voice's light functions (`set_light`, `light_colour`) while the ring's owner says what it shows, and `pai-schedule` keeps timers and reminders (`set_timer`, `set_reminder`), which the voice says when due. pai-sim sets the voice's matching switches (`PAI_USE_SKILL`, `PAI_SKILLS_DIR`, `PAI_ACTIONS_DIR`, the `PAI_SCHEDULE_*` ones) only when the entrypoint passes `--services-outside`, that is when it started those three; tests read `deploy/product/pai-voice.service` and fail when a switch differs. Not run: pai-eyes (the kit's `eyes/who` is answered on the bus by `pai-sim kit-who`, as eyes that know nobody, #10152), the mood service (the voice's mood goes straight to the body's socket), linked services, updates, apps and setup; and the unit lines for a task network, an unplug socket and the lamp's unprompted nudges (`PAI_NUDGES_PRESENT`, `PAI_DESK_TIME`, `PAI_NOTICING_BY_DEFAULT`), none of which a demo container has behind it.

The container also runs `pai-expression` as its unit does, with the body's `PAI_EXPRESSION_BODY` and the voice's `PAI_EXPRESSION_OUT`. Expression moves the lamp only while the voice runs (a relay key set): without one it only says `expression/state`. With the voice, on its own, at rest, the head breathes (every 5.2 s) and drifts a little every 30 to 90 s; it sleeps from 23:00 to 06:00 in the system's zone or after 15 minutes with nobody, with a small stretch on waking; it takes small poses while it listens, thinks and speaks, leans into a hand on the head, and says `expression/state`, the clock `lamp.light()` asks by. Left out: `PAI_UNPLUG` and the energy level. Without the voice nothing draws its light cues (`expression/light`).

**Parity limit (8 Dec).** The developer kit's silent programs were compared with a real lamp's on this container with no relay key: 16 and 17 of 21 matched in two runs. With a key the lamp also moves on its own (the breath, the drift, the sleep above), and how close it stays to a real lamp then has not been measured.

**The nightly image (8 Dec, for CI only).** At 02:30 GMT+7 the image workflow builds `main`'s tree, checks that it holds no key, token or credential (`tools/virtual-lamp/no-keys-check.sh`, also run on a pull request's build) and pushes `ghcr.io/autonomous-ai/lampos-virtual:nightly` and `:nightly-<first 10 characters of the commit>`. A CI job pulls the sha tag or the digest. No lamp pulls it, and no `latest` is published.

**The public image (8 Dec).** `ghcr.io/autonomous-ai/lampos-virtual-lamp`, `:stable` (lite) and `:stable-full`, is built at 22:00 GMT+7 only from the commit of the build on the stable feed, smoke-tested and checked for keys (`.github/workflows/lampos-virtual-image-public.yml`). The launcher pulls `:stable` unless you built your own image or name one in `LAMPOS_VIRTUAL_IMAGE`. Until a build with the two images is promoted, and until the package is public, the pull fails: use `--build`.

### The panel and the reach map
The virtual lamp's page reads the same reach map its body does (the run folder's `reach-map.json`, given to the page as `--reach-map`). Each Joints row
says the map's "allowed here" beside the body's "the lamp reaches": the pitch at this arm, the shoulder and the elbow at this head, and the yaw and the roll
from a version 2 map's turn runs. "Allowed here" is the map's range cut to the reach the body enforces for the page (`get body`), and the green band and the red shading are
drawn from that same range, so a pitch the map stops short of the slider's end is shown, not only clipped.
A folded lamp is outside the map, on a real lamp as here: the map's lamp has its head resting on its arm when folded. So at the fold (the lamp's rest,
before a nod stands it) the arm and pitch rows say "outside the map here (as the folded rest is): a move toward the map goes", and the yaw and roll rows
say "free here": the map judges a turn only with the arm up. A version 1 map never judges a turn, so those rows say "not in the map: free". Where the map's range and the body's reach do not meet, the row says so and the slider is still held to the map's range.

How far the head goes in the container is how far it goes on a product lamp. The container's body has the virtual lamp's own reach map and
the app's reach (`get body` says `app_reach: true`), so a far move is clamped, not refused, and its `done` says `clamped:true` with where the head got to.
Measured in the container (2 Dec, image `lampos-virtual:try` at d1abb79a30, the body leased and stood by a nod):

| asked | `lamp.look(...)` (from the pose, the lease's look reach) | `lamp.joints(lease, 0, ...)` (from home, the app's reach) |
|---|---|---|
| yaw 60 / 120 | yaw 22 | yaw 22 |
| pitch -60 (down) | -1.3 | -60 |
| pitch +80 (up) | 13.2 | 22.6 |

- **A plain `look` stays near the pose.** It is held to the lease's look reach, the product unit's `--reach 150,15,1,250`, so it suits a glance, not a far look.
- **A far look goes from home.** For a look far down, an app uses `joints` from home, which goes as far as the reach map allows at the lamp's height.
- **The base turns 22 degrees each way.** That is 250 counts either side of home, on a product lamp as here; a wider turn waits for the body's turn reach (`PAI_BODY_TURN_REACH`, not yet in the product).

App push (`lamp app push` / `lamp app list`) is on in the product (`PAI_STORE_APPS=on`, `pai-control --apps-manage-socket`), but in the container
it answers `app push is not on this lamp`, on purpose. Root's apps helper (`pai-apps-manage`, socket-activated) installs each app as a `pai-app@` systemd
unit under its own user, and the container has no systemd and runs as one user, so pai-control is started without the helper's socket.
Skills push as on a lamp (`lamp skill push`, `lamp skill list`); an app is tried on a lamp.

A pushed skill runs in the container only on a lamp with NO relay key: the entrypoint then starts `pai-tasks` and gives the one `pai-skills` its tasks socket (the skills' task socket is given only there), and a
`run` step's script runs with no fence (Docker refuses the namespace fence a lamp gives it; the container is the boundary, so push only
code you would run in it). With a key the start says run steps are off and why. Its line is said by the stand-in voice; an agent task
(`do.task`) from a skill is handed to pai-tasks, which refuses it in words and starts nothing: the container has no Hermes wrapper to
run it through ([tasks.md](tasks.md), "A skill's task on the lamp's Hermes"; "No fence in the virtual lamp").

Think fast (`lm fast`, `lamp.think_fast`) on a lamp with no key is a stand-in, said at start: no model is asked, and every prompt gets
the one line `Time for a short walk.` (`lm sim`'s), after 0.8 s as a model takes, on the socket a real lamp serves it on.

Think slow (`lm slow`, `lamp.think_slow`) is a stand-in there too: no agent runs and nothing is said. The stand-in answers the task sockets
the kit's bridge asks, so the bridge's own `think/slow/events` go queued, starting, working and, after 3 s, finished with a
fixed made-up plan of some 50 words (`Here is a stand-in plan, …`, `lm sim`'s); `tasks/call` `targets` names the engine `stand-in`.

### A MuJoCo body (`--body mujoco`, 1 Dec)
`tools/virtual-lamp.sh --body mujoco` (Linux; the container later) replaces pai-sim's own body model with MuJoCo (`tools/mujoco`): the lamp's
arm from the twin's kinematics and the CAD, its head camera and the person stand-in in a room, physics at 500 Hz. `try.js` /
`virtual-lamp.js` start `tools/mujoco/world/mujoco_body.py` first (it listens on `DIR/world.sock` once its model is loaded), then `pai-sim
run` with `--mujoco DIR/world.sock`; the real pai-body, pai-control, pai-skills and voice run on it unchanged, so a program, the SDK and
pai-mcp see the same lamp and the same grants (nothing in a product lamp changes). The launcher makes a python with `tools/mujoco/requirements-build.txt`
once (`~/.cache/lampos-virtual/mujoco-venv-<hash>`) and builds the lamp model from the CAD once
(`~/.cache/lampos-virtual/mujoco-model/<hash>`, seconds); `LAMPOS_VIRTUAL_MUJOCO_PY` and `LAMPOS_VIRTUAL_MUJOCO_XML` name ones you have.
`--mujoco-python`, `--mujoco-body` and `--mujoco-xml` give `virtual-lamp.js` the paths itself. The default stays `--body sim`. The body needs
EGL (or OSMesa: `MUJOCO_GL=osmesa`, slower) only for the head camera's pictures. What is estimated, and which joint directions are not yet
measured on a real lamp, is in `tools/mujoco/README.md`.
The room's front wall can show a camera, off by default and private: on a Linux host `--screen-camera /dev/video0` (or an ffmpeg test source, `lavfi:testsrc2`) is read by the body and
handed to the page from memory; in a container, or on a Mac, the **page** asks the browser for its camera when you click "camera wall" and sends its pictures to the body
(`DIR/screen-feed.sock`), so the lamp's head camera sees the wall too. Only the newest picture is kept, in memory, and the wall is plain again when the page stops or goes quiet.

## 6. v1 vs later
v1: pair + all body/light/gesture ops with real limits, viewer with 5 joints and ring,
host camera, microphone and speaker, SDK tests green. The microphone is just `mic1/audio` blocks
on the bus (section 4); on macOS the first use asks the OS for microphone (and camera) permission,
which the README says. Later: touch via click, sleep/mute states, Windows, installer.

## 7. Test plan
The rule: the virtual lamp is a lamp to everything outside it. No test gets a sim flag, no SDK
or pai-mcp code is changed to suit it, and a test that fails on the sim but not on a real lamp
is a sim bug (or a recorded, listed difference).
1. SDK suites against it: the Python and JS SDK test suites and pai-mcp's, run with the lamp
   address pointed at `pai-sim` (pair with its code, then the ordinary tests). Where a suite
   today uses the SDK's own fake lamp (`lampos.testing`), it stays; a second run uses the sim.
   Tests that need what v1 lacks (real voice turns, real faces) are skipped by an explicit,
   listed marker, not by a sim switch.
2. Every SDK example (examples/ in both SDKs and the docs' snippets) runs unchanged against
   it, exit code 0 and the expected output, in a script `lamp-sim-examples`.
3. Conformance against a real lamp: one op script (`get` state/body, gesture, move, joints,
   look, light, say, sound, camera.snapshot, refusals: bad_request, busy, not_granted, private,
   rate limits, lease taken) run on the virtual lamp and on lamp-75c9 (through a [hand-off],
   under the lock); compared: reply fields, refusal codes, event order, and timings (a joint
   move of N degrees takes within 10% of the real time; a `light` fade, a `say` done). The
   expected values come from the real lamp's run, stored as fixtures.
4. Kinematics: render the lamp at 6 poses and compare the viewer's bone angles to `get body`
   degrees (exact), and its picture to a lamp-75c9 photo of the same pose (by eye, once, for
   the sign check in section 3).
5. Viewer smoke (headless Chrome): loads the glb, five bones move on a feed, ring shows 32
   distinct pixels, no console errors; screenshot kept as a CI artifact (never a camera frame).
6. CI: a job on Linux and macOS: build pai-sim and pai-control for the host, start it, run 1,
   2 and 5; conformance (3) is run by hand on the lamp for each release of the sim. The Linux
   job runs on every pull request it covers. The macOS job runs only after a merge (main's
   push) or by hand, never on a pull request or a train, so it never holds a train; a failure
   there is reported on the Queue and fixed after.
7. Host devices: a webcam/mic/speaker loop test on a developer machine (a manual checklist) and,
   in CI, fake devices (a test pattern as the camera, a tone as the mic, a null speaker).

## 8. Open questions
1. (Answered: make `pai-body`'s runtime portable, later, with ten; Linux first.) Body on macOS/Windows: the real `pai-body` runtime is Linux-only (its core is generic over
   a `BusPort` trait, so a seam exists, but the supervisor and channels are cfg(linux)). v1:
   Linux runs the real binary on a simulated servo bus (a pty); macOS needs either that runtime
   made portable (a change to pai-body, which is not ours) or the body core in `pai-sim` on
   our own `BusPort`. Which do you want?
2. (Answered: yes.) May we add a simulated servo bus as a small crate (no change to pai-body for the Linux path)?
3. The view is the existing JS twin (tools/sim-control/examples/twin, eighth's #4564); our additions go to it, upstream. OK, and is a new JS tool folder for the launcher/vendored three.js acceptable?
4. Where does it live: os/crates/sim + os/tools/sim-viewer?
5. Camera/mic capture: ffmpeg child process (one path for Linux/macOS/Windows, needs ffmpeg
   installed) or native (V4L2 / AVFoundation / MediaFoundation, more code)? v1 suggestion: ffmpeg.
6. Is the real `pai-voice` out of v1 (say via host TTS only)? Our reading: yes.
7. Lamp identity: the virtual lamp needs its own name/unit id, certificate and pairing code
   (pai-control makes the certificate on first start), plus a body config copied from one real
   lamp (`get body`: ranges, home, folded, speeds). Which lamp's? 75c9's measured one?
8. Discovery (mDNS `lamp-xxxx.local`) on the host: advertise it, so `Lamp.discover` finds it?
9. Does the 'sim' name/unit conflict with `pai-voice-eval`'s fake runtime or `selftest`?
   (no: different purpose, but say so in the docs.)
10. Pixels back: may `get light` and `body.state` carry `shows.pixels` (32 x `#rrggbb`, from
    `light/drawn`), additive, so an SDK program such as the twin can draw the ring as the lamp does?
