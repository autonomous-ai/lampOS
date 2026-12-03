# Build for your lamp

Write Python on your own computer that makes your lamp nod, light up, speak and think, then run
it on the lamp itself. One install, the `lamp` library and its `lm` command; nothing to build.

**First release:** the bridge, Mirror, lampos-kit **0.1.37**, topics, services, moves, light,
fast/slow thinking, deploy and the generated reference. The skills framework and the simulator
are **coming later**; they are not needed here.

<a id="1-set-up"></a>

## Set up (5 minutes)

**1. Python 3.10 or newer.** `python3 --version` says which you have. A Mac's own is 3.9; get
3.12 with `brew install python@3.12` or `uv python install 3.12`.

**2. The one install line,** this release's library from GitHub, in a fresh environment:

```sh
python3 -m venv .venv && . .venv/bin/activate     # Windows: py -m venv .venv, then .venv\Scripts\activate
pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.37/lampos_kit-0.1.37-py3-none-any.whl
```

Its name to pip is `lampos-kit`; in Python it is `import lamp`, and it brings the `lm` command.
`lm --version` should report `lm 0.1.37 (lampos-kit)`.

**3. Turn the kit on in the app.** Open your lamp in the Autonomous app, tap the `</>` button in
the top bar of its main page (Advanced; on some versions, Developer), then in "For developers"
tap **Connect SDK** and turn it on. The lamp starts the kit in a few seconds. (An organiser can
also run `sudo lamp-setup kit on` on the lamp.) Installing the library doesn't turn it on.

**4. Point `lm` and your programs at your lamp, and check the way there.** Your lamp's name is
on its label: `lamp-` and four letters or digits, `lamp-1a2b` here. Your laptop and the lamp
share a network.

<!-- checked: fake -->
```console
$ lm find lamp-1a2b
lamp-1a2b.local  192.168.1.42
$ export LAMP=lamp-1a2b.local
```

(On Windows, `set` for `export`; any `lm` command also takes `--lamp lamp-1a2b.local`.) Then
`lm doctor` checks each step to the lamp, and says how to fix the one that fails:

<!-- checked: read-only -->
```console
$ lm doctor
ok    python 3.12.10, websockets 16.1.1, lampos-kit 0.1.37
ok    the lamp: lamp-1a2b.local
ok    lamp-1a2b.local is 192.168.1.42
ok    192.168.1.42:8765 takes connections
ok    the bridge answers: lamp-bridge, foxglove.websocket.v1, 118 topics, 20 services
ok    think fast is on: lm fast, lamp.think_fast
ok    lampos-kit 0.1.37 here, as on your lamp
all good: lm ls lists what the lamp has
```

When your library is older than your lamp's, `lm doctor` gives the install line for your lamp's.

**On a Mac,** let your terminal reach the lamp: in System Settings > Privacy & Security > Local
Network, turn on the app you start Python from (Terminal, VS Code, Cursor), then quit the app and
open it again; a new tab or window isn't enough. Without it, `lm` and your programs get
`[Errno 65] No route to host`. If Python runs under tmux, SSH, a background job or an AI agent, no
app shows up in that list: run it from Terminal.app instead, or reach the lamp through a forward
on this computer, `LAMP=127.0.0.1:PORT` (an address alone, `LAMP=<the lamp's IP>`, is held back
the same way).

## Write your first program

Save this as `hello.py`, then run `python hello.py`:

```python
import lamp

try:
    with lamp.connect():                                # your lamp: LAMP, from Set up
        print(lamp.latest("room/presence"))             # is someone at the desk?
        lamp.gesture("nod")                             # a nod, waited for until it has played
        with lamp.light("warm", 3) as glow:             # the ring warm while this block runs
            print("the ring shows it:", glow.shown)
            print(lamp.say("Hello from my laptop!"))    # said word for word; its outcome
except lamp.LampError as error:                         # no lamp, a nod dropped, no word in time
    raise SystemExit(f"no hello: {error}")
```

```text
{'someone': False, 'nobody_s': 4410}
the ring shows it: True
{'outcome': 'spoken'}
```

Line by line:

- `lamp.connect()` connects to the lamp in `LAMP` (or give its name, `lamp.connect("lamp-1a2b.local")`).
  The `with` block closes the connection however it ends, Ctrl-C too, and makes it the one the
  module's calls use.
- `lamp.latest("room/presence")` is the topic's kept value: `{"someone": true or false,
  "nobody_s": seconds, "by": "face" or "voice"}`. `someone` turns true as soon as a face is seen
  or a voice heard, and false 20 s after the last; `nobody_s` is how long nobody has been there,
  in whole seconds (0 while someone is); `by` says what last showed someone, only while someone
  is. It comes once a second while the eyes look; while they don't, there is nothing to read.
- `lamp.gesture("nod")` asks the body for one of its own gestures and waits until it has played.
  At night the lamp sleeps and drops what it's asked: `the body dropped nod: the lamp is asleep`.
  Say "Hey Lamp" to wake it, then try again.
- `lamp.light("warm", 3)` holds the ring warm, level 3 of 5, until its block ends, then gives it
  back. `glow.shown` is the ring's word on it: True once shown, False when another light outranks
  it, None when the ring said neither.
- `lamp.say(text)` says the text word for word and returns its outcome once said: `spoken`, or
  `dropped`, `refused` or `muted`, with `why`.
- `lamp.LampError` is every way it can fail: no lamp, a dropped nod (`ServiceError`), no word in
  time (`Timeout`). The program says why, and never says hello after a failure.

## Learn by building

The [tutorials](tutorials/), one small program each, in order:

1. [Connect and open Mirror](tutorials/01-connect.md): see the lamp, then connect from Python.
2. [See and listen to topics](tutorials/02-topics.md): read the joints and a kept value.
3. [Say one word and request one nod](tutorials/03-services.md): call a service, read its reply.
4. [Publish your own topic](tutorials/04-publish.md): put your own JSON on the bus, and read it back.
5. [Your first reflex](tutorials/05-reflex.md): a nod when someone sits down.
6. [Make a small custom move](tutorials/06-move.md): three poses, in degrees from standing.
7. [Read camera and microphone data](tutorials/07-camera-and-mic.md): frames and sound, without recording.
8. [Ask the fast model](tutorials/08-think-fast.md): a line of text from the lamp's chat model.
9. [Follow a slow task](tutorials/09-think-slow.md): the agent's progress, then its answer.

Then whole programs to run and change: the [cookbook](examples/) (eight small recipes: a hello
when you return, a light you clap on, a look you made yourself) and the [showcase](showcase/)
(six programs, from a 15-line reflex to one that lives on the lamp all day).

## The Python library at a glance

| Call | What it does |
|---|---|
| `lamp.connect()` | Connects to the lamp in `LAMP`, or the one named; `with` closes it |
| `lamp.gesture("nod")` | One of the body's own gestures, waited for until played |
| `lamp.move(frames, step_ms=600)` | A move of your own, in degrees from standing, waited for until played (`wait=False` only sends) |
| `lamp.light(colour, level, seconds=None)` | The ring's light, ten colours, levels 1 to 5, given back after; `glow.shown` |
| `lamp.say(text)` | Words aloud, as written; returns the outcome |
| `lamp.think_fast(prompt, system=None)` | A line from the lamp's chat model, in about a second; `persona=False` for a plain model call |
| `lamp.think_slow(task, on_step=print)` | A task for the lamp's agent: its steps as it goes, then its answer |
| `lamp.listen(topic, seconds=None, timeout=None)` | Each message on a topic as it comes; one not there yet is waited for. `lamp.subscribe(topic, fn)` calls `fn` with each |
| `lamp.latest(topic)` | A topic's kept value |
| `lamp.publish(topic, message, latest=False)` | Your own message on the lamp's bus; `latest=True` keeps the newest for who listens later |
| `lamp.flush()` | Waits until all published so far has gone out |
| `lamp.deploy(path, always=False)` | Runs your program on the lamp ([below](#run-it-on-your-lamp)) |
| `lamp.call(service, request)` | Any service, with its answer |
| `lamp.topics()`, `lamp.services()` | What this lamp has |
| `lamp.thumbnail(frame)` | A camera frame as a small grey picture, 30 rows of 40, pure Python |

Every topic and service, with its fields, is in the [reference](reference/).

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

### Moves and gestures

A move is frames of degrees from standing, played by the body as it plays its own gestures:

| A move | What the body takes |
|---|---|
| frames | each `[head pitch, head roll, base yaw, shoulder, elbow]`, degrees from standing (pitch up, yaw to the lamp's right); the first and the last all 0 |
| step | `step_ms` (`--step-ms`) between frames: 40 to 1000 ms, 600 unless given |
| length | (frames − 1) × step: 1.5 to 10 s overall |
| name | 1 to 32 of a-z, 0-9, - and _ |

From a terminal, a small turn right, then left:

<!-- checked: fake -->
```console
$ lm move '[[0,0,0,0,0],[0,0,15,0,0],[0,0,0,0,0],[0,0,-15,0,0],[0,0,0,0,0]]'
played move
```

The body keeps each joint within its reach. On the tested hackathon lamp the base turns about
±22° from home (250 counts), head pitch about 13° up to 1° down from standing, and roll is
fixed. These observations are not universal limits; read this lamp's `body/limits`. Where the
lamp says how far a move may take a joint, a frame past that is refused before anything is
sent, naming the joint and the degrees; one past a joint's window is said, and the joint goes
only as far as it reaches. `lamp.move` says the body's reason when it drops one.

A move's name is like a file name: reuse it; changing the frames under the same name replaces the
move. The body keeps 64 names until it restarts, and drops a new one past that, so `lm move` names
its moves `move` (`--name` for another), and `lamp.move` uses a stable name from your program's
file or folder; give `name="my-move"` to choose it. A program that should give way to talk asks
as a skill: `lamp.move(frames, priority="skill", source="skill:my-show")`, or
`--priority skill --source skill:my-show`.

The body's own gestures, `lamp.gesture(name)`; `lamp.GESTURES` lists them, and
`body/limits.gestures`, when supplied, the names this body accepts:

| Gesture | About | What it looks like |
|---|---|---|
| `nod` | 3 s | the head down and up again: yes |
| `headshake` | 5 s | the base turns side to side, the head rocking with it: no |
| `greeting` | 5 s | it rises and lifts its head: hello |
| `laugh` | 4.5 s | the head tips back and bobs, the arm sinking a little |
| `shy` | 6 s | the head ducks and turns a little away |
| `stretching` | 6.5 s | it stretches up tall, the head lifted |

`body/gaze` does nothing on a folded lamp. Have the organiser stand it first; a small
`lamp.move` request can begin by unfolding the arm. A folded lamp's first request may be dropped
with “a hand holds it”, even without someone touching it. Stop and ask the organiser to check;
do not automatically resend or disable the guard.

### Light

`with lamp.light("warm", 3):` holds a light until the block ends; `lamp.light("blue", 2,
seconds=3)` gives it back after three seconds. Each light is its own, so lights held at once
never take each other's place: the newest shows, and giving it back shows the one under it.
Other requests may outrank yours. `light/drawn` reports the visible ring; `light/state` is the
person's lasting setting.

### Think fast and think slow

**Think fast** is the chat model the voice uses: about a second, with no key on your laptop. It
answers as the lamp; add your own instructions with `system=` (`--system`), and `persona=False`
(`--no-persona`) makes it a plain model call, for JSON or labels.
**Think slow** is the lamp's agent (OpenClaw or Hermes): seconds to minutes, its task's state
as it changes (and every 10 s how long it has been at it), each step as it goes, then its
answer. From a terminal (the model and the agent write their own words, so yours will differ):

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

### Your own topics

`lamp.publish` queues a message and returns: it doesn't wait for the bridge, and nothing
confirms it. `lamp.flush()` waits until all published so far has gone out: before reading back
what you published, or ending at once (`close()`, and the end of a `with` block, flush too). A
topic you make appears to listeners within about 2 seconds.
`lamp.publish("demo/score", {"points": 1}, latest=True)` keeps the newest value for someone
who listens later. Without `latest=True`, your own topic carries events without keeping one;
on a topic the lamp declares latest, it keeps yours as the newest.
A declared topic's kind cannot be overridden. A topic you made with `latest=True` stays, with
its value, after your program ends; an event topic you made leaves the channel list about ten
seconds after its last publisher leaves, and a later publisher makes it appear again.
See [tutorial 4](tutorials/04-publish.md) for a complete program and readback.

## Run it on your lamp

Your program runs on the lamp as it runs on your laptop: there, `lamp.connect()` finds the lamp
by itself. Send a file, or a folder with `main.py`:

```sh
lm deploy hello.py              # sends it and starts it; its name on the lamp is hello
lm apps                         # the programs on the lamp, and how each is
lm logs hello -f                # its output: the last 200 lines, then each new one (Ctrl-C ends it)
lm stop hello                   # stops it; it stays on the lamp
lm start hello                  # starts it again
lm rm hello                     # stops it and removes it from the lamp
```

A program that ends with exit 0 is done, `finished`; one that fails is started again. For one
that should keep running whatever its exit, `lm deploy main.py --always`. `--name` gives it
another name and `--entry` the file to run in a folder. In Python: `lamp.deploy("hello.py")`.

## No lamp yet?

`lm fake` starts a pretend lamp on this computer and prints the line to run,
`export LAMP=127.0.0.1:PORT`; every `lm` command and program then uses it, until Ctrl-C. It has
a lamp's topics, voice/say, a body (gestures and moves, said on body/gesture), the ring's word
on each light, and think fast and slow; nothing moves or speaks. In your own tests the same is
`lamp.testing`: `bridge = lamp_bridge()`, then `FakeBody(bridge)`, `FakeRing(bridge)` and
`FakeAgent(bridge)`, and `lamp.connect(f"127.0.0.1:{bridge.port}")`. The bridge alone isn't a
lamp: without `FakeBody`, `lamp.gesture` and `lamp.move` wait 2.5 s and raise "no body/gesture",
and `lamp.light` raises "no clock" (`FakeBody` also says `expression/state`, the lamp's clock);
without `FakeRing` a light's `shown` stays None; without `FakeAgent`, think slow has no agent.

## The `lm` command

`lm` is for exploring and checking: what the lamp has, what it says, and one call at a time.
The [command guide](cli.md) has every command.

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

`lm ls` lists this lamp's topics, `lm ls --services` its services; counts vary with the build
and what runs. `lm echo` prints a topic's messages as they come (Ctrl-C ends it): nobody has
been at this desk for 4,410 seconds. `lm hz` says how often a topic speaks: the joints, twelve
times a second. `lm call` calls a service:

<!-- checked: fake -->
```console
$ lm call body/mood '{"gesture": "nod"}'
sent: true
played nod
```

`sent` reports delivery to the body; `played` reports the body's matching completion. Watch the
lamp itself: delivery alone does not prove a nod.

`lm` exits 0 when all went well, 1 when a call failed (a say the lamp didn't make too: dropped,
refused, muted or expired), 2 for a command it can't run, 3 when it can't reach the lamp, and
130 when Ctrl-C stopped it before it finished. With `--json` every command writes JSON Lines,
one document a line, a failure as `{"error", "exit"}` too.

### When something fails

Start with `lm doctor`: it checks each step to the lamp, and says how to fix the one that fails.

1. **`error: externally-managed-environment`** from pip: make and activate the venv first (Set
   up). **`lampos-kit ... here is older than your lamp's`**: run the line `lm doctor` gives,
   your lamp's release from GitHub.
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

## See it live

<!-- checked: fake -->
```console
$ lm mirror
http://192.168.1.42:8765/
```

That opens Mirror in your browser, by the lamp's address (a browser may not find a `.local`
name): the lamp in 3D moving as the real one moves, its camera live, what its microphone hears,
and every topic's live value, with a box to publish and one to call a service. Watch the joint
values and topic updates; don't move the lamp by hand to test the drawing. Foxglove also
connects at `ws://lamp-1a2b.local:8765` (integration later).

## Go further

- [Reference](reference/): every topic and service, generated from the lamp's sources.
- [Concepts](concepts.md): body, senses and brains; topics and services; who talks to whom.
- [Quick card](QUICKCARD.md): the kit on one page.
- [Hackathon runbook](HACKATHON.md): organiser and team checklists.
- [The `lm` command guide](cli.md): every command.
- **Coming later:** the skills framework and the simulator. Links to those components elsewhere in
  the checkout do not make them part of this release.
