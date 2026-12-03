# Lamp teams · quick card

**Core kit · lampos-kit · Python 3.10+ · laptop development + deploy**

**Connect.** Join the organiser's LAN. Match `lamp-xxxx` to your lamp's label.
Turn on **Connect SDK** in the app; in v1 it also enables the kit.
Before handing out a lamp, the organiser sets it to stand at **full height (100%)** in the app.
Install the library with the one line in [the start page](../dev/README.md#1-set-up),
using its virtual environment setup. In that active environment:

```sh
export LAMP=lamp-xxxx.local
lm --version
lm doctor
lm mirror
```

If the release download is unavailable, ask the organiser.
`doctor` explains connection failures. `mirror` opens the lamp's IP URL in your
browser. On macOS, allow **Local Network** for your terminal/IDE and browser;
quit and reopen the terminal app after changing its permission. `lm ls` lists
topics; `lm ls --services` lists services. Their counts vary.

**Ten calls.** Put one chosen row inside the connection below, indented four
spaces. Save as `team.py`, then run `python team.py`. Do not run all rows at once.

```python
import time
import lamp

frames = [[0]*5, [0, 0, 3, 0, 0], [0]*5]  # small base turn, then home
with lamp.connect(timeout=5):
    print(lamp.topics())  # replace this line with one row below
```

| Use | Inside the connection |
|---|---|
| 1 · List topics | `print(lamp.topics())` |
| 2 · Read the latest joints | `print(lamp.latest("body/joint_states", timeout=2))` |
| 3 · Listen for five seconds | `for p in lamp.listen("room/presence", seconds=5, timeout=2): print(p)` |
| 4 · Keep your team's value | `lamp.publish("demo/score", {"points": 1}, latest=True)` |
| 5 · Say one line | `print(lamp.call("voice/say", {"text": "Hello!"}, timeout=15))` |
| 6 · Play a named gesture | `print(lamp.gesture("nod", timeout=20))` |
| 7 · Play your frames | `print(lamp.move(frames, step_ms=1000, name="team-turn", timeout=20))` |
| 8 · Borrow the light | `with lamp.light("blue", 3): time.sleep(2)` |
| 9 · Think fast | `print(lamp.think_fast("One short desk-break tip.", timeout=15))` |
| 10 · Think slow | `print(lamp.think_slow("One desk-break tip. Do not use tools.", on_step=print, timeout=60))` |

**Read the result.** Move/gesture wait for the body's completion; a refusal
raises `ServiceError` with its reason. Use an awake, standing lamp with clear
space; ask the organiser about a refusal instead of resending. Reuse move names.
Light levels are 1–5; the block gives the temporary light back. Observe
`light/drawn`; `light/state` is the lasting setting. Latest topics keep their channel and value
for late listeners after the publisher leaves. Client-created event topics leave
the channel list about 10 seconds after their last publisher leaves. A latest result of `None` means no sample. A quiet listen can raise `Timeout`
before five seconds.

Fast returns text; slow returns a final answer, with progress when available.
Both need configured lamp services. Task news may also announce. Ctrl-C stops
local waiting; submitted speech, motion or a remote task may continue.

**Help.** Stop the program and visit the organiser/help desk named on your lamp
card. Bring the lamp label, `lm --version`, `lm doctor` output and exact error.
Do not send keys, camera/audio recordings or private task text.
[Full runbook](HACKATHON.md) · [Start and tutorials](../dev/README.md).
**Deploy:** `lm deploy team.py`, then `lm apps` and `lm logs team`.
See [v1 notes](../dev/RELEASE.md#deploy-a-program) for the lamp's packages and restart policy.
The generated reference is included in v1.
**Physical Skills, no code:** Part 2 of the start page; `lm skill push NAME` puts one on the lamp.
**No lamp?** Run `lm sim` and use the `export LAMP=…` line it prints: Parts 1 and 3 of the start page work on it
(nothing moves, speaks, sees or hears). Part 2's Physical Skills need a lamp with Connect SDK on.
