# Build for your lamp

Python programs for your lamp, written on your own computer: Python 3.10 or newer and one
install, with nothing else to set up or build.

In five minutes your lamp nods at your first command; in ten, it runs your first program. Each
section has a goal, the steps with their exact commands and sample output, and what's next.

**First release:** the bridge, Mirror, lampos-kit **0.1.35**, topics, services, moves,
light, fast/slow thinking and the generated reference. Programs run on your laptop, or on
the lamp itself with `lm deploy`. The skills framework and the simulator are **coming
later**; they are not needed here.

## 1. Set up

**Goal:** `lm`, the lamp's command, and `lamp`, its Python library, on your laptop in a minute.

Your lamp's name is on its label: `lamp-` and four letters or digits, `lamp-1a2b` here. Your
laptop and your lamp share a network, and the lamp's kit is on. To turn it on:

1. Open your lamp in the Autonomous app.
2. On its main page, tap the `</>` button in the top bar (it opens Advanced; on some versions
   it's called Developer).
3. In "For developers", tap **Connect SDK**.
4. Turn it on.

The lamp starts the kit in a few seconds. (An organiser can also run `sudo lamp-setup kit on` on
the lamp.) Installing the laptop library does not turn the kit on. Confirm it with Mirror below.

You need Python 3.10 or newer: `python3 --version` says which you have. A Mac's own is 3.9; get
3.12 with `brew install python@3.12` or `uv python install 3.12`.

```sh
python3 -m venv .venv && . .venv/bin/activate     # Windows: py -m venv .venv, then .venv\Scripts\activate
pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.35/lampos_kit-0.1.35-py3-none-any.whl
```

That's all: this release's library, from GitHub. Its name to pip is `lampos-kit`; in Python it is
`import lamp`. `lm --version` should report `lm 0.1.35 (lampos-kit)`, and `lm doctor` says
whether it is your lamp's: when it isn't, it gives the line for your lamp's.

**No lamp yet?** `lm fake` starts a pretend lamp on this computer and prints the line to run,
`export LAMP=127.0.0.1:PORT`; every `lm` command and program then uses it, until Ctrl-C. It has
a lamp's topics, voice/say, a body (gestures and moves, said on body/gesture), the ring's word
on each light, and think fast and slow; nothing moves or speaks. In your own tests the same is
`lamp.testing`: `bridge = lamp_bridge()`, then `FakeBody(bridge)`, `FakeRing(bridge)` and
`FakeAgent(bridge)`, and `lamp.connect(f"127.0.0.1:{bridge.port}")`. The bridge alone isn't a
lamp: without `FakeBody`, `lamp.gesture` and `lamp.move` wait 2.5 s and raise "no body/gesture",
and `lamp.light` raises "no clock" (`FakeBody` also says `expression/state`, the lamp's clock);
without `FakeRing` a light's `shown` stays None; without `FakeAgent`, think slow has no agent.

On a Mac, let your terminal reach the lamp: in System Settings > Privacy & Security > Local
Network, turn on the app you start Python from (Terminal, VS Code, Cursor), then quit the app and
open it again; a new tab or window isn't enough. Without it, `lm` and your programs get
`[Errno 65] No route to host`. If Python runs under tmux, SSH, a background job or an AI agent, no
app shows up in that list: run it from Terminal.app instead, or reach the lamp through a forward
on this computer, `LAMP=127.0.0.1:PORT` (an address alone, `LAMP=<the lamp's IP>`, is held back
the same way).

**Next:** find your lamp.

## 2. Find your lamp, and make it nod

**Goal:** your lamp nods at your very first command.

<!-- checked: fake -->
```console
$ lm find lamp-1a2b
lamp-1a2b.local  192.168.1.42
$ export LAMP=lamp-1a2b.local
$ lm call body/mood '{"gesture": "nod"}'
sent: true
played nod
```

`sent` reports delivery to the body; `played` reports the body's matching completion.
Observe the actual lamp separately; delivery alone does not prove a nod. (On Windows,
`set` for `export`; any `lm` command also takes `--lamp lamp-1a2b.local`.) At night your lamp
sleeps and drops what it's asked, and `lm` says so: `the body dropped nod: the lamp is asleep`.
Say "Hey Lamp" to wake it, then try again. Not found, or no nod? `lm doctor` checks each step,
and says how to fix it:

<!-- checked: read-only -->
```console
$ lm doctor
ok    python 3.12.10, websockets 16.1.1, lampos-kit 0.1.35
ok    the lamp: lamp-1a2b.local
ok    lamp-1a2b.local is 192.168.1.42
ok    192.168.1.42:8765 takes connections
ok    the bridge answers: lamp-bridge, foxglove.websocket.v1, 118 topics, 20 services
ok    think fast is on: lm fast, lamp.think_fast
ok    lampos-kit 0.1.35 here, as on your lamp
all good: lm ls lists what the lamp has
```

**Learned:** `lm` reaches your lamp by its name. **Next:** look around.

## 3. See your lamp

**Goal:** see what the lamp sees and does, before any code.

<!-- checked: fake -->
```console
$ lm mirror
http://192.168.1.42:8765/
```

That opens Mirror in your browser, by the lamp's address (a browser may not find a `.local`
name): the lamp in 3D moving as the real one moves, its camera live, what its microphone hears,
and every topic's live value, with a box to publish and one to call a service. Watch the joint
values and topic updates; don't move the lamp by hand to test the drawing. The same, from your
terminal:

<!-- checked: read-only -->
```console
$ lm echo room/presence --once
someone: false
nobody_s: 4410
---
$ lm hz body/joint_states --seconds 3
average rate: 11.53 a second (window: 13)
average rate: 12.00 a second (window: 25)
average rate: 12.17 a second (window: 38)
```

`lm ls` lists this lamp's topics; `lm ls --services` lists its services. Counts vary
with the build and the programs running; the doctor output above is one recorded example. `lm echo` prints a topic's messages as they
come (Ctrl-C ends it): nobody has been at this desk for 4,410 seconds. `lm hz` says how often a
topic speaks: the joints, twelve times a second.

**Learned:** all the lamp does is topics, which tell, and services, which do. **Next:** code.

## 4. Your first program

**Goal:** ten lines that listen to the lamp for 5 seconds, say hello, and end.

Save this as `hello.py`, then run `python hello.py`:

```python
import lamp

with lamp.connect():                                        # the lamp in LAMP (2.), or a name or address
    try:
        for presence in lamp.listen("room/presence", seconds=5, timeout=2):  # 5 s; 2 s quiet ends it
            print(presence)                                 # is someone at the desk?
    except lamp.Timeout:
        print("(the lamp went quiet)")
    except lamp.NotConnected as error:
        raise SystemExit(f"no hello: {error}")
    print(lamp.say("Hello from my laptop!"))                # word for word
```

```text
{'someone': False, 'nobody_s': 4410}
{'someone': False, 'nobody_s': 4411}
{'someone': False, 'nobody_s': 4412}
{'someone': False, 'nobody_s': 4413}
{'someone': False, 'nobody_s': 4414}
{'someone': False, 'nobody_s': 4415}
{'outcome': 'spoken'}
```

`room/presence` is `{"someone": true or false, "nobody_s": seconds, "by": "face" or "voice"}`:
`someone` turns true as soon as a face is seen or a voice heard, and false 20 s after the last;
`nobody_s` is how long nobody has been there, in whole seconds from the last face or voice (0
while someone is), and `by` says what last showed someone, only while someone is. It comes once
a second while the eyes look, and at once when `someone` changes; while they don't, nothing.
`seconds=5` ends the listening after 5 seconds, and `timeout=2` sooner if the lamp goes quiet
for 2; if the connection drops, the program says why and never says hello. The `with` block
closes the connection however it ends, Ctrl-C too. A say's answer is its outcome: `spoken`, or
`dropped`, `refused` or `muted`, with `why`.

**Learned:** `connect`, `listen` and `call`, the heart of it. **Next:** the lamp's brains and body.

## 5. Think, and move

**Goal:** a line from the lamp's chat model, a task for its agent, and a move of your own.

**Example output.** The model and the agent write their own words, so yours will differ:

<!-- checked: fake -->
```console
$ lm fast "Greet someone who just sat down, in one short sentence."
Welcome back! Your desk missed you.
$ lm slow "Check tomorrow's weather here."
queued
starting
working
step 1: call web_search
step 2: reply
Sunny tomorrow, 24 C.
```

**Think fast** is the chat model the voice uses: about a second, with no key on your laptop. It
answers as the lamp; add your own instructions with `--system` (`system=`), and `--no-persona`
(`persona=False`) makes it a plain model call, for JSON or labels.
**Think slow** is the lamp's agent (OpenClaw or Hermes): seconds to minutes, its task's state
as it changes (and every 10 s how long it has been at it), each step as it goes, then its answer.

A **move** of your own: a small turn right, then left. Keep pitch and roll still.

<!-- checked: fake -->
```console
$ lm move '[[0,0,0,0,0],[0,0,15,0,0],[0,0,0,0,0],[0,0,-15,0,0],[0,0,0,0,0]]'
played move
```

| A move | What the body takes |
|---|---|
| frames | each `[head pitch, head roll, base yaw, shoulder, elbow]`, degrees from standing (pitch up, yaw to the lamp's right); the first and the last all 0 |
| step | `step_ms` (`--step-ms`) between frames: 40 to 1000 ms, 600 unless given |
| length | (frames − 1) × step: 1.5 to 10 s overall |
| name | 1 to 32 of a-z, 0-9, - and _ |

The body keeps each joint within its reach. On the tested hackathon lamp the base
turns about ±22° from home (250 counts), head pitch about 13° up to 1° down from standing,
and roll is fixed. These observations are not universal limits; read this lamp's `body/limits`. Where the lamp says how far a move may
take a joint, a frame past that is refused before anything is sent, naming the joint and the
degrees; one past a joint's window is said, and the joint goes only as far as it reaches.
`played` is the body's word once the move is over; `lamp.move` waits for it too (`wait=False`
only sends), and says the body's reason when it drops one. The body's own gestures are
`lamp.gesture("nod")`, which also waits for completion. `lamp.GESTURES` lists familiar names;
`body/limits.gestures`, when supplied, lists the names this body accepts. The six, as they look:

| Gesture | About | What it looks like |
|---|---|---|
| `nod` | 3 s | the head down and up again: yes |
| `headshake` | 5 s | the base turns side to side, the head rocking with it: no |
| `greeting` | 5 s | it rises and lifts its head: hello |
| `laugh` | 4.5 s | the head tips back and bobs, the arm sinking a little |
| `shy` | 6 s | the head ducks and turns a little away |
| `stretching` | 6.5 s | it stretches up tall, the head lifted |
`body/gaze` does nothing on a folded lamp. Have the organiser stand it first;
a small `lamp.move` request can begin by unfolding the arm. A folded lamp's first request may be dropped with
“a hand holds it”, even without someone touching it. Stop and ask the organiser to check;
do not automatically resend or disable the guard.

A move's name is like a file name: reuse it; changing the frames under the same name replaces the
move. The body keeps 64 names until it restarts, and drops a new one past that, so `lm move` names
its moves `move` (`--name` for another), and `lamp.move` uses a stable name from your
program's file or folder. Give `name="my-move"` to choose it explicitly. A program
that should give way to talk asks as a skill: `--priority skill --source skill:my-show`, or
`lamp.move(frames, priority="skill", source="skill:my-show")`.

**Learned:** reflexes are your code on topics; think fast and think slow are the lamp's two brains.
**Next:** light and your own topics.

## 6. Light and your own topics

With a connection open, `with lamp.light("warm", 3):` holds a temporary light until the
block ends; `lamp.light("blue", 2, seconds=3)` releases it after three seconds.
Colours are named and brightness is 1–5. Other requests may outrank yours.
`light/drawn` reports the visible ring; `light/state` is the person's lasting setting.
`glow.shown` can be `True`, `False` or `None` when the ring has not confirmed a result.

`lamp.publish` queues a message and returns: it doesn't wait for the bridge, and nothing
confirms it. `lamp.flush()` waits until all published so far has gone out: before reading back
what you published, or ending at once (`close()`, and the end of a `with` block, flush too). A
topic you make appears to listeners within about 2 seconds.
`lamp.publish("demo/score", {"points": 1}, latest=True)` keeps the newest value for someone
who listens later. Without `latest=True`, your own topic carries events without keeping one;
on a topic the lamp declares latest, such as `room/presence`, it keeps yours as the newest.
A declared topic's kind cannot be overridden. A topic you made with `latest=True` stays, with
its value, after your program ends; an event topic you made leaves the channel list about ten
seconds after its last publisher leaves, and a later publisher makes it appear again.
See [tutorial 4](tutorials/04-publish.md) for a complete program and readback.

## 7. Go further

- [Tutorials](tutorials/): step by step, from your first topic to your first reflex.
- [Cookbook](examples/): whole programs to run and change.
- [Concepts](concepts.md): body, senses and brains; topics and services; who talks to whom.
- [The `lm` command guide](cli.md): every command, including `lm deploy` to run your program
  on the lamp.
- [Reference](reference/): every topic and service, generated from the lamp's sources.
- **Coming later:** the skills framework and the simulator. Links to those components
  elsewhere in the checkout do not make them part of this release.
- [Hackathon runbook](HACKATHON.md): organiser and team checklists.

| You want | In Python | With `lm` |
|---|---|---|
| Every topic and service | `lamp.topics()`, `lamp.services()` | `lm ls` |
| A topic's messages | `lamp.listen(topic)`, `lamp.subscribe(topic, fn)`: one not there yet is waited for | `lm echo topic` |
| A topic's kept value | `lamp.latest(topic)` | `lm echo topic --once` |
| How often a topic speaks | | `lm hz topic` |
| Your own message on the bus | `lamp.publish(topic, message)`; `latest=True` keeps the newest for who listens later; `lamp.flush()` waits until it has gone out | `lm pub topic '{"n": 1}'`, `--latest` |
| A service | `lamp.call(service, request)` | `lm call service '{...}'` |
| Words aloud, as written | `lamp.say(text)` (again once, if not made in time) | `lm call voice/say '{"text": "...", "exact": true}'` |
| The ring's light, given back after | `with lamp.light("warm", 3) as glow:` (ten colours, levels 1 to 5; each its own, the newest shown); `glow.shown` says whether the ring showed it. `light/drawn` shows what the ring shows; `light/state` is the person's base setting | |
| A camera frame as a small grey picture | `lamp.thumbnail(frame)`: 30 rows of 40, pure Python | |
| Which library you have | `lamp.__version__` | `lm --version` |
| Think fast, as the lamp | `lamp.think_fast(prompt, system=None)`; `persona=False` for a plain model call | `lm fast "..."`, `--no-persona` |
| Think slow | `lamp.think_slow(task, on_step=print)` | `lm slow "..."` |
| A move, and whether it played | `lamp.move(frames)` (`wait=False` only sends) | `lm move '[[...]]'` |
| One of the body's own gestures | `lamp.gesture("nod")` | `lm call body/mood '{"gesture": "nod"}'` |
| To see it all | | `lm mirror` |
| No lamp yet: a pretend one | `from lamp.testing import lamp_bridge, FakeBody, FakeRing, FakeAgent` | `lm fake` |

Errors are `lamp.NotConnected`, `Timeout`, `UnknownTopic`, `UnknownService` and `ServiceError`,
all `lamp.LampError`; `lm` exits 0 when all went well, 1 when a call failed (a say the lamp
didn't make too: dropped, refused, muted or expired), 2 for a command it can't run, 3 when it
can't reach the lamp, and 130 when Ctrl-C stopped it before it finished.
With `--json` every command writes JSON Lines, one document a line, a failure as
`{"error", "exit"}` too. A topic your
programs made goes away about 10 s after none publishes it any more, and comes back with the next.

## 8. Troubleshooting

Start with `lm doctor`: it checks each step to the lamp, and says how to fix the one that fails.

1. **`error: externally-managed-environment`** from pip: make and activate the venv first (1).
   **`lampos-kit ... here is older than your lamp's`**: run the line `lm doctor` gives, your
   lamp's release from GitHub.
2. **`... doesn't resolve`** or `nodename nor servname provided`: check the name on the lamp's
   label, or use its address from your router's list of devices, as `--lamp 192.168.1.42`.
3. **`No route to host`** on macOS: allow your terminal (or IDE) under System Settings > Privacy &
   Security > Local Network, then quit the app and open it again; a new tab or window isn't
   enough. The browser asks on its own, so `lm mirror` still gives Mirror's address.
4. **`no topic 'room/presense' on this lamp; did you mean 'room/presence'?`**: a typo; `lm ls`
   lists them. A topic you just published shows up within 2 seconds. Without a timeout, a
   listen waits for a topic not there yet (a teammate's program not started), saying once the
   name near it when there is one.
5. **`the body dropped ...: the lamp is asleep`**: say "Hey Lamp" to wake it, then try again.
   Another reason, or **`outcome: dropped`** from a say: the lamp was busy (talking with someone,
   held by a hand, or private); try again. **`... failed: no such socket`**: that part of the lamp
   isn't running.

What raises and what returns, so a program knows what to catch:

| When | You get |
|---|---|
| the body drops a move or a gesture, or a light can't be asked for | `lamp.ServiceError`, saying why (`move`, `gesture`, `light`) |
| `lamp.say(text)` isn't spoken | its outcome, returned: `{"outcome": "dropped", "why": ...}` (or `refused`, `muted`); check it |
| a gesture the body hasn't, a frame past a joint's reach, a colour or level the ring hasn't | `ValueError` at once, nothing sent |
| a lamp that says no clock (no `expression/state`) | `light` raises `ServiceError`: it is timed on the lamp's clock |
| a topic or service this lamp hasn't | `lamp.UnknownTopic` or `lamp.UnknownService`, with the name near it |
| no word in time | `lamp.Timeout`; no lamp at all, or a lost connection, `lamp.NotConnected` |

All of them but `ValueError` are a `lamp.LampError`.

Foxglove also connects at `ws://lamp-1a2b.local:8765` (integration later).
