# No lamp? Run the sim

From the kit checkout, start the five-joint MuJoCo lamp with Python 3.10 or newer:

```sh
uv run --python 3.12 --project lampOS/dev/sim lamp-kit-sim
```

On Intel macOS, use CPython 3.10–3.13. The project selects the MuJoCo 3.2.7 Intel wheel.

Open <http://localhost:8765> for Mirror. In a second terminal run your usual program with `lamp.connect("localhost")`. An environment with `pip install -e ./lampOS/dev/sim` can run `lamp-kit-sim` directly. The source launch serves the checkout’s `lampOS/dev/mirror/dist`. A wheel built from that checkout also carries those assets, so a laptop with the wheel can run Mirror offline. If testing the components from separate worktrees, pass `--mirror-dir /path/to/lampOS/dev/mirror/dist`.

Type a line in the simulator terminal to publish it on `voice/heard`. The desk occupant enters four seconds into each 36-second cycle and leaves at 25 seconds. A scripted clap and changing room level drive the sound starters. Try the kit’s `new_gesture.py localhost` to watch a movement through to completion, or publish `{"on":true,"colour":"green","level":4}` on `light/command` to change the ring. Press Ctrl-C to stop.

The head JPEG is a live MuJoCo render. A separate process renders the latest joint, person and ring state. If the graphics backend fails, restart the simulator after fixing the backend to resume the camera. Joints and services continue during a camera failure. Joint positions and commanded positions on the bus are radians from encoder middle, increasing with counts on all five axes. A `body/mood` move uses the body’s five encoder **offsets from standing**, in pitch, roll, yaw, shoulder, elbow order. Custom moves follow the native name, frame, reach and speed limits with the product unit’s 250-count yaw reach. Listen on `body/gesture` for admission or refusal after the service acknowledges delivery. The desk XML uses the kinematics, actuators, camera mount and room from `tools/mujoco`, with primitive link geometry. Inertias, motor gains and the camera mount are estimates. The room, tracked face and sound events are synthetic.

The simulator publishes the standing V2 fixture’s five joint windows in encoder counts on `body/limits`. Its pitch starts at the observed command of 1696, below the reported 1864–2029 window. A further upward pitch request holds that command. A request back toward the window can move it. The same rule applies to each joint after move admission, including gaze commands. MuJoCo supplies feedback, quantized to the lamp’s encoder resolution. The fixture represents one lamp and posture. [FT-10 profile and trace](https://github.com/autonomous-ai/lampOS/pull/9444#issuecomment-7350814491)

`voice/say` prints its text and uses the installed system speech program when available. Use `--silent` for print-only speech. `think/fast` returns a fixed local greeting by default. Setting `LAMP_SIM_OPENAI_KEY` explicitly enables model requests to OpenAI from this process. Set `LAMP_SIM_MODEL` to select the model (default `gpt-4o-mini`). The key stays in the simulator environment. Other services, including `think/slow`, are listed and reply with the Foxglove service failure `not in the sim`.

The server listens on loopback. Use `--port` for another port and pass the same port to your client. Linux rendering needs an OpenGL driver, or Mesa EGL on a headless host. Set `MUJOCO_GL` before starting to select another supported backend.

From the repo root, run the simulator tests with:

```sh
uv run --python 3.12 --project lampOS/dev/sim --with pytest --with-editable ./lampOS/dev/python python -m pytest lampOS/dev/sim/tests
```
