# No lamp? Run the sim

From the kit checkout, start the five-joint MuJoCo lamp with Python 3.10 or newer:

```sh
uv run --python 3.12 --project lampOS/dev/sim lamp-kit-sim
```

On Intel macOS, use CPython 3.10–3.13. The project selects the MuJoCo 3.2.7 Intel wheel.

Open <http://localhost:8765> for Mirror. In a second terminal run your usual program with `lamp.connect("localhost")`. An environment with `pip install -e ./lampOS/dev/sim` can run `lamp-kit-sim` directly. The source launch serves the checkout’s `lampOS/dev/mirror/dist`. A wheel built from that checkout also carries those assets, so a laptop with the wheel can run Mirror offline. If testing the components from separate worktrees, pass `--mirror-dir /path/to/lampOS/dev/mirror/dist`.

Type a line in the simulator terminal to publish it on `voice/heard`. The desk occupant enters four seconds into each 36-second cycle and leaves at 25 seconds. A scripted clap and changing room level drive the sound starters. Try the kit’s `new_gesture.py localhost` to watch a movement through to completion, or publish `{"on":true,"colour":"green","level":4}` on `light/command` to change the ring. Press Ctrl-C to stop.

The head JPEG is a live MuJoCo render. A separate process renders the latest joint, person and ring state. If the graphics backend fails, restart the simulator after fixing the backend to resume the camera. Joints and services continue during a camera failure. Joint positions and commanded positions on the bus are radians from encoder middle, increasing with counts on all five axes. A `body/mood` move uses the body’s five encoder **offsets from standing**, in pitch, roll, yaw, shoulder, elbow order. Custom moves follow the native name, frame, reach and speed limits with the product unit’s 250-count yaw reach. Listen on `body/gesture` for admission or refusal after the service acknowledges delivery. A second equal- or lower-priority move is refused while the first continues; a higher-priority move can interrupt it. An omitted priority is `conversation`. The desk XML uses the kinematics, actuators, camera mount and room from `tools/mujoco`, with primitive link geometry. Inertias, motor gains and the camera mount are estimates. The room, tracked face and sound events are synthetic.

The simulator publishes the standing V2 fixture’s five joint windows in encoder counts on `body/limits`. Its pitch starts at the observed command of 1696, below the reported 1864–2029 window. A further upward pitch request holds that command. A request back toward the window can move it. The same rule applies to each joint after move admission, including gaze commands. MuJoCo supplies feedback, quantized to the lamp’s encoder resolution. The fixture represents one lamp and posture. [FT-10 profile and trace](https://github.com/autonomous-ai/lampOS/pull/9444#issuecomment-7350814491)

`voice/say` prints its text and uses the installed system speech program when available. Use `--silent` for print-only speech. `think/fast` returns a fixed local greeting by default. Setting `LAMP_SIM_OPENAI_KEY` explicitly enables model requests to OpenAI from this process. Set `LAMP_SIM_MODEL` to select the model (default `gpt-4o-mini`). The key stays in the simulator environment. Other services, including `think/slow`, are listed and reply with the Foxglove service failure `not in the sim`.

The server listens on loopback. Use `--port` for another port and pass the same port to your client. Linux rendering needs an OpenGL driver, or Mesa EGL on a headless host. Set `MUJOCO_GL` before starting to select another supported backend.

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

The six `apps/*` services are advertised but return `serviceCallFailure` with
`not in the sim`, as does `think/slow`; no application process or agent is run.
The slow-thinking starter and plan-evening therefore demonstrate their explicit
unsupported-service path, not a completed plan. Run programs on your laptop
against `LAMP=localhost`. Unknown or unsupported named gestures emit `dropped`
instead of silently playing a nod. Custom move admission and the FT-10 joint
windows remain unchanged. Simulated speech does not reproduce native quiet,
expiry or audio-drain policy, and optional provider calls are outside these
local checks.

Contracts were checked against `dev/reference` and the message definitions in
`first/kit-integration` at `3649ae31a974bd9252efee827475304403cbdfda`.
