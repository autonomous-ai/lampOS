# No lamp? Run the sim

From the kit checkout, start the five-joint MuJoCo lamp with Python 3.10 or newer:

```sh
uv run --project lampOS/dev/sim lamp-kit-sim
```

Open <http://localhost:8765> for Mirror. In a second terminal run your usual program with `lamp.connect("localhost")`. An environment with `pip install -e ./lampOS/dev/sim` can run `lamp-kit-sim` directly. The source launch serves the checkout’s `lampOS/dev/mirror/dist`. A wheel built from that checkout also carries those assets, so a laptop with the wheel can run Mirror offline. If testing the components from separate worktrees, pass `--mirror-dir /path/to/lampOS/dev/mirror/dist`.

Type a line in the simulator terminal to publish it on `voice/heard`. The desk occupant enters four seconds into each 36-second cycle and leaves at 25 seconds. A scripted clap and changing room level drive the sound starters. Try the kit’s `new_gesture.py localhost` to watch a movement through to completion, or publish `{"on":true,"colour":"green","level":4}` on `light/command` to change the ring. Press Ctrl-C to stop.

The head JPEG is a live MuJoCo render. Joint positions and commanded positions on the bus are radians from encoder middle, increasing with counts on all five axes. A `body/mood` move uses the body’s five encoder **offsets from standing**, in pitch, roll, yaw, shoulder, elbow order. The desk XML takes its kinematics, standing pose, actuators, camera mount and room from `tools/mujoco`; it uses primitive link geometry. Inertias, motor gains and the camera mount are estimates. The room, tracked face and sound events are synthetic.

`voice/say` prints its text and uses the installed system speech program when available. Use `--silent` for print-only speech. `think/fast` returns a fixed local greeting by default. Setting `LAMP_SIM_OPENAI_KEY` explicitly enables model requests to OpenAI from this process. Set `LAMP_SIM_MODEL` to select the model (default `gpt-4o-mini`). The key stays in the simulator environment. Other services, including `think/slow`, are listed and reply with the Foxglove service failure `not in the sim`.

The server listens on loopback. Use `--port` for another port and pass the same port to your client. Linux rendering needs an OpenGL driver, or Mesa EGL on a headless host. Set `MUJOCO_GL` before starting to select another supported backend.

From the repo root, run the simulator tests with:

```sh
uv run --project lampOS/dev/sim --with pytest --with-editable ./lampOS/dev/python python -m pytest lampOS/dev/sim/tests
```
