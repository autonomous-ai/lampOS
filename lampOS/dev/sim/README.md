# No lamp? Run the sim

From the kit checkout, start the five-joint MuJoCo lamp with Python 3.10 or newer:

```sh
uv run --python 3.12 --project lampOS/dev/sim --with-editable ./lampOS/dev/python lamp-kit-sim --mirror-dir /path/to/kit/lampOS/dev/mirror/dist
```

Replace `/path/to/kit` with the integration checkout that contains built Mirror assets. The standalone simulator branch does not contain that build.

On Intel macOS, use CPython 3.10–3.13. The project selects the MuJoCo 3.2.7 Intel wheel.

Open <http://localhost:8765> for Mirror. In a second terminal run your usual program with `lamp.connect("localhost")`. An environment with `pip install -e ./lampOS/dev/python -e ./lampOS/dev/sim` can run `lamp-kit-sim` directly. The source launch serves the checkout’s `lampOS/dev/mirror/dist`. A wheel built from that checkout also carries those assets, so a laptop with the wheel can run Mirror offline. If testing the components from separate worktrees, pass `--mirror-dir /path/to/lampOS/dev/mirror/dist`.

Type a line in the simulator terminal to publish it on `voice/heard`. The desk occupant enters four seconds into each 36-second cycle and leaves at 25 seconds. A scripted clap and changing room level drive the sound starters. Try the kit’s `new_gesture.py localhost` to watch a movement through to completion, or publish `{"on":true,"colour":"green","level":4}` on `light/command` to change the ring. Press Ctrl-C to stop.

The head JPEG is a live MuJoCo render. A separate process renders the latest joint, person and ring state. If the graphics backend fails, restart the simulator after fixing the backend to resume the camera. Joints and services continue during a camera failure. Joint positions and commanded positions on the bus are radians from encoder middle, increasing with counts on all five axes. A `body/mood` move uses the body’s five encoder **offsets from standing**, in pitch, roll, yaw, shoulder, elbow order. Custom moves follow the native name, frame and speed limits. Admission keeps pitch/roll/yaw/shoulder/elbow offsets within 200/200/250/350/350 counts. The recorded product lamp admitted the small recipe move but refused 341 yaw counts at its 250-count limit, even with app/map switches enabled; the simulator also admits 250 and refuses 251. Playback clamps apply only to admitted requests. [Physical result and withdrawn wider-admission finding](https://github.com/autonomous-ai/lampOS/pull/9460#issuecomment-7354254340). Listen on `body/gesture` for admission or refusal after the service acknowledges delivery. Custom moves and supported named gestures both retain their requested priority while playing. A second equal- or lower-priority request is refused while the first continues; a higher-priority request can interrupt it. An omitted or null priority is `conversation`; other values must be `idle`, `skill`, `conversation`, `safety` or `person`. The desk XML uses the kinematics, actuators, camera mount and room from `tools/mujoco`, with primitive link geometry. Inertias, motor gains and the camera mount are estimates. The room, tracked face and sound events are synthetic.

The simulator publishes the standing V2 fixture’s five joint windows in encoder counts on `body/limits`. Its pitch starts at the observed command of 1696, below the reported 1864–2029 window. An upward (fewer-count) pitch request holds that command. Gaze can move the underlying pose toward the window. A gesture is an offset over that persistent pose, bounded using the pose as its reference; when the gesture ends it returns there. For example, the simulated nod goes from 1696 toward 1776 and back, so repeated nods do not ratchet the head upward. This is a conservative fixture model, not a reconstruction of the native reach map. The recorded joint windows are preserved; each joint also has `reach: {low, high}` with the RC2 admission distances in encoder counts, indexed by joint name. This does not add an unverified `app_reach` flag. MuJoCo supplies feedback, quantized to the lamp’s encoder resolution. The fixture represents one lamp and posture. [FT-10 profile and trace](https://github.com/autonomous-ai/lampOS/pull/9444#issuecomment-7350814491)

`voice/say` prints its text and uses the installed system speech program when available. Use `--silent` for print-only speech. `think/fast` returns explicit canned greetings, farewells and stretch suggestions according to the prompt, or a short prompt echo. These are deterministic fixtures, not a simulated model. Speech accepts at most 900 UTF-8 bytes and no control characters, as the native text request does. Setting `LAMP_SIM_OPENAI_KEY` explicitly enables model requests to OpenAI from this process. Set `LAMP_SIM_MODEL` to select the model (default `gpt-4o-mini`). The key stays in the simulator environment. Other services, including `think/slow`, are listed and reply with the Foxglove service failure `not in the sim`.

The server listens on loopback. TCP-only discovery probes close quietly; other WebSocket handshake errors remain visible. Use `--port` for another port and pass the same port to your client. Linux rendering needs an OpenGL driver, or Mesa EGL on a headless host. Set `MUJOCO_GL` before starting to select another supported backend.

From the repo root, run the simulator tests with:

```sh
uv run --python 3.12 --project lampOS/dev/sim --with pytest --with-editable ./lampOS/dev/python python -m pytest lampOS/dev/sim/tests
```

## Showcase topics and temporary light

The simulator advertises `ears/classes`, `room/activity`, `voice/state` and
`expression/state` with the real `lamp_msgs` types and `latest` kind. It sends
sound scores every 500 ms, room/voice state every second, and expression state
every 200 ms. Expression's `stamp` uses this simulator session's clock ID,
host-monotonic microseconds and an increasing sequence. Use that stamp for a
light claim; a clock ID from a previous simulator session is ignored.

`light/state` is the person's lasting setting. `light/request` is an event: its
claim selects a temporary light by priority and original arrival order among
equals. Renewing a claim keeps its place. Requests lapse after their
`until_us` (at most 30 seconds ahead); expired requests release their light.
`light/drawn` reports the selected output, including restoration to the lasting
setting. A new `light/command` suppresses older below-person claims, including
continuous renewals. At most 16 sources are held. Pattern, pixel and fade fields
are validated, but render as their representative steady light: breathing,
pixel pulses and smooth fades are not simulated. Expiry is checked on the
physics loop, so it is subject to host scheduling latency.

The scene now supplies music scores and paired claps. Its short sittings never
establish the real two-minute posture baseline: `room/activity` remains
`at_desk` or `away`, with `baseline: false`. `room/stood_up` reports the actual
21-second synthetic sitting. To demonstrate the unchanged `see-you` program's
long-sitting action, use its `--now` option; the default scene does not simulate
a 30-minute sitting. Start `hello-nod` before a fresh simulator's first arrival
at four seconds, since subsequent short absences do not meet its minute-away
gate. For a short focus-buddy demonstration, publish `{"minutes":0.05}` on its
`focus/start` topic. This exercises focus → break-time, not its full 25-minute
focus or two-minute departure/return cycle.

The `think/slow` service returns `serviceCallFailure` with `not in the sim`;
no agent is run. The slow-thinking starter and plan-evening therefore demonstrate
their explicit unsupported-service path, not a completed plan. Run programs on
your laptop against `LAMP=localhost`, or deploy them into the local simulator
as described below. Unknown named gestures emit `dropped` with
`reason: "not a gesture this body has"` instead of silently playing a nod. Custom move admission follows the observed product limits described above; the
recorded FT-10 joint windows remain the playback fixture. Simulated speech does not reproduce native quiet,
expiry or audio-drain policy, and optional provider calls are outside these
local checks.

Contracts were checked against `dev/reference` and the message definitions in
`first/kit-integration` at `3649ae31a974bd9252efee827475304403cbdfda`.

## Input and sensor contracts

A lasting light command must include `on`, `colour` and `level`; partial
commands are rejected and leave the setting unchanged. A non-null gaze face
must include numeric `x`, `y`, `size` and `turned`, with no extra fields.
The native lamp has no built-in `wave`; the simulator refuses it too.

`air/state` repeats every five seconds. `mic1/audio` and `mic2/audio` are
synthetic silence only: JSON containing an `audio` header and `pcm_b64`, as
on the kit bridge. Each block is 20 ms of 16 kHz mono S16LE (640 bytes), with
an increasing sequence; host scheduling can skip blocks. Tutorial 07 can
inspect both JPEG and audio counts without reading a physical microphone.
These blocks do not reproduce speech recognition or acoustic behavior.

## RC2 body and topic contracts

These additions match RC2 `first/kit-integration` at `984ca4e500`, the topic
lifetime change `9df893894e` and the deployed-app policy `bc96d910ed`. They are
checked with lampos-kit 0.1.32 (`95e769fbcb`).

`body/limits.gestures` lists all 21 native public names. Each built-in is a
coarse 900 ms motion sketch, **not the native recorded trajectory**. Use
`--moves /path/to/moves` to load custom JSON moves at startup: these are also
listed and can be played by name. The folder accepts at most 64 non-hidden
`.json` files and 1,024 entries; each move is at most 256 KiB and must pass
native-style frame, reach, speed and name validation. Invalid files are
reported while other valid files load; an oversized folder loads none.

Sending a whole move keeps its name in a separate pool of 64 names until
restart. Reuse names, like file names. These sent moves are neither added to
`body/limits.gestures` nor playable later by just their name. Registered file
names cannot be replaced by a sent move. Replacing sent moves is bounded by
the native 4 MiB accounting for superseded frames/names. Refusal events include
a plain `reason`; `why` carries the arbitration wording. The simulator always
uses arbitration; it does not reproduce source/by/mark identities or an
arbitration-off body.

Client `publish(..., latest=True)` retains the last value for a late listener;
event publications are not retained. Declared kinds cannot be overridden.
An undeclared topic still advertises the native `json` / `unknown` metadata;
its publisher's kind determines retention. Client-created channels disappear
10 seconds after their last publisher disconnects or unadvertises, clearing
the cached value and subscriptions and freeing a channel slot. A publisher
returning during that grace keeps the channel; one returning afterward gets a
new channel ID. Simulator-owned topics remain. Raw client topic names follow
the bus's lowercase token, reserved-word and length rules.

## Deploy into the local simulator

The launch command above installs the checkout's SDK into the simulator's
interpreter. The six `apps/*` services run actual local Python children with
`-I`, the deployed folder and that same SDK on their import path. `LAMP` points
to this simulator; `LAMP_APP` holds the app name, also returned by
`lamp.deployed()`. Children get a small environment without the simulator's
model keys. They run as your computer user; isolated Python is not a process
security sandbox, and this does not reproduce the lamp's Python 3.11 package
inventory. Without the SDK installed, the simulator reports apps unavailable
while the other services continue.

`LAMP=localhost lm deploy program.py` (or `client.deploy(path)`) uses these
services. An exit 0 becomes `finished` and stays finished across a supervisor
restart; `lm start` runs it again. Failures restart after 1, 2, 4 … up to 30
seconds, resetting after a run of at least 30 seconds. Deploy with `--always`
(or `always=True`) to restart after exit 0 as well. List and log replies use
the bridge's shapes, and each app keeps its last 200 log lines.

By default app files live in a private temporary directory, removed on clean
shutdown. Pass `--apps /path/to/private/app-store` to retain them between
simulator runs; unfinished apps resume, while stopped/finished apps stay so.
Use one simulator per store. Ctrl-C stops managed process groups before
cleanup. Graceful shutdown and cancellation are covered; recovery of children
left by SIGKILL of the simulator is not implemented. Deploys are bounded to
5 MiB, 1,024 files and 64 apps, with at most eight concurrent mutations.
