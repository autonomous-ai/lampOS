# Mirror (the lamp's own viewer): handoff, 2 Dec 2026

Mirror is the page `lamp-bridge` serves at `http://<lamp>:8765/` (contract: `~/lamp-tools/lamp-sdk/DESIGN.md`, point 3).
A developer opens it in any browser on the lamp's network, installs nothing, and sees the lamp live. The product
owner named it Mirror: page title "Mirror", header "Mirror · <lamp address>", package `lamp-mirror`. It lives in
`lampOS/dev/mirror/` with the rest of the kit (moved from `lampOS/crates/bridge/viewer/` on 2 Dec), and the bridge
embeds its built page from `lampOS/dev/mirror/dist/`. On 2 Dec it was seen working on a real lamp: the 3D pose at
12 Hz with its light, the camera, the mic list, 118 topics, publish and call, no console errors.

## What it shows

- **Header:** "Mirror · host:port" (editable: type another and press Enter, which sets `?lamp=`), connected,
  connecting or "disconnected, retrying in N s" (it reconnects by itself, 0.5 s doubling to 5 s), the bridge's
  name, and how many topics and services there are. The default address is the page's own host and port.
- **The lamp:** lamp-school's 3D lamp (`lampOS/lamp-school/src/lamp/stage.ts`, `body.ts`, `led.ts`, imported by
  path, nothing copied), posed from `body/joint_states` and lit from `light/state`, with the five joints in degrees
  and the light's colour and level. Orbit and zoom with the mouse.
- **Camera:** `camera/jpeg`, its rate and size; a picture over 2 s old is dimmed.
- **Sound:** Listen plays a sound topic (default `mic1/audio`) through WebAudio at the header's rate and channels,
  150 ms behind, with volume, a level meter and lost-block count. Captions from `voice/heard` and `voice/said`
  (words still coming in italics, replaced as they grow), and `voice/state`.
- **Topics:** every topic with its type, rate and latest value on one line; a click opens it as pretty JSON (long
  strings such as base64 cut short); a filter. Sound topics are read only while open or listened to. A topic that
  goes stays greyed with its last value, and is read again when it comes back.
- **Publish** (topic and JSON) and **Call a service** (pick one, JSON in, the reply and its time shown).

## Topics, fields and what Mirror sends (for the bridge's builder)

- `body/joint_states` (`lamp_msgs/JointState`): `name` and `position` only. Names `base_yaw`, `shoulder`, `elbow`,
  `head_roll`, `head_pitch` (looked up by name, any order); `position` in radians from each servo's middle (count
  2048), growing with counts (`crates/body/src/bus_out.rs` `radians`). To lamp-school's pose (degrees from standing,
  order pitch, roll, yaw, shoulder, elbow): `counts = 2048 + rad * 4096 / 2π`, then body.ts
  `fromCounts(counts - STAND)` with `STAND = [1900, 2044, 2015, 2639, 2570]` (head pitch up-positive, fewer counts).
- `body/limits` (`lamp_msgs/BodyLimits`): `joints[].name` and `.stand`: the lamp's own stood shoulder and elbow
  replace STAND's for those two.
- `light/state` (`lamp_msgs/Light`): `on`, `colour` (ten names, RGB from `Light::TINTS`), `level` 1 to 5.
- `mic1/audio`, `mic2/audio` (`lamp_msgs/Audio`, json+pcm): `{"audio": {sample_rate, channels, sample_format:
  "S16LE", sequence}, "pcm_b64": "..."}` as DESIGN.md says. A topic counts as sound when its `schemaName` is
  `lamp_msgs/Audio` or its name ends in `audio`, `sleep_audio` or `play`.
- `voice/heard`, `voice/said` (`lamp_msgs/Speech`): `text`, `finished`, `request`. `voice/state`: `state`.
- `camera/jpeg` (`foxglove.CompressedImage`): `data` (base64) and `format`.
- The page connects to `ws://<host:port>/` with subprotocol `foxglove.websocket.v1`, subscribes every non-sound
  channel at once (one `subscribe` op per advertise), advertises a client channel (`encoding` json, `schemaName`
  the topic's or `json`) before its first publish, and calls services with encoding `json` (30 s timeout). It
  needs `clientPublish` and `services` in serverInfo's capabilities to publish and call.
- The bridge must serve `index.html` at `/`, `assets/mirror.js` as `text/javascript` (a module script is refused
  otherwise), `assets/mirror.css` as `text/css`, and `lamp.glb` (any type). File names carry no hash.

## Build, run, test

From `lampOS/dev/mirror/` (Node 25 and npm on this Mac; pnpm is not installed). lamp-school's lamp modules are
imported from `../../lamp-school/src/lamp/` (`src/lamp.ts`, `scripts/model.mjs`), and Vite may serve files from
`lampOS/` in dev (`server.fs.allow`):

- `npm ci`, then `npm run build`: `tsc --noEmit` (lamp-school's lamp modules included) and `vite build` into
  `dist/`, which is committed so the Rust build needs no Node. The build is reproducible (a rebuild leaves `git
  status` clean). Size: about 1.38 MB (`mirror.js` 738 KB, `lamp.glb` 627 KB, html and css 12 KB).
- `npm run model` only to remake `public/lamp.glb`: it fetches lamp-school's pinned 22 MB model through
  lamp-school's own `place()` into `.model/` (gitignored) and reduces it (meshoptimizer, 1.5 mm, normals
  weighted 0.1: 22,256 triangles, 612 KB, hard to tell from the full model on the page; numbers for other
  settings are in `scripts/model.mjs`). It is reproducible byte for byte.
- `npm run fake:setup` (a venv with `dev/requirements.txt`: websockets 15.0.1, Pillow 11.3.0), then
  `npm run fake -- --port 8765` and open `http://127.0.0.1:8765/`. `--pose 12,-5,-30,-12,10` holds the joints
  (lamp-school degrees) and `--light red,5` the light. It serves `dist/`, so build first.
- `npm run test:e2e`: Playwright in this Mac's Chrome (WebGL in SwiftShader), against the fake bridge on 8797.
  Two tests, both passing on 2 Dec: (1) connected, the model loads, the drawn pose moves more than 2 degrees
  between two screenshots that differ, the camera shows, `ears/level`'s value changes, rates show, a row opens,
  the filter works, `dev/echo` returns its request, a publish on `mirror/test` comes back as a topic, captions
  come, Listen plays over 20 blocks at "16 kHz · mono", nothing overflows at 900 px, no console errors; (2) a held
  pose and light are read back exactly (12.0, -5.0, -30.0, -12.0, 10.0 degrees; "red · 5") and drawn within 0.2
  degrees, the page says disconnected when the bridge is killed, greys the topics, and recovers when it restarts.
  Screenshots: `~/lamp-tools/lamp-sdk/viewer-shots/` (MIRROR_SHOTS overrides).

## Not verified, and what to do next, in order

1. **With the real lamp-bridge** (`~/code/lampos-kit-bridge`, branch `first/kit-bridge`): seen working on a lamp
   on 2 Dec (reported by the coordinator, not run by this builder). The tests here still run only against
   `dev/fake_bridge.py`; keep it in step with the bridge when either changes.
2. **On a real lamp, still to check:** that the drawn lamp's joint signs and zero match the real lamp's posture
   side by side (lamp-school's convention), Listen's sound against the mic's real rate and the 150 ms lead, and the
   page's frame rate with all 118 topics read. Mirror subscribes to all non-sound topics; if that weighs on the lamp,
   subscribe only to those on screen.
3. **Browsers:** only Chrome (headless, via Playwright) was run; try Safari and Firefox.
4. Mirror replaces the stage's private `step` on its instance (`src/lamp.ts`), and reads `goal`, `pose`, `ring`
   and `sounds`. It throws a plain error if lamp-school renames them; a public `hold(pose, ring)` in `stage.ts`
   would remove that dependency (lamp-school's owner's call).
5. `motion.ts` pulls lamp-school's `clips.json` (about 40 KB) into the bundle through `stage.ts`; an alias to a stub
   would drop it if size gets tight.
6. Possible additions: the ring per pixel when a computer draws pixels (Mirror shows the named colour only), a
   ghost of `commanded` beside `position`, Foxglove layouts (later, as the owner said).
