# Mirror (the lamp's own viewer): handoff, 2 Dec 2026

Mirror is the page `lamp-bridge` serves at `http://<lamp>:8765/` (contract: `~/lamp-tools/lamp-sdk/DESIGN.md`, point 3).
A developer opens it in any browser on the lamp's network, installs nothing, and sees the lamp live. The product
owner named it Mirror: page title "Mirror", header "Mirror · <lamp address>", package `lamp-mirror`. It lives in
`lampOS/dev/mirror/` with the rest of the kit (moved from `lampOS/crates/bridge/viewer/` on 2 Dec), and the bridge
embeds its built page from `lampOS/dev/mirror/dist/`. On 2 Dec it was seen working on a real lamp: the 3D pose at
12 Hz with its light, the camera, the mic list, 118 topics, publish and call, no console errors.

## What it shows

- **Header:** "Mirror · host:port", connected, connecting or "disconnected, retrying in N s" (it reconnects by
  itself, 0.5 s doubling to 5 s), the bridge's name, and how many topics and services there are. The default
  address is the page's own host and port. A lamp's bridge takes a page's WebSocket only from its own page (opened at
  its own address or name and port) and from pages on this computer (loopback; its origin check, #9502), so the
  address is editable two ways (`src/address.ts`): on a page served by a lamp, another lamp's address and Enter
  open that lamp's own Mirror (`http://<lamp>:8765/`, the bridge's port when none is typed), and a `?lamp=` naming
  another lamp is not tried: the header says "refused", why, and links that lamp's own Mirror. On a page from this
  computer (`localhost`, `127.x`, `::1`: the dev server, a tunnel, a fake bridge), Enter reads the lamp here with
  `?lamp=`, as before. A lamp that turns a connection down anyway (a page opened by a name the lamp doesn't know, or
  at a forwarded port) is said in the header, "refused, trying again in 30 s", with why, not retried in silence: a
  browser hides the 403 (the socket closes before it opened), so a lamp whose page still answers an opaque fetch,
  twice in a row, is taken to have refused it. Once is not enough: Chrome says a failed connection a second or two
  late, and a lamp (or a fake) starting is up by then, its page answering; the next try opens. Only before the
  page's first connection: a lamp that took it once takes it again (a page's origin doesn't change), so a lamp
  away or restarting later is retried as before, with no look at its page (and no line for it in the console).
  The look holds up no retry: the connection is tried again as ever while it waits, its fetch is aborted after
  3 s (`PROBE_WITHIN_MS`), and a look that ends after a newer try began counts for nothing (Tests' HOLD on #9514
  at 7c32160db2: a page whose fetch never answered was never tried again).
- **The lamp:** lamp-school's 3D lamp (`lampOS/lamp-school/src/lamp/stage.ts`, `body.ts`, `led.ts`, imported by
  path, nothing copied), posed from `body/joint_states`, with the five joints in degrees. Its ring shows the light
  the lamp shows (`src/fresh.ts` ShownLight): `light/drawn` (what the ring drew, a program's `light/request` glow
  included) while it is current, said within 3 s by its arrival and, once the lamp's clock is known, by its sending
  time; else the person's `light/state`, current or not; else, if no state was ever heard, the last drawn light, not
  current. Only a light there is is taken (`on` a bool, `colour` one of the ten, `level` 1 to 5): null, `{}` or a
  wrong field is passed over and the light before it stands. The chip names the light shown, its source
  (`data-source`) and whether it is current (`data-stale`; " · not current" and dimmed when not), looked at four
  times a second, so a light goes out of date with no message. Orbit and zoom with the mouse.
- **What it reads (3 Dec, for a venue of 100 to 150 lamps on one Wi-Fi):** only what the page shows. Always the 3D
  lamp's `body/joint_states` (12.5 a second; the drawing takes every one) and `body/limits`, the light
  (`light/state`, `light/drawn`) and the captions (`voice/heard`, `voice/said`, `voice/state`); `camera/jpeg` only
  while the camera's pane is open; a sound topic only while Listen is on; any other topic only while its row is open.
  Measured against the fake bridge at a real lamp's rates (`--lamp-rates`: joints 12.5/s, the camera 1.67/s at about
  5 KB, ears/level 10/s, voice/privacy 92/s): one tab reads 15.0 KiB/s with the camera open (11.3 KB/s of it the
  camera) and 3.9 KiB/s with it closed, where it read 20.1 KiB/s before (every topic, 22 on the fake; about 143 KiB/s
  on a real lamp's 118, the release-candidate run). On a real lamp (Tests, headless Chromium, #9490): 15.16 KiB/s a
  tab with the camera open, 4.96 KiB/s closed. Text and pictures are drawn at most 5 times a second, each time the
  newest that came.
- **Camera:** `camera/jpeg`, its rate, size and capture age, read only while its pane is open (Close and Open in its
  title, remembered in the browser). A picture is dimmed when it was captured more than 2 s
  ago or nothing came for 2 s. The age is by the lamp's own clock (`src/fresh.ts`): the lamp's time now is this
  computer's time less the least difference, over the last minute, between a message's arrival and the sending time
  the bridge puts in its frame (every topic Mirror reads but camera/jpeg, whose frame time is the capture time). A capture time
  that is missing or not a time says "no capture time"; one ahead of the lamp's clock says so; before any message,
  this computer's clock is used and the note says so.
- **Sound:** Listen plays a sound topic (default `mic1/audio`) through WebAudio at the header's rate and channels,
  with volume, a level meter and lost and skipped counts (`src/listen.ts`). Blocks play one after another, 150 ms
  behind the lamp, never two at once; the queue never runs more than 600 ms ahead: a burst cancels what is queued and
  the newest block starts the line again. Another stream, or a lost link, forgets the last one's queue, sequence and
  loudness; the meter shows nothing after 400 ms without sound. A Stop pressed while the browser is still starting the
  sound wins, and a start that fails says why and leaves Listen off. The sound topic chosen (mic1/audio until the
  person picks another) is kept through a lost link and a bridge that comes back without it: it stays selected,
  marked "(not advertised)", the note says it is not advertised, nothing else is played, and it plays again when it
  is advertised again. Captions from `voice/heard` and `voice/said`
  (words still coming in italics, replaced as they grow), and `voice/state`.
- **Topics:** every topic the bridge advertises, with its type: the list needs only the channels, not their data.
  A row is read while it is open (its rate, its latest value on one line and as pretty JSON, long strings such as
  base64 cut short), and unsubscribed when it closes; a closed row of a topic another part reads (the joints, the
  light, the camera, the captions) shows what comes at no cost (`Link.overhear`), and one nobody reads says "open to
  read". A filter. A topic that
  goes stays greyed with its last value, and is read again when it comes back. A subscription the bridge refused
  says so in its row ("refused by the bridge: <why> · asked again in N s") and is asked for again after 1 s, 2 s,
  4 s and so on, at most 30 s apart, until it is taken, while someone reads it and the bridge advertises it: a row
  closed, or a topic taken back, cancels its retry (a topic advertised again is asked for afresh), and no retry
  timer is ever set at no delay. A subscription is the bridge's only once a message came on it: none is taken for
  bound by time, since a refusal can come late. "N subscriptions are held already, the most" names no subscription:
  whenever it comes, every subscription not yet heard from is let go (with an unsubscribe, which the bridge takes
  quietly for one it does not hold) and asked for again; one heard from is left. A topic's own refusal ("T: …") that
  comes late is likewise taken for its subscription if that is not yet heard from (`src/link.ts` `answer`,
  `refusalOf`, `retryLater`).
- **Publish** (topic and JSON): "sent on <topic> at <time>", since Foxglove's protocol acknowledges nothing; a
  refusal replaces it with "refused by the bridge: <why>". A status is matched only to what it names, in
  lamp-bridge's own words (dev/bridge/src/client.rs): "channel N was not advertised", "channel N: only json is
  taken…" and "channel N is advertised already" name the page's own channel N (the channel is let go and advertised
  anew with the next publish); "a message on T is not JSON" names a publish on T; "there is no channel N" names the
  bridge's channel N, so a subscription, never a publish; "T: <why>" answers what the page sent on T in the last
  5 s: a subscribe or else an advertise if it is an error, a publish if it is a warning, nothing if nothing was.
  **Call a service** (pick one, JSON in, the reply and its time shown; examples for `voice/say`, `body/mood`,
  `think/fast`, `think/slow` and others). The service chosen (the first offered until the person picks another) is
  kept through a lost link; while it is not advertised, none is selected (it is listed "(not advertised)") and Call
  refuses: "<service> is not advertised now: nothing was called".
- **A lamp model that cannot be loaded** is said in the lamp's note in red, and stays said while the joints go on.

## Topics, fields and what Mirror sends (for the bridge's builder)

- `body/joint_states` (`lamp_msgs/JointState`): `name` and `position` only. Names `base_yaw`, `shoulder`, `elbow`,
  `head_roll`, `head_pitch` (looked up by name, any order); `position` in radians from each servo's middle (count
  2048), growing with counts (`crates/body/src/bus_out.rs` `radians`). To lamp-school's pose (degrees from standing,
  order pitch, roll, yaw, shoulder, elbow): `counts = 2048 + rad * 4096 / 2π`, then body.ts
  `fromCounts(counts - STAND)` with `STAND = [1900, 2044, 2015, 2639, 2570]` (head pitch up-positive, fewer counts).
- `body/limits` (`lamp_msgs/BodyLimits`): `joints[].name` and `.stand`: the lamp's own stood shoulder and elbow
  replace STAND's for those two.
- `light/drawn` and `light/state` (both `lamp_msgs/Light`): `on`, `colour` (ten names, RGB from `Light::TINTS`),
  `level` 1 to 5. `light/drawn` is the voice's ring saying what it drew at rest, when it changes and once a second,
  each lasting 3 s (`crates/voice/src/ring_light.rs` `DRAWN_TOPIC`, `drew`); with a computer's pixels it names the
  nearest colour and level (`crates/msgs` `LightRequest.pixels`), which is what Mirror draws.
- `mic1/audio`, `mic2/audio` (`lamp_msgs/Audio`, json+pcm): `{"audio": {sample_rate, channels, sample_format:
  "S16LE", sequence}, "pcm_b64": "..."}` as DESIGN.md says. A topic counts as sound when its `schemaName` is
  `lamp_msgs/Audio` or its name ends in `audio`, `sleep_audio` or `play`.
- `voice/heard`, `voice/said` (`lamp_msgs/Speech`): `text`, `finished`, `request`. `voice/state`: `state`.
- `camera/jpeg` (`foxglove.CompressedImage`): `data` (base64), `format` and `timestamp` (capture time). Every message
  frame's time is read too: a bus message's sending time, by the lamp's clock (lamp-bridge `feeds.rs` `at_ns`).
- The page connects to `ws://<host:port>/` with subprotocol `foxglove.websocket.v1`, subscribes only to what it
  shows (above) and unsubscribes what it no longer shows, advertises a client channel (`encoding` json, `schemaName`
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
  status` clean). Size, by `wc -c` of the four files after `npm run build` on 3 Dec: 1,391,028 bytes (`mirror.js`
  751,476, `lamp.glb` 626,784, `mirror.css` 8,575, `index.html` 4,193).
- `npm run model` only to remake `public/lamp.glb`: it fetches lamp-school's pinned 22 MB model through
  lamp-school's own `place()` into `.model/` (gitignored) and reduces it (meshoptimizer, 1.5 mm, normals
  weighted 0.1: 22,256 triangles, 612 KB, hard to tell from the full model on the page; numbers for other
  settings are in `scripts/model.mjs`). It is reproducible byte for byte.
- `npm run fake:setup` (a venv with `dev/requirements.txt`: websockets 15.0.1, Pillow 11.3.0), then
  `npm run fake -- --port 8765` and open `http://127.0.0.1:8765/`. `--pose 12,-5,-30,-12,10` holds the joints
  (lamp-school degrees), `--light red,5` the light, and `--camera-age 3600` makes every capture an hour old. As
  lamp-bridge does, it puts a camera frame's capture time in the message frame, and refuses a topic that is no
  name (`invalid//topic`) with a status. `mic2/audio` counts its own sequence from 1000, and `mic2/sleep_audio` is
  advertised and silent; `--without mic2/audio` starts a bridge that never has that topic; `--late-capacity
  air/state` holds back the first subscribe to it and refuses it for room `--late-by` seconds later (6 by default). It says `light/drawn` as
  `light/state`, as a ring at rest does; `--no-drawn` stops that (a page may still publish it). `voice/privacy` comes
  92 a second, as on a lamp, and `--lamp-rates` sends the camera at a lamp's 1.67 a second, not 5.
  `--without-service voice/say` leaves a service out; `--refuse-subscribe air/state` refuses the first two subscribes
  to a topic as lamp-bridge refuses a feed it cannot open ("air/state: …"), and an unknown channel's with "there is no
  channel N". As lamp-bridge does since first/kit-origin, it takes a browser's WebSocket only from its own address or
  this machine's loopback, at any port (403 otherwise): Mirror's tests load the page from one fake and reach others on
  127.0.0.1, never from another origin; `--own-origin-only` takes its own page's alone, to show a refusal, and
  `--hold-page S`, for its first S seconds, refuses browsers' WebSockets and never answers a page request. It
  serves `dist/`, so build first.
- `npm test`: Node's own tests of the player, the Listen button, the capture age, the light shown and the link's
  reading of the bridge's statuses and refusals, and the header's address (a stand-in WebSocket and a test clock),
  with no browser (`tests/unit/`, 50 tests; a look at a lamp's page that never answers, aborted after 3 s with
  the retries going on, and one that answers after a newer try began, changing nothing, among them;
  the Reviewer's #9470 probes among them: a refused row closed, or its topic taken back, sets no timer over 1.6 s
  and is asked for afresh when advertised again; two one-topic batches refused for room are both asked again; and,
  from the HOLD at f1d26101b4, a refusal for room 5,001 ms, 6 s or 60 s after the subscribe, for one batch or two, and
  a topic's own refusal 6 s late, still have it asked for again, while a topic heard from is left).
- `npm run test:e2e`: Playwright in this Mac's Chrome (WebGL in SwiftShader), against the fake bridge on 8797.
  Twenty-three tests, all passing on 3 Dec. `tests/switch.spec.ts` (#9502): served by lamp-a.localhost (the browser
  reaches it on loopback, but it is no loopback name to the bridge, as a lamp's address is not), a typed
  lamp-b.localhost opens that lamp's own Mirror, connected; `?lamp=lamp-b…` on lamp A's page says refused and why,
  links B's Mirror and opens no WebSocket; from 127.0.0.1, `?lamp=` reads another fake, and one with
  `--own-origin-only` is said to have turned the page down; and one whose page never answers (`--hold-page 8`)
  is tried again and again, each look at its page aborted, never said to have refused, and connected once it is
  back (on 7c32160db2 it was tried once). `tests/bandwidth.spec.ts`: what one tab reads at a lamp's rates (above:
  under 20,000 B/s, and under 6,000 B/s with the camera closed or but the camera; it read 20,574 B/s before), the
  topics read at load (the eight above), a row read while open and unsubscribed when closed, the camera's likewise,
  a topic another part reads staying read when its row closes, and voice/privacy at 92/s drawn 5 to 11 times in 2 s
  with the newest shown. `tests/review.spec.ts` holds the Reviewer's six findings on #9432 and the
  team's light finding (TEAM-9): a burst of
  100 blocks rendered by Chrome's own OfflineAudioContext peaks at 0.25 for a 0.25 input (1.25 with the old cursor
  rewind) and a steady stream renders gapless; switching mic1 to mic2 loses nothing and keeps no old queue, sequence
  or loudness; a Stop while the start is held wins, and a refused start leaves Listen off; `invalid//topic` shows
  the refusal, twice; a capture an hour old shows "captured 1.0 h ago", dimmed; mic2 chosen and listening stays
  chosen and read through a bridge restart, stays chosen and "not advertised" (mic1 not read) when the bridge comes
  back without it, and plays again when it is back (the old selection code fails this); a purple glow published
  on `light/drawn` over a warm `light/state` turns the ring and the chip purple and stays while it is said once a
  second (the state said every half second meanwhile), and 3 s after it is last said the ring is warm again (Mirror
  reading `light/state` only fails this); a null, an empty and a wrong drawn light leave the warm light current; the
  bridge gone, the warm light is said not to be current, and is current again when it is back; a drawn light alone,
  never said again, turns "not current" with no message; and a code reader's batch on the integration (cae700cf),
  each failing on the page before its fix: voice/say chosen with an edited request stays chosen through a bridge
  restart and is called, is "(not advertised)" with Call refusing when the bridge comes back without it, and is
  chosen again after; a lamp.glb answered 404 keeps "could not be loaded" in the note while the joints are read; a
  refused subscribe to air/state is said in its row and taken on its third asking, and a refused subscribe to a
  topic the page has just published on leaves the publish "sent"; and the fake refuses another origin with 403; and
  a refused mic2/audio row closed before its retry sets no timer over the next 1.6 s (259 at no delay before the fix);
  and air/state refused for room 6 s after its subscribe says so in its row and is then read (it stayed empty before).
  `tests/mirror.spec.ts`:
  (1) connected, the model loads, the drawn pose moves more than 2 degrees
  between two screenshots that differ, the camera shows, `ears/level`'s value changes, rates show, a row opens,
  the filter works, `dev/echo` returns its request, a publish on `mirror/test` comes back as a topic, captions
  come, Listen plays over 20 blocks at "16 kHz · mono", nothing overflows at 900 px, no console errors; (2) a held
  pose and light are read back exactly (12.0, -5.0, -30.0, -12.0, 10.0 degrees; "red · 5") and drawn within 0.2
  degrees, the page says disconnected when the bridge is killed, greys the topics, and recovers when it restarts.
  Screenshots: `~/lamp-tools/lamp-sdk/viewer-shots/` (MIRROR_SHOTS overrides).

## Continuous integration

`.github/workflows/lampos-mirror.yml` runs on Mirror changes, its imported
`lamp-school/src/lamp/` modules, and the workflow itself, for pull requests and
pushes to `lamp-voice` (also manually). Ubuntu 24.04 uses Node 24, Python 3.12,
`npm ci`, `npm run fake:setup`, and `npx --no-install playwright install --with-deps chromium`.
`npm run build` typechecks and rebuilds the page before the Node unit suite
(`tests/unit/*.test.ts`, as in `npm test`) and `npm run test:e2e`.
Only the local fake bridges run; the committed model asset is used without running `npm run model`.

With `CI=true`, Playwright uses its pinned headless Chromium, refuses `test.only`
and an already-running server, and has a ten-minute total deadline, one worker and no retries.
In CI, unit tests use one process at a time and a 60-second timeout per file. JUnit checks require
at least the current case count in every unit/browser file (50 unit and 23 browser cases),
and reject skips and failures; intentional suite reductions must update those floors in review.
Reports, screenshots and browser failure evidence are kept for seven days. CI writes screenshots
to `MIRROR_SHOTS` under the runner temporary directory and has only read permission on the repository.

### Hosted failure evidence (#9808, 8 Dec 2026)

The first hosted Ubuntu run passed 50 unit cases and 20 of 23 browser cases. Its three failures do not yet
establish a Linux root cause. `bandwidth` case 16 sent its subscription but retained the closed preview;
`review` case 13 failed before reaching its closed-row retry-timer assertions; the live Mirror case timed out
waiting for click actionability on the new publish row. That log does not prove the row moved: Playwright's
stability check requires animation frames. Topic previews instead use a 200 ms interval, so missing animation
frames alone cannot explain both preview failures.

Playwright now retains traces on failure (no retry is needed). `tests/failure-diagnostics.ts` adds observation
only for those three exact titles; the other cases in the three importing specs pass straight through.
The selected cases write `failure-external.json` and `failure-browser.json` in their test output directories,
also attached to the test result and covered by CI's existing `test-results/` upload. JSON is retained on passes
too so a local check can verify collection. Assertions, test deadlines, retry count, workers and clicks are unchanged.

- External evidence records CDP WebSocket frame timestamps, runner receipt timestamps, short text frames or binary
  headers, and page errors/console warnings. It is written before querying the page. Final page extraction has a
  two-second **runner-side** deadline; if the page is stuck, the browser file records that fact and the already
  written external file survives. The fixture has its own ten-second setup/teardown budget, not a longer test bound.
- Page evidence wraps existing interval and animation-frame callbacks, observes long tasks and selected row
  mutations/clicks, and records page-local socket receipt times. It adds no browser polling, interval, timeout or
  extra animation-frame loop; review13's `setTimeout` counter is untouched. Final snapshots include target button
  rectangles, previews, desired readers and copied subscription/refusal state; `refusalOf()` is not invoked because
  it can expire state. Interval source/stack metadata distinguishes the row interval from camera/joint intervals.
- Browser and external event rings each retain the newest 4096 entries and report overwritten counts. Error records
  are separately capped at 64, interval metadata at 32, text frames/previews at 2048 characters, and errors at 4096.
  The available time window therefore varies with event rate. Final counters retain interval/frame/long-task maxima
  even when earlier events have rolled out. Incoming binary bodies, including fake camera/audio payloads, are omitted.
- These measurements can perturb scheduling: wrappers/observers, trace snapshots and rectangle reads add work.
  Application rAF callbacks do not measure compositor/GPU completion or Playwright's isolated-world rAF callbacks.
  Long tasks do not attribute GPU waits. Node receipt times, CDP monotonic timestamps and page performance times are
  separate clocks (Node/page time origins are included); Node receipt is not the bridge's socket-send time. No bridge
  enqueue timing is captured. A timed-out page extraction loses page-local buffered evidence, while external evidence
  remains. Final snapshots follow the test's `finally` block, which may already have stopped its fake bridge; use
  the buffered events and trace to distinguish the failure from cleanup. rAF requests can be cancelled by the app,
  so requested/completed counts need not match. CDP `payloadLength` counts text/base64 characters, not wire bytes.
  The fixture reads private Link map shapes and must be revisited if they change.

On another Linux failure, distinguish external arrival from page receipt and interval completion before blaming
rendering. Timely received data/refusal state plus completed row intervals and an unchanged preview points toward
row logic or an exception; delayed page receipt/intervals points toward scheduling. A click stalled with slow rAF
needs frame/layout evidence, not a force click or wider deadline. No GPU/render quality or product changes are included.

Local validation of this instrumentation: Mac, Node 24.23.0 and CI-selected pinned headless Chromium
159.0.8154.6, nice 19, native pools 2, one worker, audio muted, local fake bridges only. `npm run typecheck`
and `npm run build -- --outDir /tmp/tests-mirror-hosted-diagnosis/followup/build` passed; all four rebuilt files
were byte-identical to served `dist/`, so no generated worktree assets were changed. The exact three cases above
ran once, with zero retries: **3 passed (27.9 s)**, including review13's timer-count checks. Both JSON files were
verified for each case and passing traces were discarded. Logs include transient initial fake-bridge connection
refusals and WebGL warnings, but no page exceptions. A runner-only mock of the actual fixture also verified a
stuck page's two-second extraction limit, external evidence written first, original failure propagation, ring
overwrite/truncation, and bypass for an unselected title. The full suite and Linux were not rerun for this change;
Ubuntu's cause remains unproven. Exact local scripts, logs and raw evidence are in
`/tmp/tests-mirror-hosted-diagnosis/followup/`.

## Not verified, and what to do next, in order

1. **With the real lamp-bridge** (`~/code/lampos-kit-bridge`, branch `first/kit-bridge`): seen working on a lamp
   on 2 Dec (reported by the coordinator, not run by this builder). The tests here still run only against
   `dev/fake_bridge.py`; keep it in step with the bridge when either changes.
2. **On a real lamp, still to check:** that the drawn lamp's joint signs and zero match the real lamp's posture
   side by side (lamp-school's convention), Listen's sound against the mic's real rate and the 150 ms lead, and the
   page's frame rate. Mirror subscribes on demand since #9490 (only what the page shows, above): Tests measured it on
   a real lamp in headless Chromium at 15.16 KiB/s a tab with the camera open and 4.96 KiB/s with it closed.
3. **Browsers:** only Chrome (headless, via Playwright) was run; try Safari and Firefox.
4. Mirror replaces the stage's private `step` on its instance (`src/lamp.ts`), and reads `goal`, `pose`, `ring`
   and `sounds`. It throws a plain error if lamp-school renames them; a public `hold(pose, ring)` in `stage.ts`
   would remove that dependency (lamp-school's owner's call).
5. `motion.ts` pulls lamp-school's `clips.json` (about 40 KB) into the bundle through `stage.ts`; an alias to a stub
   would drop it if size gets tight.
6. Possible additions: the ring per pixel when a computer draws pixels (`light/drawn` names only the nearest colour,
   which Mirror shows; the pixels themselves are on `light/request`), the ring's own patterns (breathe, candle,
   pulse), a
   ghost of `commanded` beside `position`, Foxglove layouts (later, as the owner said).
