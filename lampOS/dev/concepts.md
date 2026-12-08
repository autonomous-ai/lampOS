# How a lamp program fits together

Start with the [developer guide](README.md). Each idea here has a picture: what a request does,
and what its answer proves.
The file used below is [the CLI guide's `heartbeat.py`](cli.md#deploy--put-a-program-on-the-lamp).
Save it before running the commands.

## One bridge, several ways in

`lamp.connect("lamp-xxxx.local")` reaches the lamp's bridge at `ws://lamp-xxxx.local:8765`.
Connected means the bridge answers, not that every part behind it is ready: `lamp.topics()` and
`lamp.services()` say what is there now.

```text
  Python (import lamp) ──┐
  lm (terminal)        ──┤
  Mirror (browser)     ──┼──▶ ws://lamp-xxxx.local:8765 ──▶ BRIDGE ──┬──▶ TOPICS    lamp.topics()
  any other language   ──┘        WebSocket, JSON                    └──▶ SERVICES  lamp.services()

  CONNECTED: the bridge answers. The eyes, voice or body behind it may still be off or busy.
```

## Topics tell; services answer requests

Publishing changes nothing until a program reads that [topic](reference/topics.md). A
[service](reference/services.md)'s answer proves only what it says: `sent` means the bridge sent
the request. It does not prove the body accepted or played it. A say is said only when it answers
`spoken` (else `dropped`, `expired`, `refused` or `unsaid`).

```text
  TOPICS: one program tells, any program listens; nobody answers

     lamp-eyes ──▶ room/presence ──┬──▶ lamp-body, lamp-skills
                                   └──▶ your program: lamp.listen("room/presence")
     your program ──▶ my/score ──▶ nobody, until a program reads my/score

  SERVICES: you ask, one program does it and answers; read what the answer proves

     lamp.call("body/mood", {"gesture": "nod"}) ──▶ bridge sends to body ──▶ {"sent": true}
     lamp.call("voice/say", {"text": "Hi"})     ──▶ lamp-voice ──▶ {"outcome": "spoken"}: said
```

## Kept values are not event history

A `latest` topic gives a new listener its newest value at once; an `event` topic only what comes
next, so listen first: `lamp.latest()` of an event topic is `None`. Yours is an event unless
`latest=True`; an event topic of yours leaves the bridge about 10 s after its last publisher.
Which kind each topic is: the [reference](reference/topics.md).

```text
                             time ──▶                    │ you start listening
  LATEST  room/presence       a ──── b ──── c ───────────┼──▶ c at once, then d, e …
  EVENT   body/gesture        a ──── b ──── c ───────────┼──▶ d, e … only

  YOURS   lamp.publish("my/state", {"ready": True}, latest=True)  kept, after you've gone too
          lamp.publish("my/tap", {"n": 1})                        an event: for listeners now
```

## A received value is not proof of freshness

Latest means the newest kept, not recent: a part that stops says nothing, and its last value
stays. Python gives payloads with no age, and a listener's `.dropped` counts only its own losses.
Treat no fresh presence as unknown, never as nobody.

```text
  lamp-eyes ── room/presence: at least every 1 s, each good for 3 s ──▶ the bridge keeps it
     {"someone": true}   {"someone": true}   ╳ the eyes stop looking: nothing more is said
                                             │ ten minutes go by
                                             ▼
  lamp.latest("room/presence") ──▶ {"someone": true}   kept, not now

  FRESH:    new ones keep coming. lamp.listen("room/presence", timeout=3) raises Timeout if not
  STAMPED:  where a message has a stamp (room/presence has none): its stamp.at_us against
            expression/state's, the lamp's clock now
```

## Motion and refusal

`lamp.gesture()` and `lamp.move()` wait for the body's word: what it says, not a measurement. A
refusal is final: a longer timeout won't change it, so never retry by yourself or work around the
body's guards. Reuse a move's name: new frames under it replace the move.

```text
  lamp.gesture("nod") ── body/mood ──▶ bridge sends ──▶ {"sent": true}; wait=False ends here
                                           │
                                           │ then the body's word, on body/gesture (an event):
                                           ├──▶ began ──▶ over     played: lamp.gesture returns
                                           └──▶ dropped, and why   asleep, busy, a hand holds it,
                                                                   a higher ask: ServiceError
```

## The light

Borrow the ring with `lamp.light()` and give it back; one never given back lapses about 10 s
after your program ends. `Glow.shown` is the ring's word when you asked, not kept up after, and
`None` when the ring said nothing, as while the lamp talks. Two programs asking alike: the newest
shows, and the older comes back when it ends. `light/drawn` is what the ring shows; `light/state` is the person's own light.

```text
  your program                                THE RING
  lamp.light("warm", 3) ── light/request ──▶  shows the highest priority held:
    claim: priority "skill",                    idle < skill < conversation < safety < person
    until the lamp's clock + 10 s,            with none held, the person's own (light/state)
    asked again every 4 s while held
       ◀── light/reached       it shows: Glow.shown is True
       ◀── light/outranked     held under another: Glow.shown is False
  .release(), or its with block ends ── light/request until now ──▶ given back
```

## Python helpers

Every helper is a topic or a service underneath: any language can do the same through the bridge.
`lamp.thumbnail()` runs on your side; `lamp.deployed()` is the app's name on the lamp, else `None`.

```text
  PYTHON                           UNDERNEATH, the same from any language
  lamp.say("Hi")              ──▶  voice/say {"text": "Hi", "exact": true}
  lamp.gesture("nod")         ──▶  body/mood {"gesture": "nod"}, then body/gesture
  lamp.move(frames)           ──▶  body/mood {"move": …}, then body/gesture
  lamp.light("warm", 3)       ──▶  light/request, asked again while held
  lamp.think_fast("…")        ──▶  think/fast
  lamp.think_slow("…")        ──▶  subscribe to think/slow/events, then call think/slow
  lamp.deploy("heartbeat.py") ──▶  apps/deploy (apps/start only if deploy did not start it)
  lamp.thumbnail(frame)            on your side: a camera/jpeg frame as 30 rows of 40 greys
```

## Body, senses and brains

A reflex is your code acting on a topic at once. The brains give words and plans, and neither is
instant: give feedback first (a nod, a glow), then think.

```text
  SENSES (topics)                  YOUR CODE                       BODY, LIGHT AND VOICE
  room/presence  someone here? ──┐                             ┌──▶ lamp.gesture("nod")
  ears/sudden    a sharp sound ──┼──▶ a REFLEX: when this,  ───┼──▶ lamp.light("warm", 3)
  voice/heard    words said    ──┘    do that, at once         └──▶ lamp.say("Welcome back")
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
  YOU STOP                                       THE LAMP GOES ON WITH
  Ctrl-C, or a timeout ── ends your wait ──╳     a nod, a say or a task it already took
  closing the connection ──────────────────╳     an accepted think slow task

  A THINK SLOW TASK ENDS
     finished                          with an answer: the agent's report, not proof
     failed, stopped or needs_input    not done
     unknown, or its events lost       it may still run: check before handing it over again
```

## Physical Skills

Two files and no code, written on your laptop and pushed to the lamp
([Part 2](README.md#part-2-physical-skills)):

- **Physical Skill:** most agents' skills are digital (email, files, the web); the lamp is a
  physical agent, so its skills move, light up and speak in the room;
- **Proactive Skill:** a Physical Skill that starts itself when the lamp notices something (a
  topic trigger), not only when asked by voice.

```text
  YOUR LAPTOP                                                  YOUR LAMP
  pep-talk/SKILL.md     what it does, and when  ── lm skill push ──▶  lamp-skills runs it,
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
  YOUR LAPTOP                                            YOUR LAMP
  heartbeat.py ── lm deploy heartbeat.py ─────────────▶  the bridge keeps it and runs it:
                                                         python3, with LAMP set to this lamp
  pep-talk/    ── lm skill check pep-talk ────────────▶  the lamp checks it; nothing installed
               ── lm skill push pep-talk ─────────────▶  lamp-skills has it within 2 s
```

## Laptop program or lamp app?

On your laptop, a program lives while your laptop runs it. Deployed, the bridge runs it and keeps
it running: `lm apps` says how it is, `lm logs NAME -f` what it prints. With `lm deploy --always`,
an exit 0 starts it again too. More in the [CLI guide](cli.md).

```text
  ON YOUR LAPTOP   python heartbeat.py      runs while your laptop does
  ON YOUR LAMP     lm deploy heartbeat.py
                     │
                     ▼
                   running ── exits 0 ──▶ finished ── lm start, or deploy again ──▶ running
                     │
                     ├── fails: an exit code, a signal ──▶ restarting, after 1 s, 2, 4 … 30 s
                     ├── lm stop ──▶ stopped, and stays stopped when the lamp starts again
                     └── lm rm ──▶ gone, files and all
```

## Real lamp and simulated lamp: `lm sim`

No lamp yet? `lm sim` runs a simulated lamp on your laptop: the same protocol and names, with
made-up senses you publish yourself, and `lm deploy` works on it too. It can't tell you about real
sensing, motion or timing: try those on a lamp.
Use two terminals in the same folder, with the venv active in both. Paste the sim's printed
`export LAMP=…` line into the second terminal; `51234` below is an example port.
To play the room while a program runs, open a third terminal the same way.

```text
  TERMINAL 1                         TERMINAL 2
  $ . .venv/bin/activate              $ . .venv/bin/activate
  $ lm sim
  export LAMP=127.0.0.1:51234 ──────▶ $ export LAMP=127.0.0.1:51234
                                     $ lm deploy heartbeat.py
                                     $ lm logs heartbeat
                                     $ lm mirror

  For a program that listens to senses, publish after it starts listening:
  $ lm pub room/presence '{"someone": false, "nobody_s": 90}'
  $ lm pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'
    (a clap; an event isn't kept)

  THE SIMULATED LAMP
     has      room/presence, room/stood_up, ears/sudden, voice/say, body/mood and body/gesture,
              the ring's word on lights, think fast and think slow with made-up answers; lm deploy,
              run on your laptop
     has not  a camera, a microphone or motion, Physical Skills: nothing moves or speaks; the
              body drops only what a lamp refuses (lm sim --drop: everything)
     Mirror   lm mirror opens its 3D page, served by lm sim from 0.1.50
```

Want the lamp's real programs instead of made-up answers? The virtual lamp runs them on Linux
x86_64 or macOS arm64 with no Docker and no build, from the first kit release that carries it
([what is in it](../crates/sim/README.md#without-a-build-or-docker)):

```sh
curl -fsSL https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/tools/native-sim.sh | bash
```
