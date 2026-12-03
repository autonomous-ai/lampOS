# Developer kit v1 · lampos-kit 0.1.35

Build a lamp program on your laptop, see its inputs in Mirror, then run it on
the lamp. This first version brings the bridge, Mirror, the Python library and
`lm`, think fast, think slow, deploy and the generated reference together.

## Install and connect

Use Python 3.10+ and a virtual environment. The laptop and lamp must share a
network. Turn on **Connect SDK** in the app: in v1 that switch also enables the
kit. Teams do not need shell access. The organiser's fallback is
`sudo lamp-setup kit on` on the lamp; see the [runbook](HACKATHON.md).

```sh
python3 -m venv .venv
source .venv/bin/activate
pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.35/lampos_kit-0.1.35-py3-none-any.whl
export LAMP=lamp-xxxx.local
lm --version
lm doctor
lm mirror
```

Replace `lamp-xxxx` with the physical label. Expect `lm 0.1.35 (lampos-kit)`.
The release wheel is published when the library lands; if the asset is not yet
available, ask the organiser. Installation needs internet access or the
organiser's cached wheel and dependencies. The Python import remains `lamp`;
PyPI's unrelated package named `lamp` is not this kit.

## What developers can do

| Included in v1 | Use it for |
|---|---|
| Bridge | Discover topics/services, subscribe to JSON data, publish your own topics and call services on the lamp over port 8765. `lm ls` shows the current inventory. |
| Mirror | Open the lamp's browser dashboard: 3D joint view, camera, microphone listening, heard/said captions, topic values, Publish and Call controls. Available streams depend on the lamp and its privacy settings. |
| Python + `lm` | Write reflexes with `lamp.listen`; read `lamp.latest`; keep your own state with `lamp.publish(..., latest=True)`. Event topics do not retain a value. |
| Body and light helpers | `lamp.move` and `lamp.gesture` wait for body completion by default and report supplied refusal reasons. `lamp.light(colour, level)` borrows the ring, released by its context manager or duration. |
| Think fast | Ask the lamp's configured chat model for a short answer. `lamp.think_fast(prompt)` returns text; `persona=False` requests a plain model response. It does not speak automatically. |
| Think slow | Give the lamp's agent a task with `lamp.think_slow(task, on_step=print)`. It follows the task to its final answer; progress appears when the agent reports it. |
| Generated reference | Browse [topic fields and service shapes](https://github.com/autonomous-ai/lampOS/tree/first/kit-integration/lampOS/dev/reference). |
| Deploy | Copy a Python file or folder to the lamp, start it, inspect its state/logs, and stop or remove it with `lm`. |

The [quick card](QUICKCARD.md) has ten copyable calls. The
[tutorials](https://github.com/autonomous-ai/lampOS/tree/first/kit-integration/lampOS/dev/tutorials)
and [cookbook](https://github.com/autonomous-ai/lampOS/tree/first/kit-integration/lampOS/dev/examples)
provide complete programs.

## Deploy a program

After testing your `team.py` on the assigned lamp from your laptop:

```sh
lm deploy team.py
lm apps
lm logs team
lm stop team
lm start team
```

Deploy accepts a Python file or a folder whose default entry is `main.py`, up
to 5 MiB. A program can use `lamp.connect()` without a host: its `LAMP` points
to the local lamp. `lamp.deployed()` returns its app name from `LAMP_APP`.

An exit 0 means **finished** and stops automatic restarts in the current bridge
session. After the bridge saves the finished record, that state survives restart
until `lm start` or another deploy. If saving fails or shutdown interrupts it,
the program may start again. A failure restarts after 1, 2, 4 … up to 30 seconds;
a run of at least 30 seconds resets that delay. Use
`lm deploy team.py --always` only when it should restart even after exit 0.
`lm logs team -f --seconds 10` follows logs for a bounded window;
`lm rm team` stops and removes the deployed program.

## Known limits and checks before use

- **Network and permissions:** mDNS and laptop-to-lamp traffic must work on the
  shared LAN. On macOS, allow Local Network for the terminal/IDE and browser;
  quit and reopen the terminal app after changing its permission.
- **Lamp-side packages:** the tested lamp runs Python 3.11 in isolated mode.
  Deploy does not install laptop dependencies; `numpy`, `requests`, `PIL` and
  `cv2` were absent on that lamp. Use `lamp.thumbnail` for small JPEG previews.
- **Motion:** use an awake, standing lamp with space around it. The tested
  base admits about ±22° (250 counts); pitch has little travel and roll is
  fixed. Check that lamp's `body/limits`. A folded first move may be refused
  with “a hand holds it”; ask the organiser, without automatically resending.
  Reuse move names: the body keeps at most 64 sent names until restart.
- **Results and stopping:** raw `body/mood`/`body/gaze` delivery is not completed
  motion. Speech can continue after submission. Ctrl-C stops local waiting,
  not an already-submitted move, speech or remote task. Task news may announce
  independently of a program that explicitly speaks the final answer.
- **Service readiness:** fast and slow need their configured lamp-side services.
  RC2 testing found an intermittent tutorial-04 topic readback failure and an
  unavailable fast socket on that test lamp. Those results are not a claim
  that v1 has passed the release recheck; organisers must verify their chosen
  build. A quick slow task may finish without progress lines.
- **Topics:** a client-created event topic leaves the channel list about ten
  seconds after its last publisher leaves. A declared latest topic keeps its
  channel and value after the publisher leaves; this is not durable storage.
- **Coming later:** the skills framework and simulator.

Ask the organiser/help desk named on your lamp card for help. Bring the label,
library version, `lm doctor` output and exact error. Release publication,
clean-laptop installation, venue access and human timing remain checks for the
actual released build; these notes alone do not certify them.
