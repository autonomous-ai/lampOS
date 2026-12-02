# Build for your lamp, like ROS

Like ROS, without the setup: no sourcing, no workspace, nothing to build. Python 3.10 or newer,
and one install.

In five minutes your lamp nods at your first command; in ten, it runs your first program. Each
section has a goal, the steps with their exact commands and the output you'll see, and what's next.

## 1. Set up

**Goal:** `lm`, the lamp's command, and `lamp`, its Python library, on your laptop in a minute,
from your lamp itself.

Your lamp's name is on its label: `lamp-` and four letters or digits, `lamp-1a2b` here. Your
laptop and your lamp share a network, and developer mode is on: turn it on in the app.

You need Python 3.10 or newer: `python3 --version` says which you have. A Mac's own is 3.9; get
3.12 with `brew install python@3.12` or `uv python install 3.12`.

On a Mac, first let your terminal reach the lamp: in System Settings > Privacy & Security > Local
Network, turn on the app you start Python from (Terminal, VS Code, Cursor), then quit it and open
it again (a new tab isn't enough). Without it, pip says `[Errno 65] No route to host`, then
`No matching distribution found for lampos-kit`.

```sh
python3 -m venv .venv && . .venv/bin/activate     # Windows: py -m venv .venv, then .venv\Scripts\activate
pip install --no-index --find-links http://lamp-1a2b.local:8765/pip/ --trusted-host lamp-1a2b.local --upgrade lampos-kit
```

That's all: your lamp serves its own library, so what you install is what it runs, and the same
line upgrades it. Its name to pip is `lampos-kit`; in Python it is `import lamp`. No lamp yet?
From GitHub, upgrading the same way:

```sh
pip install --upgrade "https://github.com/autonomous-ai/lampOS/archive/refs/heads/first/kit-integration.zip#subdirectory=lampOS/dev/python"
```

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

Your lamp just nodded: `sent` is the body taking it, `played` its word that it did. (On Windows,
`set` for `export`; any `lm` command also takes `--lamp lamp-1a2b.local`.) At night your lamp
sleeps and drops what it's asked, and `lm` says so: `the body dropped nod: the lamp is asleep`.
Say "Hey Lamp" to wake it, then try again. Not found, or no nod? `lm doctor` checks each step,
and says how to fix it:

<!-- checked: read-only -->
```console
$ lm doctor
ok    python 3.12.10, websockets 16.1.1, lampos-kit 0.1.28
ok    the lamp: lamp-1a2b.local
ok    lamp-1a2b.local is 192.168.1.42
ok    192.168.1.42:8765 takes connections
ok    the bridge answers: lamp-bridge, foxglove.websocket.v1, 118 topics, 20 services
ok    lampos-kit 0.1.28 here, as on your lamp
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
$ lm ls --services
actions/call
actions/tools
apps/deploy
apps/list
apps/logs
apps/remove
apps/start
apps/stop
body/gaze
body/mood
eyes/who
lamp/socket
memory/call
schedule/call
skills/call
skills/tools
tasks/call
think/fast
think/slow
voice/say
$ lm echo room/presence --once
someone: false
nobody_s: 4410
---
$ lm hz body/joint_states --seconds 3
average rate: 11.53 a second (window: 13)
average rate: 12.00 a second (window: 25)
average rate: 12.17 a second (window: 38)
```

`lm ls` lists the lamp's 118 topics and 20 services. `lm echo` prints a topic's messages as they
come (Ctrl-C ends it): nobody has been at this desk for 4,410 seconds. `lm hz` says how often a
topic speaks: the joints, twelve times a second.

**Learned:** all the lamp does is topics, which tell, and services, which do. **Next:** code.

## 4. Your first program

**Goal:** ten lines that listen to the lamp for 5 seconds, say hello, and end.

Save this as `hello.py`, then run `python hello.py`:

```python
import lamp

with lamp.connect("lamp-1a2b.local"):                       # your lamp's name or address
    try:
        for presence in lamp.listen("room/presence", seconds=5, timeout=2):  # 5 s; 2 s quiet ends it
            print(presence)                                 # is someone at the desk?
    except lamp.Timeout:
        print("(the lamp went quiet)")
    except lamp.NotConnected as error:
        raise SystemExit(f"no hello: {error}")
    print(lamp.call("voice/say", {"text": "Hello from my laptop!"}))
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

A **move** of your own: a look to the right, then to the left, with the head up a little.

<!-- checked: fake -->
```console
$ lm move '[[0,0,0,0,0],[3,0,15,0,0],[0,0,0,0,0],[3,0,-15,0,0],[0,0,0,0,0]]'
played move
```

Each frame is degrees from standing: head pitch (up), head roll, base yaw (to the lamp's right),
shoulder and elbow, 600 ms apart (`--step-ms`), from standing back to standing in 1.5 to 10
seconds. The body keeps each joint within its reach on your lamp: the base turns freely, the head
nods only a little (a few degrees up, barely any down), and `lm move` says which frame asks a
joint for more than it can do. `played` is the body's word once the move is over.

A move's name is like a file name: reuse it; changing the frames under the same name replaces the
move. The body keeps 64 names until it restarts, and drops a new one past that, so `lm move` names
its moves `move` (`--name` for another) and `lamp.move` names a program's after its file, the same
each run. A program that should give way to talk asks as a skill: `--priority skill --source
skill:my-show`, or `lamp.move(frames, priority="skill", source="skill:my-show")`.

**Learned:** reflexes are your code on topics; think fast and think slow are the lamp's two brains.
**Next:** no lamp at hand?

## 6. No lamp? Run the sim

From a checkout of the kit (`first/kit-integration`; `<kit>` is where it is), start the MuJoCo desk lamp:

```sh
uv run --python 3.12 --project lampOS/dev/sim lamp-kit-sim --mirror-dir <kit>/lampOS/dev/mirror/dist
```

Open Mirror at http://localhost:8765 to see the lamp and its head camera. `export LAMP=localhost`
points `lm` and your programs at it: try `lm call body/mood '{"gesture":"nod"}'`, or
`lamp.connect("localhost")` in Python. Type a line in the simulator terminal to publish it on
`voice/heard`. [Simulator services, model and examples](sim/README.md)

## 7. Go further

- [Tutorials](tutorials/): step by step, from your first topic to your first reflex.
- [Cookbook](examples/): whole programs to run and change.
- [Concepts](concepts.md): body, senses and brains; topics and services; who talks to whom.
- [The `lm` reference](cli.md) and [the library's reference](reference/).
- [Hackathon runbook](HACKATHON.md): organiser and team checklists.

| You want | In Python | With `lm` |
|---|---|---|
| Every topic and service | `lamp.topics()`, `lamp.services()` | `lm ls` |
| A topic's messages | `lamp.listen(topic)`, `lamp.subscribe(topic, fn)` | `lm echo topic` |
| A topic's kept value | `lamp.latest(topic)` | `lm echo topic --once` |
| How often a topic speaks | | `lm hz topic` |
| Your own message on the bus | `lamp.publish(topic, message)` | `lm pub topic '{"n": 1}'` |
| A service | `lamp.call(service, request)` | `lm call service '{...}'` |
| Words aloud, as written | `lamp.say(text)` (again once, if not made in time) | `lm call voice/say '{"text": "..."}'` |
| The ring's light, given back after | `with lamp.light("warm", 3):` (ten colours, levels 1 to 5) | |
| A camera frame as a small grey picture | `lamp.thumbnail(frame["data"])`: 30 rows of 40, pure Python | |
| Whether it runs on the lamp, and as what | `lamp.deployed()`: the app's name, or None | |
| Which library you have | `lamp.__version__` | `lm --version` |
| Think fast, as the lamp | `lamp.think_fast(prompt, system=None)`; `persona=False` for a plain model call | `lm fast "..."`, `--no-persona` |
| Think slow | `lamp.think_slow(task, on_step=print)` | `lm slow "..."` |
| A move, and whether it played | `lamp.move(frames, wait=True)` | `lm move '[[...]]'` |
| Your program on the lamp | `lamp.deploy("hello.py")`, `lamp.logs("hello")` | `lm deploy hello.py`, `lm logs hello -f` |
| To see it all | | `lm mirror` |

Errors are `lamp.NotConnected`, `Timeout`, `UnknownTopic`, `UnknownService` and `ServiceError`,
all `lamp.LampError`; `lm` exits 0 when all went well, 1 when a call failed, 2 for a command it
can't run, 3 when it can't reach the lamp, and 130 when Ctrl-C stopped it before it finished.

## 8. Troubleshooting

Start with `lm doctor`: it checks each step to the lamp, and says how to fix the one that fails.

1. **`error: externally-managed-environment`** from pip: make and activate the venv first (1).
   **`lampos-kit ... here is older than your lamp's`**: run the install line again; it upgrades.
2. **`... doesn't resolve`** or `nodename nor servname provided`: check the name on the lamp's
   label, or use its address from your router's list of devices, as `--lamp 192.168.1.42`.
3. **`No route to host`** on macOS: allow your terminal (or IDE) under System Settings > Privacy &
   Security > Local Network, then open a new terminal. The browser asks on its own.
4. **`no topic 'room/presense' on this lamp; did you mean 'room/presence'?`**: a typo; `lm ls`
   lists them. A topic you just published shows up within 2 seconds.
5. **`the body dropped ...: the lamp is asleep`**: say "Hey Lamp" to wake it, then try again.
   Another reason, or **`outcome: dropped`** from a say: the lamp was busy (talking with someone,
   held by a hand, or private); try again. **`... failed: no such socket`**: that part of the lamp
   isn't running.

Foxglove also connects at `ws://lamp-1a2b.local:8765` (integration later).
