# Build for your lamp, like ROS

Your lamp runs a bridge on port 8765. From your laptop you see every topic on the lamp, listen to
them, publish to them and call the lamp's services, as you would with ROS.

## Install

On your laptop (Python 3.10 or newer), in a folder of your own, in about a minute:

```sh
python3 -m venv .venv && . .venv/bin/activate     # on Windows: py -m venv .venv, then .venv\Scripts\activate
pip install "https://github.com/autonomous-ai/lampOS/archive/refs/heads/first/kit-python.zip#subdirectory=lampOS/dev/python"
```

PyPI's `lamp` is someone else's, so for now install from GitHub only.

On the lamp, the bridge is on in developer mode (coming in the kit's unit; until then the first
builder starts it).

## No lamp? Run the sim

From the kit checkout, run `uv run --project lampOS/dev/sim lamp-kit-sim`, open
`http://localhost:8765` in your browser, and point your Python program at
`lamp.connect("localhost")`. Mirror shows the MuJoCo lamp and its head camera.
Type a line in the simulator terminal to publish it on `voice/heard`.
[Simulator services, model and examples](sim/README.md)

## Open Mirror

Open Mirror: `http://lamp-xxxx.local:8765` in any browser, with nothing to install. It shows the
lamp in 3D moving as the real one moves, its camera, its microphone, and every topic's live value,
with a box to publish and a box to call a service.

## Connect from Python

The laptop and the lamp must be on the same network. On macOS, allow your terminal (or IDE) under
System Settings → Privacy & Security → Local Network, or Python can't reach the lamp. The browser
asks on its own.

Your first program listens to the lamp for 5 seconds, says hello, and ends. Save it as `hello.py`
and run `python hello.py`:

```python
import time

import lamp

lamp.connect("lamp-xxxx.local")                  # your lamp's name or address
until = time.monotonic() + 5
for presence in lamp.listen("room/presence"):    # once a second: is someone at the desk?
    print(presence)
    if time.monotonic() > until:
        break
print(lamp.call("voice/say", {"text": "Hello from my laptop!"}))
lamp.close()
```

```text
{'someone': False, 'nobody_s': 4410}
{'someone': False, 'nobody_s': 4411}
...
{'outcome': 'spoken'}
```

## Reference: every call

```python
import lamp

lamp.connect("lamp-xxxx.local")             # your lamp's name or address, or set LAMP and connect()
lamp.topics()                               # [{"topic": "room/presence", "type": "lamp_msgs/RoomPresence"}, ...]
lamp.services()                             # ["body/mood", "think/fast", "think/slow", "voice/say", ...]
for m in lamp.listen("room/presence"): ...  # each message as a dict, as it comes
lamp.subscribe("body/joint_states", print)  # or a function called with each one
lamp.latest("air/state")                    # the kept value, or None
lamp.publish("my/topic", {"x": 1})          # any topic; a new one is made
lamp.call("voice/say", {"text": "Hello"})   # the say's outcome: {"outcome": "spoken"}
other = lamp.connect("lamp-yyyy.local")     # a second lamp: other.listen(...), other.call(...)
lamp.close()                                # or: with lamp.connect("lamp-xxxx.local"):
```

`lamp.move(frames, step_ms=600)` plays your own move: frames of degrees from standing for head pitch (up), head roll, base yaw (right), shoulder and elbow, from and back to `[0, 0, 0, 0, 0]`.

A call returns the lamp program's own answer: a say's result is its outcome, `spoken` or else
`dropped`, `refused`, `muted` and the like, with `why`. When the bridge itself can't carry a call
out (no such socket, say), it raises `lamp.ServiceError`.

Errors are `lamp.NotConnected`, `Timeout`, `UnknownTopic`, `UnknownService` and `ServiceError`, all
`lamp.LampError`. Runnable examples, each `python <file> lamp-xxxx.local`, are in
[python/examples](python/examples); `joint_states.py` prints where the lamp's joints are.

## Reflexes, think fast, think slow

**Reflexes**: your program reacting to topics in milliseconds. After two hours at the desk, the lamp
stretches and suggests a break ([sitting_nudge.py](python/examples/sitting_nudge.py)):

```python
since = None
for presence in lamp.listen("room/presence"):  # {"someone": bool, "nobody_s": int}
    now = time.monotonic()
    if presence["someone"]:
        if since is None:
            since = now
        if now - since >= 2 * 60 * 60:
            lamp.call("body/mood", {"gesture": "stretching"})
            lamp.call("voice/say", {"text": "Two hours already. Time to stand up and stretch?"})
            since = now
    elif presence["nobody_s"] >= 5 * 60:  # five minutes away is a break
        since = None
```

**Think fast**: about a second, the voice's own chat model ([think_fast.py](python/examples/think_fast.py)):

```python
line = lamp.think_fast("Say something kind to someone who has worked all afternoon.",
                       system="You are a desk lamp. Answer in one short sentence.")
lamp.call("voice/say", {"text": line})
```

**Think slow**: the lamp's agent (OpenClaw or Hermes), seconds to minutes. Like a ROS action, it
reports each step and returns the answer ([think_slow.py](python/examples/think_slow.py)):

```python
answer = lamp.think_slow("Check tomorrow's weather where I am.",
                         on_step=lambda step: print(step["n"], step["kind"], step["tool"]))
if answer:
    lamp.call("voice/say", {"text": answer})
```

Foxglove also connects at `ws://<lamp>:8765` (integration later).
