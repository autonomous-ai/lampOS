# Build for your lamp

Write Python on your computer that makes your lamp move, light up, speak and think, then run it
on the lamp itself. One install: the `lamp` library and its `lm` command.

<a id="1-set-up"></a>

## Set up (5 minutes)

**1. Python 3.10 or newer** (`python3 --version`; on a Mac, `brew install python@3.12`).

**2. Install,** in a fresh environment:

```sh
python3 -m venv .venv && . .venv/bin/activate     # Windows: py -m venv .venv, then .venv\Scripts\activate
pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.37/lampos_kit-0.1.37-py3-none-any.whl
```

**3. Turn the kit on:** in the app, open your lamp → `</>` → **Connect SDK**, on.

**4. Check:** your lamp's name is on its label. On a Mac, first allow your terminal under System
Settings > Privacy & Security > Local Network, then quit and reopen it.

<!-- checked: read-only -->
```console
$ export LAMP=lamp-1a2b.local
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

Anything not `ok` comes with its fix.

## How your lamp works

```mermaid
flowchart LR
  P["Your program<br/>(laptop or on the lamp)"] -- "listens to topics" --> T["Topics<br/>room/presence, body/joint_states, …"]
  P -- "publishes its own" --> T
  P -- "calls services" --> S["Services<br/>voice/say, body/mood, …"]
  T -. "the lamp tells" .- L(("Your lamp"))
  S -. "the lamp does" .- L
```

For example, a program that greets whoever arrives:

```mermaid
flowchart LR
  subgraph lamp["Your lamp"]
    eyes["lamp-eyes"]
    voice["lamp-voice"]
    body["lamp-body"]
    tasks["lamp-tasks<br/>(OpenClaw, Hermes, …)"]
  end
  eyes -- "tells: room/presence" --> P["Your program"]
  P -- "asks: body/mood (nod)" --> body
  P -- "asks: voice/say" --> voice
  P -- "asks: think/slow" --> tasks
  P == "publishes: greeter/count" ==> O["Mirror, or another program"]
```

- **Programs:** your code, in any language. Python has the kit's library; Rust, JavaScript or anything else can talk to the lamp's bridge directly (WebSocket, JSON; see [Reference](reference/)). A program listens to topics and calls services, on your laptop, or on the lamp for Python.
- **Topics tell:** the lamp says what it senses and does, such as `room/presence`. Programs can publish their own.
- **Services do:** you ask, it answers, such as `voice/say`.
- **Moves and gestures:** the body plays its own gestures and your moves, and says when each is done.
- **Light:** your program lights the ring for a while, then gives it back.
- **Think fast:** one quick line from the lamp's chat model, in the lamp's own character.
- **Think slow:** a task for the lamp's agent (OpenClaw, Hermes or whichever agent it runs); you get its steps, then its answer.

More in [Concepts](concepts.md).

## Part 1: the `lm` command

1. [At a glance](tutorials/cli/01-at-a-glance.md): find your lamp, see what it has.
2. [Topics](tutorials/cli/02-topics.md): read what the lamp senses, live.
3. [Services](tutorials/cli/03-services.md): make it speak and nod.
4. [Your topic](tutorials/cli/04-your-topic.md): publish your own messages.
5. [Move and light](tutorials/cli/05-move-and-light.md): a move of your own, the ring's light.
6. [Think](tutorials/cli/06-think.md): ask the fast model and the slow agent.
7. [Mirror](tutorials/cli/07-mirror.md): watch the lamp live in your browser.

## Part 2: Python

1. [Connect](tutorials/01-connect.md): your first program.
2. [Topics](tutorials/02-topics.md): listen to the joints, read a kept value.
3. [Services](tutorials/03-services.md): say one word, request one nod.
4. [Publish](tutorials/04-publish.md): your own topic, read back.
5. [A reflex](tutorials/05-reflex.md): a nod when someone sits down.
6. [A move](tutorials/06-move.md): three poses, in degrees from standing.
7. [Camera and microphone](tutorials/07-camera-and-mic.md): frames and sound, without recording.
8. [Think fast](tutorials/08-think-fast.md): a line from the lamp's chat model.
9. [Think slow](tutorials/09-think-slow.md): the agent's steps, then its answer.

## Going further

- **Run it on the lamp:** save the [first program](python/README.md#a-first-program) as `hello.py`,
  then `lm deploy hello.py` ([deploy and its apps](cli.md#deploy--put-a-program-on-the-lamp)).
- **No lamp yet?** Run `lm sim`.
- **The showcase:** [six programs](showcase/), from a 15-line reflex to one that runs all day.

## How-to guides

[The cookbook](examples/): small whole programs to run and change.

## Concepts

[How a lamp program fits together](concepts.md): body, senses and brains, topics and services,
in depth.

## Reference

- [The Python library](python/README.md): every call at a glance, what raises and what returns,
  a first program.
- [The `lm` command](cli.md): every command.
- [Topics and services](reference/): every one, with its fields and an example.
