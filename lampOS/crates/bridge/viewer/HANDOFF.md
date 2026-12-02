# Mirror (the lamp's own viewer): handoff, 2 Dec 2026

Mirror is the page `lamp-bridge` serves at `http://<lamp>:8765/` (contract:
`~/lamp-tools/lamp-sdk/DESIGN.md`, point 3). Name it Mirror everywhere: page
title "Mirror", header "Mirror · <lamp address>", package name `lamp-mirror`
(this folder stays `viewer/`). The bridge embeds `viewer/dist/`, which is
committed so the Rust build needs no Node.

## What is done

**WIP: there is no page yet, and nothing here builds into `dist/`.** What exists:

- `package.json` (`lamp-mirror`, exact pins: three 0.187.0, @types/three 0.187.0, vite 6.4.6, typescript 5.9.3,
  @types/node 24.19.4, @playwright/test 1.65.1, @gltf-transform/* 4.5.1, meshoptimizer 1.1.1) and its npm lockfile.
  pnpm is not on this Mac, so npm (Node 25.3.0) was used; switch to pnpm to match lamp-school if you prefer.
  The `build` and `test:e2e` scripts name files that do not exist yet.
- `scripts/model.mjs` (`npm run model`): fetches lamp-school's pinned 22 MB model through lamp-school's own
  `place()` into `.model/` (gitignored) and writes the reduced `public/lamp.glb`. It runs (2 s). Measured on 2 Dec,
  459,168 triangles to: 0.5 mm error 96,390 (3.2 MB); 1 mm 77,850 (2.3 MB); with meshoptimizer's `Permissive`
  (collapses across normal seams) 1 mm 26,140 (709 KB), 1.5 mm 17,581 (496 KB), 2 mm 13,557 (391 KB). It is set to
  1.5 mm Permissive, **not yet looked at on the page**, so `public/lamp.glb` is not committed: look at the shade's
  face, the ring and the base at Mirror's size, then commit it. Most triangles left are the base's insides (a board
  of 115k); a visibility pass that drops unseen parts would cut it further.

What was found:

### Topics and fields (from `crates/msgs/src/lib.rs` and `crates/body/src/bus_out.rs`)

- **Joints:** `body/joint_states`, `lamp_msgs/JointState`, kind latest, 12.5 a second.
  Fields `name`, `position`, `velocity`, `effort`, `commanded` (lists in `name`'s order).
  `name` is `["base_yaw","shoulder","elbow","head_roll","head_pitch"]` (servo IDs 1 to 5).
  `position` and `commanded` are **radians from each servo's middle (count 2048), growing with counts**:
  `counts = 2048 + rad * 4096 / (2*PI)`.
- **Joint bounds per lamp:** `body/limits`, `lamp_msgs/BodyLimits`, every 10 s: `joints[]` of
  `{name, min, max, home?, folded?, stand?}` in counts.
- **Light:** `light/state`, `lamp_msgs/Light`, kind latest, on change and once a second:
  `{on: bool, colour: string, level: 1..5}`. `colour` is one of ten names; the ring's RGB for each is
  `Light::TINTS` (lib.rs ~1406): yellow [1,.80,0], red [1,0,0], green [0,1,.12], blue [0,.22,1],
  cyan [0,.90,1], purple [.62,0,1], orange [1,.34,0], pink [1,.22,.42], white [1,.88,.72], warm [1,.55,0].
  Scale by `level / 5`; `on: false` is dark.
- **Mic audio:** `mic1/audio` and `mic2/audio`, `lamp_msgs/Audio`, encoding `json+pcm`, 20 ms blocks.
  Header `{sample_rate, channels, sample_format: "S16LE", sequence}` (a sequence step over 1 is lost sound).
  The bridge sends `{"audio": <header>, "pcm_b64": "<S16LE, base64>"}`. Also `speaker1/play` (what the
  voice plays, only with `--speaker-device bus:speaker1`, 24 kHz mono) and `mic2/sleep_audio` (sleep only).
- **Captions:** `voice/heard` and `voice/said`, `lamp_msgs/Speech`, events:
  `{text, finished: bool, locale?, request?}`. `finished: false` is a partial that the next message with the
  same `request` replaces. `voice/state` (`{state: resting|listening|thinking|speaking}`) is useful beside them.
- **Camera:** the bridge's own channel `camera/jpeg`, `foxglove.CompressedImage`,
  `{timestamp:{sec,nsec}, frame_id:"camera", data:<base64 JPEG>, format:"jpeg"}`.

### The 3D lamp (`lampOS/lamp-school/src/lamp/`)

- `stage.ts` (`LampStage`) imports three, GLTFLoader, OrbitControls, `body.ts`, `led.ts`, `motion.ts`
  (which pulls `clips.json` into the bundle: check its weight) and `sound.ts`. **No React, no server**, so it
  can be imported by relative path.
- It has no public "hold this pose" or "show this colour" call: only `play(motion)`, which eases in over
  at least 0.22 s and fades the ring from resting each time, so playing a one-pose motion per message
  lags and flickers. Plan: keep lamp-school's stage and replace the instance's private `step(dt)` with a
  live one that sets `goal` (pose) and fills `ring` (32 RGB, 0..1) from the latest messages; `move()`,
  `shine()` and the scene stay lamp-school's. stage-test.ts already reaches inside the stage the same way
  (`stage as unknown as Inner`). Guard it: fail loudly if `step`, `goal` or `ring` are missing.
- **Pose mapping** (lamp-school's pose = degrees from standing, order `pitch, roll, yaw, shoulder, elbow`,
  head pitch up-positive = fewer counts, the rest positive with more counts; body.ts `WAY = [-1,1,1,1,1]`,
  `STAND = [1900, 2044, 2015, 2639, 2570]` counts, `DEG = 360/4096`):
  `pose[j] = WAY[j] * (counts[j] - STAND[j]) * DEG`, with `counts` from the bus order
  `[base_yaw, shoulder, elbow, head_roll, head_pitch]` mapped to `[head_pitch, head_roll, base_yaw, shoulder, elbow]`.
  Later: take the lamp's own `stand` for the arm from `body/limits`.
- **The model.** The stage loads `/lamp.glb`, the 22,453,276-byte CAD export (459k triangles, SHA-256
  `78cfd20d…5c87`, pinned in `lamp-school/scripts/model.mjs`; every repo copy on this Mac is a 133-byte LFS
  pointer, and the script fetched it from GitHub into `~/.cache/lamp-school/`). It cannot go in a bundle of about
  1.5 MB, hence `scripts/model.mjs` above. It keeps the names the stage looks up (`0_base`, `5_wrist_pitch`; bones
  `base_yaw`, `base_pitch`, `elbow_pitch`, `wrist_pitch`, `wrist_roll`; materials `Level 1`, `Level 6`), drops UVs
  and the one animation, and quantizes only normals and weights (KHR_mesh_quantization needs no decoder; the stage
  makes its own GLTFLoader, so a meshopt or Draco file would not load). Positions stay float because the skinned
  parts' frames are what the stage measures the shade's face in.
- **Module resolution:** lamp-school's files import `three` from their own folder, where no node_modules is
  installed. Use Vite `resolve.dedupe: ['three']` and tsconfig `paths` for `three` and
  `three/examples/jsm/*` pointing at this package's node_modules / @types/three.
- Pins as lamp-school: three 0.187.0, @types/three ~0.187.0, vite 6.4.6, typescript 5.9.3. pnpm is not
  installed on this Mac; npm 11 with Node 25.3.0 is.

## How to build and run

Nothing to build yet. Today `npm ci && npm run model` works. The intended commands, from this folder:
`npm run build` (`tsc --noEmit && vite build` into `dist/`), `npm run model` (only to remake `public/lamp.glb`), and
`dev/fake_bridge.py` in a venv (`/usr/local/bin/python3.12 -m venv .venv && .venv/bin/pip install websockets`,
then `.venv/bin/python dev/fake_bridge.py --port 8765`, page at `http://127.0.0.1:8765/`).

## What is left, in order

1. Scaffold: `tsconfig.json` (lamp-school's strict options, `paths` for three), `vite.config.ts` (`base: './'`,
   `resolve.dedupe: ['three']`, no CDN), `index.html` titled "Mirror".
2. Look at the reduced model in the stage, pick the error, commit `public/lamp.glb`.
3. `src/link.ts`: the ws-protocol v1 client (subprotocol `foxglove.websocket.v1`; serverInfo, advertise,
   unadvertise, advertiseServices; subscribe; binary 0x01 message data `u8 op, u32 sub, u64 ts, payload`;
   client advertise + binary 0x01 publish `u32 channel, payload`; binary 0x02 service request
   `u32 service, u32 call, u32 len, "json", payload` and 0x03 response; serviceCallFailure). Address from
   `?lamp=host:port`, else the page's own host; reconnect with backoff.
4. The page: header (Mirror · address, connected/disconnected), the lamp (live step as above), camera
   (`camera/jpeg` as a blob URL), Listen (WebAudio, the header's rate and channels, a small jitter buffer),
   captions (`voice/heard`, `voice/said`), topics (rate, latest pretty JSON, filter, expand), publish box,
   service box. Dark, 900 to 1280 px wide, English only.
5. `dev/fake_bridge.py`: HTTP for `dist/` and the protocol on one port; sweeping joints, cycling light,
   a 5 fps test JPEG, a 440 Hz tone as json+pcm, captions, a dozen JSON topics, an echo service.
6. Playwright check (system Chrome as lamp-school's config does, swiftshader flags): pose changes between two
   screenshots, camera shows, a topic value updates, a service call returns. Screenshots to
   `~/lamp-tools/lamp-sdk/viewer-shots/`.
7. Build, commit `dist/`, report the bundle size (target under about 1.5 MB).
