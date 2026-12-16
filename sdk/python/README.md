# The Python library

`import pai`: [Set up](https://github.com/autonomous-ai/physical-ai/blob/main/sdk/README.md#1-set-up), with a lamp or a simulated one.

## A first program

Save as `hello.py`; run `python hello.py`:

```python
import pai

try:
    with pai.connect():                                # your lamp: ROBOT, from Set up
        print(pai.latest("room/presence"))             # is someone at the desk?
        pai.gesture("nod")                             # a nod, waited for until it has played
        with pai.light("warm", 3) as glow:             # the ring warm while this block runs
            print("the ring shows it:", glow.shown)
            print(pai.say("Hello from my laptop!"))    # said word for word; its outcome
except pai.LampError as error:                         # no lamp, a nod dropped, no word in time
    raise SystemExit(f"no hello: {error}")
```

```text
{'someone': False, 'nobody_s': 4410}
the ring shows it: True
{'outcome': 'spoken'}
```

- A simulated lamp sends no light receipt: `glow.shown` is `None`.
- `pai.connect()` uses the name you give, then `ROBOT`. With rc3, copy the simulator’s `export ROBOT=…` line.
  The rc4 checkout also tries your saved robot, then a single local simulator on macOS or Linux.
  The `with` block closes the connection. A connection is
  the process's that made it: a process forked from that one (multiprocessing, `os.fork`) calls
  `pai.connect()` for its own, and its lights take claims of their own.
- `room/presence` is `{"someone", "nobody_s", "by"}`: someone is true from a face seen or a voice
  heard until 20 s after the last; `nobody_s` counts the seconds since; `by` is `face` or `voice`.
- Asleep, it drops requests (`the body dropped nod: the lamp is asleep`): say "Hey Lamp".

## Calls at a glance

| Call | What it does |
|---|---|
| `pai.connect()` | Connects to the lamp in `ROBOT`, or the one named; `with` closes it |
| `pai.gesture("nod")` | One of the body's own gestures, waited for until played |
| `pai.move(frames, step_ms=600)` | A move of your own, in degrees from standing, waited for until played (`wait=False` only sends) |
| `pai.light(colour, level, seconds=None)` | The ring's light, levels 1 to 5, given back after; `glow.shown`. Colours: `yellow`, `red`, `green`, `blue`, `cyan`, `purple`, `orange`, `pink`, `white`, `warm` |
| `pai.say(text)` | Words aloud, as written; returns the outcome |
| `pai.think_fast(prompt, system=None)` | A line from the lamp's chat model, returned as text: nothing is said unless `say=True`, which has the lamp say it too; `persona=False` for a plain model call |
| `pai.think_slow(task, on_step=print)` | A task for the lamp's agent: its steps as it goes where the lamp sends them (a lamp as shipped doesn't), then its answer; `say=True` has the lamp say the answer, at a quiet moment; `wait=False` returns a task at once, with `.status()` and `.answer()` (no cancel: a task the agent has can't be stopped from here) |
| `pai.listen(topic, seconds=None, timeout=None)` | Each message on a topic as it comes; one not there yet is waited for. `pai.subscribe(topic, fn)` calls `fn` with each |
| `pai.latest(topic)` | A topic's kept value; `None` for an event topic, which keeps none |
| `pai.publish(topic, message, latest=False)` | Your own message on the lamp's bus; `latest=True` keeps the newest for who listens later |
| `pai.flush()` | Waits until all published so far has gone out |
| `pai.deploy(path, always=False)` | Runs your program on a real lamp, as `pai deploy`, with this library if its own is older (`["library"]` says) |
| `pai.call(service, request)` | Any service, with its answer |
| `pai.topics()`, `pai.services()` | What this lamp has; `pai.features()`, what its bridge says it does |
| `pai.run(main)` | Runs your program's `main()` and exits as it returns; Ctrl-C ends it quietly, with 130 |
| `pai.thumbnail(frame)` | A camera frame as a small grey picture, 30 rows of 40, pure Python |

## What raises, what returns

| When | You get |
|---|---|
| the body drops a move or a gesture, or a light can't be asked for | `pai.ServiceError`, saying why |
| `pai.say(text)` isn't spoken | its outcome, returned: `{"outcome": "dropped", "why": ...}` (or `expired`, `refused`, `unsaid`) |
| a gesture the body hasn't, a colour or level the ring hasn't, a move that doesn't begin and end at 0 | `ValueError` at once, nothing sent |
| a frame that isn't five numbers, a request that isn't a dict | `TypeError` at once, nothing sent |
| a frame past a joint's reach | a warning, and the joint goes only as far as it reaches; `ValueError` where `body/limits` gives the joint a `reach` |
| a lamp that says no clock (no `expression/state`) | `light` raises `ServiceError` |
| a topic or service this lamp hasn't | `pai.UnknownTopic` or `pai.UnknownService`, with the name near it |
| no word in time | `pai.Timeout`; no lamp, or a lost connection, `pai.NotConnected` |

All of them but `ValueError` and `TypeError` are a `pai.LampError`.

## Moves and gestures

| A move | What the body takes |
|---|---|
| frames | each `[head pitch, head roll, base yaw, shoulder, elbow]`, degrees from standing (pitch up, yaw to the lamp's right); the first and the last all 0 |
| step | `step_ms` between frames: 40 to 1000 ms, 600 unless given |
| length | (frames − 1) × step: 1.5 to 10 s overall |
| name | 1 to 32 of a-z, 0-9, - and _; unless given, your program's (`peek.py`: `peek`); reuse it: the body keeps 64 names until it restarts |

The body keeps each joint within its reach; this lamp's is in `body/limits`. A frame past it
plays only as far as the joint reaches, with a warning; where `body/limits` gives a joint a
`reach`, such a frame is refused before anything is sent. To give way to talk, ask as a skill:
`pai.move(frames, priority="skill", source="skill:my-show")`.

| Gesture | About | What it looks like |
|---|---|---|
| `nod` | 3 s | the head down and up again: yes |
| `headshake` | 5 s | the base turns side to side, the head rocking with it: no |
| `greeting` | 5 s | it rises and lifts its head: hello |
| `laugh` | 4.5 s | the head tips back and bobs, the arm sinking a little |
| `shy` | 6 s | the head ducks and turns a little away |
| `stretching` | 6.5 s | it stretches up tall, the head lifted |

A folded lamp may drop its first request ("a hand holds it"): stand it up; don't loop.

## Light

`with pai.light("warm", 3):` holds a light until the block ends. `seconds=3` gives it back after
three seconds. To release it yourself, keep `glow = pai.light("warm", 3)` and call `glow.release()`.
`wait=False` returns without waiting for the ring's receipt; `glow.shown` is `None`.
Use it to ask for light before slow work.
Of two lights of the same priority, yours or another program's, the newest shows, and the older
comes back when it ends. `glow.shown` is the ring's word when you asked, not kept up after: read
`light/drawn` for what shows now. A light never given back lapses about 10 s after your program ends. `light/drawn` is what the ring
shows; `light/state` is the person's own setting.

## Your own topics

`pai.publish` queues and returns; `pai.flush()` waits until it has gone out (before a readback,
or ending at once). `latest=True` keeps the newest value for whoever listens later, and the topic
stays after your program ends; an event topic leaves about 10 s after its last publisher.
