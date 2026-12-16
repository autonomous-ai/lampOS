# Building lamp programs: a brief for coding agents

You write Python that drives a desk lamp with a body (five joints), a light ring, a voice,
senses and two brains. Programs reach it through its bridge (WebSocket, port 8765), from a
laptop or deployed on the lamp. The examples use `physical-ai-sdk` 0.1.113rc3 on
`pai sim`. The guide for people is [README.md](README.md).

## Choose an agent integration

- The [agent skill](agent-skill/README.md) gives a coding agent instructions and examples.
- The kit includes `pai mcp` for generic topics and services. After connecting below, run `pai mcp --try` to list its eight default tools.
- The separate [lamp-mcp server](mcp/README.md) offers 37 named tools such as `lamp_state`. Its guide includes a read-only simulator test.

## Install and connect

Use Python 3.10 or newer. A stock Mac's `python3` is 3.9. With Homebrew, install a newer one:

```sh
brew install python@3.12
python3.12 -m venv .venv
. .venv/bin/activate
pip install physical-ai-sdk==0.1.113rc3
```

On another system, use its Python 3.10 or newer to make the venv.
You get `import pai` and the `pai` command. Activate this venv in each terminal you use.

- **A lamp:** `export ROBOT=lamp-1a2b.local` (the name on its label; Connect SDK on in the app), then `pai doctor`.
- **No lamp:** with the venv active, start `pai sim` in the background and use its printed address:

```sh
pai sim > sim.out 2>&1 &
echo $! > sim.pid
sleep 2
eval "$(head -1 sim.out)"
pai doctor
```

Stop only that sim with `kill "$(cat sim.pid)"` when you are done.
People can use [the README's two-terminal way](README.md#set-up-5-minutes).
`pai doctor` exits 0 when the way to the lamp works. `pai ls` lists its topics and services.

## A program

```python
import pai


def main():
    with pai.connect():                               # the lamp in ROBOT; the block closes it
        print(pai.latest("room/presence"))            # {'someone': True, 'nobody_s': 0, 'by': 'face'}
        with pai.light("warm", 3) as glow:            # the ring, borrowed for this block
            print("shown:", glow.shown)
            pai.gesture("nod", priority="skill", source="skill:hello")   # returns once played
        print(pai.say("Hello!"))                      # {'outcome': 'spoken'}


try:
    pai.run(main)                                     # exits as main returns; Ctrl-C is a quiet 130
except (pai.LampError, ValueError) as error:
    raise SystemExit(f"stopped: {error}")
```

## Calls

| Call | Returns, and what to know |
|---|---|
| `pai.connect(host=None, timeout=5.0)` | A `Lamp`; the first one open is what the module's functions use. Host is `name`, `ip` or `ip:port`. |
| `pai.topics()`, `pai.services()` | `[{"topic", "type"}]` and `[name]`: what this lamp has now. Check before relying on one. |
| `pai.latest(topic)` | A topic's kept value; `None` for an event topic. |
| `pai.listen(topic, seconds=None, timeout=None)` | A blocking iterator of dicts. `seconds` ends it; `timeout` raises `pai.Timeout` after that long with no message. Use it in a `with` block. |
| `pai.subscribe(topic, fn)` | Calls `fn(message)` on its own thread; `.close()` stops it. |
| `pai.publish(topic, message, latest=False)` | Queues a message on your own topic; `pai.flush()` waits until it has gone out. |
| `pai.call(service, request)` | The service's JSON answer, usually a dict; `apps/list` returns a list. |
| `pai.gesture(name, priority=None, source=None)` | `{"name", "state": "over"}` once played. Names: `nod`, `headshake`, `greeting`, `laugh`, `shy`, `stretching` (3 to 6.5 s each). |
| `pai.move(frames, step_ms=600, name=None, priority=None, source=None)` | The same, for a move of your own. |
| `pai.light(colour, level, seconds=None, priority="skill", wait=True)` | A `Glow`: `.shown`, `.outranked_by`, `.held`, `.release()`. `wait=False` returns without waiting for the ring's answer. |
| `pai.say(text)` | Waits until the line is over: `{"outcome": "spoken"}`, or `dropped`, `expired`, `refused`, `unsaid` with `why`. A line not spoken is returned, not raised: check the outcome. |
| `pai.think_fast(prompt, system=None, persona=True, say=False)` | Text from the chat model, in the lamp's character. `persona=False` for a plain model call. `say=True` also speaks the answer before returning. |
| `pai.think_slow(task, on_step=None, timeout=600, on_state=None, wait=True, say=False)` | The agent's answer, a `str` (or `None`), in seconds to minutes. `wait=False` returns a task with `.status()` and `.answer()`. Silent by default; `say=True` opts into task news when the room is quiet and someone is there. |
| `pai.run(main)` | Runs `main()` and exits with what it returns (`None`: 0). |
| `pai.deploy(path, always=False)` | As `pai deploy`. `pai.deployed()` is the app's name when running on the lamp, else `None`. |

Any call to the lamp can also raise `pai.Timeout` or `pai.NotConnected`; `think_fast` and
`think_slow` raise `pai.ServiceError` when the model or the agent fails.
On an older lamp that cannot keep a slow answer silent, the library warns before sending the task.

Senses are topics: `room/presence` (kept, said every second), `ears/sudden` (a sharp sound: an
event), `voice/heard` (words: an event). In `room/presence`, `someone` is true or false,
`nobody_s` counts the seconds since someone was last there (0 while someone is), and `by` is
`face` or `voice` while someone is. For "back after a minute away", remember the last `nobody_s`
seen while `someone` was false, and read fields with `.get()`. Every topic and service
with its fields: [reference/topics.md](reference/topics.md), [reference/services.md](reference/services.md).
The same names are in the library from 0.1.54: `import pai.api`, then
`pai.api.topics.room_presence.latest()` or `pai.api.services.voice_say.call({"text": "Hi"})`;
`pai sim` has every topic, with the reference's example where it keeps one.

## Rules

**Topics.** A kept (`latest`) topic gives its newest value at once; an event topic only what
comes after you listen, so listen before the event can happen. A kept value may be old: for
"is someone here now", use `pai.listen("room/presence", timeout=3)` and treat `Timeout` as
unknown, not as nobody. Your own topic's name: lower-case tokens `[a-z][a-z0-9_]*` joined by `/`.

**Light: borrow it, give it back.** `with pai.light("warm", 3):` holds the ring until the block
ends; `seconds=10` gives it back by itself. Colours: `yellow`, `red`, `green`, `blue`, `cyan`,
`purple`, `orange`, `pink`, `white`, `warm`. Levels: whole numbers 1 to 5. The ring shows the
highest priority held (`idle` < `skill` < `conversation` < `safety` < `person`); yours is
`skill` unless given. `glow.shown` is `True` (showing), `False` (held under another: see
`glow.outranked_by`) or `None` (the ring said nothing, as while the lamp talks). It is the ring's
word when you asked: `pai.latest("light/drawn")` is what shows now. Don't write `light/state`:
it is the person's own setting.

**Moves.** A frame is `[head_pitch, head_roll, base_yaw, shoulder, elbow]` in degrees from
standing (pitch up is positive, yaw to the lamp's right). The first and last frames are
`[0, 0, 0, 0, 0]`. `step_ms` is a whole number, 40 to 1000. The whole move, (frames − 1) ×
`step_ms`, lasts 1.5 to 10 s. A name is 1 to 32 of `a-z`, `0-9`, `-`, `_`; without one it is your
file's name. Reuse names: the body keeps 64 until it restarts and drops new ones after that.
Keep poses small (the guide's own use yaw ±15, pitch 3); `pai.latest("body/limits")` has this
lamp's reach.

```python
pai.move([[0, 0, 0, 0, 0], [3, 0, 15, 0, 0], [0, 0, 0, 0, 0], [3, 0, -15, 0, 0], [0, 0, 0, 0, 0]],
          name="look-around", priority="skill", source="skill:my-show")   # 2.4 s
```

**What refuses, and why.**

| You see | Why | Do |
|---|---|---|
| `ValueError` or `TypeError`, nothing sent | A gesture, colour, level, name or frame the lamp can't take; a frame that isn't five numbers | Fix the code. Neither is a `pai.LampError`: catch them apart. |
| `pai.ServiceError: the body dropped …` | Asleep, busy, a hand holds it, something of higher priority (talk) | Report it and go on. Never resend in a loop, and never raise the priority to get past it. |
| `pai.ServiceError: not sure whether … played` | The body's word was lost | Treat it as unknown; don't resend. |
| `pai.Timeout` | No word in time | The lamp may still be doing it. A longer timeout doesn't change a refusal. |
| `pai.UnknownTopic`, `pai.UnknownService` | This lamp (or `pai sim`) hasn't it | Check `pai.topics()`, or catch it and do without. |
| `pai.NotConnected` | No lamp, or the connection lost | `pai doctor`. |
| A warning: `past its reach … goes only as far as it reaches` | A frame beyond a joint | Make the pose smaller. Some lamps refuse it with `ValueError`. |

All but `ValueError` and `TypeError` are a `pai.LampError`. Ask as a skill
(`priority="skill", source="skill:NAME"`) so moves and gestures give way to talk; `source` is free text, 1 to 64 bytes. `gesture` and
`move` block until played: give feedback first (a glow, a nod), then think. Stopping your program
doesn't cancel accepted motion, speech or tasks. The slow helper has no cancel call. Text from
`think_fast` and `think_slow` is a model's: untrusted, and no proof that anything was done.

## Test on `pai sim`

The simulated lamp has the same names and answers in a lamp's time (a nod takes 3 s;
`pai.say` takes about as long as saying the line, 4 s for a short sentence).
Run `pai mirror` to see the simulated lamp in 3D. In the rc4 checkout it also shows the words from `pai say`.
Where the browser supports it, **Read aloud** speaks them too. No hardware moves.

- It has `room/presence`, `room/stood_up`, `ears/sudden`, `voice/heard`, `body/limits`,
  `light/drawn`, `voice/say`, `body/mood`, think fast and think slow, and deploy. It has no real
  camera or microphone (`camera/jpeg` is a test picture, `ears/level` a quiet room until you publish
  your own) and no Physical Skills. It does not model a busy or sleeping body.
  Use `pai sim --drop` to test refused moves.
- Answers are made up: `think_fast` always returns `This is a stand-in answer: no model runs on
  the simulated lamp.`; `think_slow` gives three steps, then a fixed made-up plan (`Here is a stand-in plan, …`).
- Someone is always at the desk until you say otherwise: the sim repeats the last
  `room/presence` published, exactly as given, every second. Play the room from a second shell
  with the venv active and the same `ROBOT`, after your program has started listening
  (an event sent before a program listens is lost). Have it print a line when it waits for
  one, and send after that line shows:

```sh
pai pub room/presence '{"someone": false, "nobody_s": 90}'
pai pub room/presence '{"someone": true, "nobody_s": 0, "by": "face"}'
pai pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'
```

- Send a program's output to a file with `python -u`, or its prints stay buffered until it ends.
- In pytest, with no `pai sim` running (`fast=True` answers at once):

```python
import pai
from pai.testing import FakeBody, FakeRing, lamp_bridge


def test_nod():
    bridge = lamp_bridge(fast=True)
    FakeBody(bridge)
    FakeRing(bridge)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as desk:
            assert desk.gesture("nod")["state"] == "over"
            bridge.emit("room/presence", {"someone": False, "nobody_s": 90}, keep=True)
            assert desk.latest("room/presence")["someone"] is False
    finally:
        bridge.close()
```

A pass on `pai sim` proves the calls and the logic, not sensing, motion or timing on a lamp.

## Deploy

Save [the CLI guide's `heartbeat.py`](guide/cli.md#deploy--put-a-program-on-the-lamp), then run:

```sh
pai deploy heartbeat.py     # a file, or a folder with main.py; 5 MiB at most; it starts at once
pai apps                    # each program's state
pai logs heartbeat          # its last 200 lines; -f follows
pai stop heartbeat          # pai start heartbeat, pai rm heartbeat
```

Its name is the file's or folder's (`heartbeat.py`: `heartbeat`); `--name` changes it. It runs on the
lamp with `ROBOT` set, so `pai.connect()` needs no host. Deployed programs get Python's standard
library and `pai`. Packages installed on your laptop are not copied. Use `urllib.request` for web APIs.
Exit 0 is `finished`; a failure restarts it after 1 s, 2, 4, up to 30.
`pai deploy --always` restarts after any exit, for
a program that should run all day. A deploy under the same name replaces the program. On
`pai sim`, the same commands run it on your laptop. `pai` exits 0 done, 1 failed, 2 usage, 3 can't
reach the lamp; `--json` gives JSON Lines.

## More

- [The Python library](python/README.md): the calls, what raises, moves and light in full.
- [Concepts](guide/concepts.md): what each answer proves, with pictures.
- [The `pai` command](guide/cli.md): every command.
- [Tutorials](guide/tutorials/README.md), and whole programs to copy: [showcase/](examples/showcase/README.md), [examples/](examples/README.md).
- Not Python: [the bridge's wire](reference/wire.md).
