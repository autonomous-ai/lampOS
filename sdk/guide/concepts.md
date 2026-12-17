# How a lamp program fits together

Start with the [developer guide](../README.md). Each idea here has a picture: what a request does,
and what its answer proves.
The file used below is [the CLI guide's `heartbeat.py`](cli.md#deploy--put-a-program-on-the-lamp).
Save it before running the commands.

## One bridge, several ways in

`pai.connect("lamp-xxxx.local")` reaches the lamp's bridge at `ws://lamp-xxxx.local:8765`.
Connected means the bridge answers, not that every part behind it is ready: `pai.topics()` and
`pai.services()` say what is there now.

```text
  Python (import pai) ──┐
  pai (terminal)        ──┤
  Mirror (browser)     ──┼──▶ ws://lamp-xxxx.local:8765 ──▶ BRIDGE ──┬──▶ TOPICS    pai.topics()
  any other language   ──┘        WebSocket, JSON                    └──▶ SERVICES  pai.services()

  CONNECTED: the bridge answers. The eyes, voice or body behind it may still be off or busy.
```

## Listen, Ask and Do

**Listen** <sub>([topic](../reference/topics.md))</sub> for updates such as someone arriving.<br>
**Ask** <sub>([service](../reference/services.md))</sub> for one answer from the bridge.<br>
**Do** <sub>(action)</sub> lets a program on the lamp follow a job and ask it to stop.

Your laptop asks the lamp to speak through the `voice/say` service. The lamp runs the action.
Only `spoken` confirms speech. Other outcomes include `dropped`, `expired`, `refused` and `unsaid`.
For a nod, `sent` confirms only that the bridge sent the request.

```text
  LISTEN (topic)     Anyone can hear the news.

     pai-eyes ──▶ room/presence ──┬──▶ pai-body, pai-skills
                                   └──▶ your program: pai.listen("room/presence")
     your program ──▶ my/score ──▶ nobody, until a program reads my/score

  ASK (service)      One request gets one answer.

     pai.call("body/mood", {"gesture": "nod"}) ──▶ bridge sends to body ──▶ {"sent": true}
     pai.call("voice/say", {"text": "Hi"})     ──▶ pai-voice ──▶ {"outcome": "spoken"}: said
```

## Kept values are not event history

A `latest` topic gives a new listener its newest value at once; an `event` topic only what comes
next, so listen first: `pai.latest()` of an event topic is `None`. Yours is an event unless
`latest=True`; an event topic of yours leaves the bridge about 10 s after its last publisher.
Which kind each topic is: the [reference](../reference/topics.md).

```text
                             time ──▶                    │ you start listening
  LATEST  room/presence       a ──── b ──── c ───────────┼──▶ c at once, then d, e …
  EVENT   body/gesture        a ──── b ──── c ───────────┼──▶ d, e … only

  YOURS   pai.publish("my/state", {"ready": True}, latest=True)  kept, after you've gone too
          pai.publish("my/tap", {"n": 1})                        an event: for listeners now
```

## A received value is not proof of freshness

Latest means the newest kept, not recent: a part that stops says nothing, and its last value
stays. Python gives payloads with no age, and a listener's `.dropped` counts only its own losses.
Treat no fresh presence as unknown, never as nobody.

```text
  pai-eyes ── room/presence: at least every 1 s, each good for 3 s ──▶ the bridge keeps it
     {"someone": true}   {"someone": true}   ╳ the eyes stop looking: nothing more is said
                                             │ ten minutes go by
                                             ▼
  pai.latest("room/presence") ──▶ {"someone": true}   kept, not now

  FRESH:    new ones keep coming. pai.listen("room/presence", timeout=3) raises Timeout if not
  STAMPED:  where a message has a stamp (room/presence has none): its stamp.at_us against
            expression/state's, the lamp's clock now
```

## Motion and refusal

`pai.gesture()` and `pai.move()` wait for the body's word: what it says, not a measurement. A
refusal is final: a longer timeout won't change it, so never retry by yourself or work around the
body's guards. Reuse a move's name: new frames under it replace the move.

```text
  pai.gesture("nod") ── body/mood ──▶ bridge sends ──▶ {"sent": true}; wait=False ends here
                                           │
                                           │ then the body's word, on body/gesture (an event):
                                           ├──▶ began ──▶ over     played: pai.gesture returns
                                           └──▶ dropped, and why   asleep, busy, a hand holds it,
                                                                   a higher ask: ServiceError
```

## The light

Borrow the ring with `pai.light()` and give it back; one never given back lapses about 10 s
after your program ends. `Glow.shown` is the ring's word when you asked, not kept up after, and
`None` when the ring said nothing, as while the lamp talks. Two programs asking alike: the newest
shows, and the older comes back when it ends. `light/drawn` is what the ring shows; `light/state` is the person's own light.

```text
  your program                                THE RING
  pai.light("warm", 3) ── light/request ──▶  shows the highest priority held:
    claim: priority "skill",                    idle < skill < conversation < safety < person
    until the lamp's clock + 10 s,            with none held, the person's own (light/state)
    asked again every 4 s while held
       ◀── light/reached       it shows: Glow.shown is True
       ◀── light/outranked     held under another: Glow.shown is False
  .release(), or its with block ends ── light/request until now ──▶ given back
```

## Python helpers

Every helper is a topic or a service underneath: any language can do the same through the bridge.
`pai.thumbnail()` runs on your side; `pai.deployed()` is the app's name on the lamp, else `None`.

```text
  PYTHON                           UNDERNEATH, the same from any language
  pai.say("Hi")              ──▶  voice/say {"text": "Hi", "exact": true}
  pai.gesture("nod")         ──▶  body/mood {"gesture": "nod"}, then body/gesture
  pai.move(frames)           ──▶  body/mood {"move": …}, then body/gesture
  pai.light("warm", 3)       ──▶  light/request, asked again while held
  pai.think_fast("…")        ──▶  think/fast
  pai.think_slow("…")        ──▶  subscribe to think/slow/events, then call think/slow
  pai.deploy("heartbeat.py") ──▶  apps/deploy (apps/start only if deploy did not start it)
  pai.thumbnail(frame)            on your side: a camera/jpeg frame as 30 rows of 40 greys
```

## Body, senses and brains

A reflex is your code acting on a topic at once. The brains give words and plans, and neither is
instant: give feedback first (a nod, a glow), then think.

```text
  SENSES (topics)                  YOUR CODE                       BODY, LIGHT AND VOICE
  room/presence  someone here? ──┐                             ┌──▶ pai.gesture("nod")
  ears/sudden    a sharp sound ──┼──▶ a REFLEX: when this,  ───┼──▶ pai.light("warm", 3)
  voice/heard    words said    ──┘    do that, at once         └──▶ pai.say("Welcome back")
                                           │       ▲
                                           ▼       │
                                  BRAINS, when words or a plan help:
                                  think fast, a line · think slow, a task
```

## Think fast and think slow

[Think fast](tutorials/08-think-fast.md) returns text. `say=True` also speaks it before returning.
It answers in the lamp's character unless you pass `persona=False`.
[Think slow](tutorials/09-think-slow.md) goes to the lamp's own agent. It is silent by default;
`say=True` opts into task news when the room is quiet and someone is there. Its answer is the
agent's report, not proof it worked. On an older lamp that cannot keep it silent, the library
warns before sending the task.

```text
  THINK FAST: one quick line from the lamp's chat model, in the lamp's character
     your program ── think/fast {"prompt": "A warm hello"} ──▶ the chat model
     your program ◀── {"text": "Hello! Lovely to see you."}

  THINK SLOW: a task for an agent; its states, then its answer, in seconds to minutes
     your program ── think/slow {"task": "Plan tonight", "say": false} ──▶ the lamp's agent
     your program ◀── {"task_id": "42", "store": "…"}              taken, not done
     your program ◀── think/slow/events: queued, starting, working (steps when available) …
                                         finished, with its answer
     the voice    ── a spoken ask, through Harness ──▶ Claude Code, Codex or OpenCode on a computer
```

## Stopping and unknown states

Stopping your program ends your wait. Accepted motion, speech or tasks may continue.

```text
  YOU STOP                                       THE ROBOT GOES ON WITH
  Ctrl-C, or a timeout ── ends your wait ──╳     a nod, a say or a task it already took
  closing the connection ──────────────────╳     an accepted think slow task

  A THINK SLOW TASK ENDS
     finished                          with an answer: the agent's report, not proof
     failed, stopped or needs_input    not done
     unknown, or its events lost       it may still run: check before handing it over again
```

## Physical Skills

Two files and no code, written on your laptop and pushed to the lamp
([Part 2](../README.md#part-2-physical-skills)):

- **Physical Skill:** most agents' skills are digital (email, files, the web); the lamp is a
  physical agent, so its skills move, light up and speak in the room;
- **Proactive Skill:** a Physical Skill that starts itself when the lamp notices something (a
  topic trigger), not only when asked by voice.

```text
  YOUR LAPTOP                                                  YOUR ROBOT
  pep-talk/SKILL.md     what it does, and when  ── pai skill push ──▶  pai-skills runs it,
  pep-talk/skill.toml   how it starts, its steps                      laptop closed or not

  A Physical Skill moves, lights up and speaks in the room. It starts when
     you ask: "Hey Lamp, a pep talk" ──▶ the voice's model calls its tool, pep_talk ──┐
     the lamp notices something: room/presence, someone appears ──▶ its [[trigger]] ──┤
         (a Proactive Skill: it starts itself)                                        ▼
                                        its STEPS, all at once: a nod, a warm light, words
```

## Deploy

When it works from your laptop, put it on the lamp: a program runs there at once, a Physical Skill
when it is asked for or its trigger fires. Both run with your laptop closed.
Deployed programs get Python's standard library and `lamp`, not your laptop's installed packages.
Use `urllib.request` for web APIs.

```text
  YOUR LAPTOP                                            YOUR ROBOT
  heartbeat.py ── pai deploy heartbeat.py ─────────────▶  the bridge keeps it and runs it:
                                                         python3, with ROBOT set to this lamp
  pep-talk/    ── pai skill check pep-talk ────────────▶  the lamp checks it; nothing installed
               ── pai skill push pep-talk ─────────────▶  pai-skills has it within 2 s
```

## Laptop program or lamp app?

On your laptop, a program lives while your laptop runs it. Deployed, the bridge runs it and keeps
it running: `pai apps` says how it is, `pai logs NAME -f` what it prints. With `pai deploy --always`,
an exit 0 starts it again too. More in the [CLI guide](cli.md).

```text
  ON YOUR LAPTOP   python heartbeat.py      runs while your laptop does
  ON YOUR ROBOT     pai deploy heartbeat.py
                     │
                     ▼
                   running ── exits 0 ──▶ finished ── pai start, or deploy again ──▶ running
                     │
                     ├── fails: an exit code, a signal ──▶ restarting, after 1 s, 2, 4 … 30 s
                     ├── pai stop ──▶ stopped, and stays stopped when the lamp starts again
                     └── pai rm ──▶ gone, files and all
```

<a id="real-lamp-and-simulated-lamp-pai-sim"></a>

## Real lamp and simulated lamp

With a lamp, everything here is that lamp. Without one, the simulated lamp runs the lamp's own
control and body programs on your computer ([start it](../README.md#1-set-up); Apple silicon Mac or
x86_64 Linux, no Docker). Neither your programs nor `pai` change: only `ROBOT` does.

```text
  THE SIMULATED ROBOT
     senses   your browser's camera and microphone; its page also plays the room: someone comes or
              leaves, a wave, sounds, touch, air, words said to it
     does     speaks, moves in 3D (pai mirror), takes light requests, runs Physical Skills
     thinks   think fast and think slow answer with stand-in lines; with your relay key, think slow
              is a real agent
     not      a real servo or ring; pai deploy (a real lamp only)
```

It can't tell you about real sensing, motion or timing: try those on a lamp. More:
[what is in it](../../os/crates/sim/README.md#without-a-build-or-docker).

For tests with no browser or download, `pai sim` is a lighter stand-in in the kit: you publish its
senses yourself, in a second terminal with its printed `export ROBOT=…` line
([cli.md](cli.md#sim--a-simulated-lamp-with-no-lamp)):

```sh
pai pub room/presence '{"someone": false, "nobody_s": 90}'
pai pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'
```

### Play the room yourself

Use only the address printed by `pai sim`. Start one program at a time. In another terminal with
the same environment and `ROBOT`, run the matching block. Watch the simulator terminal for the result.
Press Ctrl-C in the program terminal before trying the next one.

**Light that listens** or **A little dance**. Send ten seconds of music with a beat.
Look for light levels 1, 2 and 3 or wait for the dance program to print `danced`.

```sh
python - <<'PY'
import time, pai
with pai.connect():
    for i in range(100):
        if i % 5 == 0:
            pai.publish("ears/classes", {"scores": {"music": 0.9}})
        pai.publish("ears/level", {"level_db": -12 if i % 6 == 0 else -36,
                                  "floor_db": -60, "own_voice": False})
        time.sleep(0.1)
PY
```

**Look this way**. The simulated body follows a face only while listening or speaking.
Put it in a listening pose and show the same face several times. Look for `looks at the face`.

```sh
python - <<'PY'
import time, pai
face = dict(id="demo", xmin=.1, xmax=.3, ymin=.2, ymax=.6, confidence=.9)
with pai.connect():
    print(pai.call("body/mood", {"mood": "listening", "level": 128}))
    for _ in range(6):
        pai.publish("humans/faces/tracked", {"faces": [face]})
        time.sleep(.15)
PY
```
