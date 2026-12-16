---
name: physical-ai
description: Write, test and debug Python programs for a Physical AI robot or desk lamp using the pai command, ROBOT, bus topics, bridge services and actions. Use when asked to program the lamp, respond to a sensor, control light, voice or motion, or reproduce a problem on a virtual lamp.
---

# Program a robot with pai

Work from the robot's advertised capabilities. For a new program, first
prove one input and one observable result on the virtual lamp. Use hardware
only when the user wants a live run and has identified the target.

## Start on a virtual lamp

Use a Python 3.10+ virtual environment. Once the public release is available,
install it with `python -m pip install physical-ai-sdk`. For a checkout, run
`python -m pip install ./sdk/python` from the repository root instead.
Check `pai --version` in the same environment.

Run `python scripts/try_sim.py` relative to this skill for the
[complete example](scripts/desk.py). To test your own Python file,
run `python scripts/try_sim.py /absolute/path/to/program.py`.
The runner starts `pai sim`, sets `ROBOT` for the child and cleans up.
Use `pai.connect()` without a fixed host so the runner can select the target.

For an interactive session run `pai sim` in one terminal. Activate the same
environment in a second terminal and copy the simulator's printed
`export ROBOT=127.0.0.1:…` line there. Keep the first terminal open.

```sh
pai doctor
pai ls --services
pai echo room/presence --once
```

## Choose the interface

| Need | Use | Verify |
|---|---|---|
| State or an event | `pai.latest` for kept state, `pai.listen` for a stream | Read the field you need. Subscribe before sending an event. |
| A request with a reply | `pai.call("voice/say", {"text": "Hello"})` | Check `outcome`. A reply can report refusal. |
| A named action | Discover with `actions/tools` and invoke through `actions/call` | Check `ok` and observe the resulting state. |
| A gesture that must finish | `pai.gesture("nod", priority="skill", source="skill:desk")` | Check `state`. Sending `body/mood` alone proves only delivery. |

For a new target, start with this read-only probe.

```python
import pai

with pai.connect():
    topics = {item["topic"] for item in pai.topics()}
    if "room/presence" in topics:
        print(pai.latest("room/presence"))
    print(sorted(pai.services()))
```

Use `ROBOT=host:port` for one session. The CLI's `--robot` overrides it.
`pai use` changes the CLI's saved choice. Python needs `ROBOT` or an explicit
host. On a desk lamp, the owner enables Connect SDK in the app. Check
`pai doctor` and `pai ls` before assuming a lamp feature exists on another robot.

Stop on an operator override, privacy refusal or dropped move. Use a temporary
`with pai.light("warm", 3) as glow:` for feedback and check `glow.shown`.
A light action changes the person's setting and can outlast your program.

## Read only what the task needs

- [Bridge](references/bridge.md) for discovery, topic kinds, wire format and custom publications.
- [Calls and actions](references/api.md) for request shapes and completion signals.
- [Patterns](references/patterns.md) for presence transitions and temporary feedback.
- [Camera](references/camera.md) for permission and simulated frames.
- [Outcomes](references/outcomes.md) for refusals, timeouts and recovery.
- [Testing](references/testing.md) for event injection and dropped gestures.
- [Debugging](references/debugging.md) for target selection, diagnostics and optional MCP.
