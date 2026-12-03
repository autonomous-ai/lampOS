https://github.com/user-attachments/assets/8b132388-2f1a-4ca9-93d6-d4011f4acace

# Build for your lamp

Make your lamp sense, move, light up, talk and think, with or without code.

<a id="1-set-up"></a>

## Set up (5 minutes)

**1. Python 3.10 or newer** (`python3 --version`; on a Mac, `brew install python@3.12`, then
`python3.12` for `python3` below).

**2. Install,** in a fresh environment:

```sh
python3 -m venv --clear .venv && . .venv/bin/activate
pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.46/lampos_kit-0.1.46-py3-none-any.whl
```

On Windows, make and enter the environment with `py -m venv .venv`, then `.venv\Scripts\activate`.

**3. Turn the kit on:** in the app, open your lamp → `</>` → **Connect SDK**, on.

**4. Check:** your lamp's name is on its label. On a Mac, first allow your terminal under System
Settings > Privacy & Security > Local Network, then quit and reopen it.

<!-- checked: read-only -->
```sh
export LAMP=lamp-1a2b.local
lm doctor
```

It prints:

```text
ok    python 3.12.10, websockets 16.1.1, lampos-kit 0.1.46
ok    the lamp: lamp-1a2b.local
ok    lamp-1a2b.local is 192.168.1.42
ok    192.168.1.42:8765 takes connections
ok    the bridge answers: lamp-bridge, foxglove.websocket.v1, 118 topics, 20 services
ok    think fast is on: lm fast, lamp.think_fast
ok    lampos-kit 0.1.46 here, as on your lamp
all good: lm ls lists what the lamp has
```

**No lamp yet?** Skip 3 and 4: run `lm sim` in a second terminal and paste the `export LAMP=…`
line it prints. It is a simulated lamp: nothing moves or speaks, and it has no camera,
microphone or Physical Skills. Parts 1 and 3 work on it; Part 2 needs a lamp.

## How your lamp works

Your lamp is a set of programs, each with one job: `lamp-eyes` sees, `lamp-ears` hears,
`lamp-voice` talks, `lamp-body` moves, `lamp-tasks` thinks. Yours is one more. They talk in two ways:

```text
  TOPICS: one program tells, any program listens

     lamp-eyes ──▶ room/presence ──┬──▶ lamp-voice
                                   └──▶ your program

  SERVICES: one program asks, another does it and answers

     your program ──── voice/say "Hi" ────▶ lamp-voice   (speaks "Hi")
     your program ◀──────── "spoken" ────── lamp-voice
```

### How you build for it

```text
  YOUR LAPTOP                                 YOUR LAMP
 ┌────────────────────────────┐    Wi-Fi     ┌────────────────────────────┐
 │  your program  (Python)    │              │           ┌─▶ lamp-eyes    │
 │  lm            (terminal)  │◀────────────▶│  bridge ──┼─▶ lamp-voice   │
 │  Mirror        (browser)   │              │           └─▶ lamp-body …  │
 └────────────────────────────┘              └────────────────────────────┘
               │                                            ▲
               └──────────────── lm deploy ─────────────────┘
                     your program then runs on the lamp, no laptop needed
```

Build on your laptop: run your program, explore with `lm`, watch in Mirror, all through the lamp's
bridge over Wi-Fi. When it works, `lm deploy` puts it on the lamp.

- **Any language:** Python has the library; others talk to the bridge directly ([WebSocket, JSON](lampOS/dev/reference/wire.md)).
- **Moves and gestures:** the body plays them and says when each is done.
- **Light:** borrow the ring for a while, then give it back.
- **Think fast:** a quick line from the lamp's chat model, in its character.
- **Think slow:** a task for the lamp's agent, OpenClaw or Hermes; you follow its states, then get its answer.
  By voice, the lamp can also hand work to Claude Code, Codex or OpenCode on your computer.

More in [Concepts](lampOS/dev/concepts.md).

## Part 1: CLI

The easiest way to learn how your lamp works, with no coding: the `lm` command, about 5 minutes a step.

1. [At a glance](lampOS/dev/tutorials/cli/01-at-a-glance.md): find your lamp, see what it has.
2. [Topics](lampOS/dev/tutorials/cli/02-topics.md): read what the lamp senses, live.
3. [Services](lampOS/dev/tutorials/cli/03-services.md): make it speak and nod.
4. [Your topic](lampOS/dev/tutorials/cli/04-your-topic.md): publish your own messages.
5. [Move and light](lampOS/dev/tutorials/cli/05-move-and-light.md): a move of your own, the ring's light.
6. [Think fast](lampOS/dev/tutorials/cli/06-think-fast.md): a quick line from the lamp's chat model.
7. [Think slow](lampOS/dev/tutorials/cli/07-think-slow.md): a task for the lamp's agent, and the brains a lamp can use.
8. [Mirror](lampOS/dev/tutorials/cli/08-mirror.md): watch the lamp live in your browser.

## Part 2: Physical Skills

Most agents' skills are digital: email, files, the web. Your lamp is a physical agent: its Physical
Skills move, light up and speak in the room. Make one with two small files and no code: describe
it, push it, and it runs on the lamp. Part 2 needs a real lamp: `lm sim` doesn't run skills yet.

1. [Physical Skills on your lamp](lampOS/dev/tutorials/skills/01-on-your-lamp.md): list them, run one, remove one.
2. [Your first Physical Skill](lampOS/dev/tutorials/skills/02-first-skill.md): a pep talk with a nod and a warm light, when you ask.
3. [Proactive Skills](lampOS/dev/tutorials/skills/03-proactive-skills.md): they start themselves when the lamp notices something, like you arriving.
4. [Celebrate](lampOS/dev/tutorials/skills/04-celebrate.md): say "I did it!" and it cheers, with a happy move and a bright light.
5. [Goodnight](lampOS/dev/tutorials/skills/05-goodnight.md) (proactive): you leave late at night; it dims and rests.
6. [Plan my evening](lampOS/dev/tutorials/skills/06-plan-my-evening.md) (think slow): its agent plans your evening while the light breathes.

## Part 3: Code your lamp

Each step does in code what its CLI twin did. They're in Python, but programs can be written in any
language: others talk to the lamp's bridge directly ([WebSocket, JSON](lampOS/dev/reference/wire.md)).

1. [Connect](lampOS/dev/tutorials/01-connect.md): your first program.
2. [Topics](lampOS/dev/tutorials/02-topics.md): listen to the joints, read a kept value.
3. [Services](lampOS/dev/tutorials/03-services.md): say one word, request one nod.
4. [Publish](lampOS/dev/tutorials/04-publish.md): your own topic, read back.
5. [A reflex](lampOS/dev/tutorials/05-reflex.md): a nod when someone sits down.
6. [A move](lampOS/dev/tutorials/06-move.md): three poses, in degrees from standing.
7. [Camera and microphone](lampOS/dev/tutorials/07-camera-and-mic.md): frames and sound, without recording.
8. [Think fast](lampOS/dev/tutorials/08-think-fast.md): a line from the lamp's chat model.
9. [Think slow](lampOS/dev/tutorials/09-think-slow.md): a task for the lamp's agent, followed to its answer.

## Part 4: Build full programs

Complete programs, simple to advanced. Read them, run them, change them: copy a program from its
page, or get them all (about 10 MB; a full clone is about 1 GB):

```sh
git clone --depth 1 --filter=blob:none --sparse https://github.com/autonomous-ai/lampOS
cd lampOS && git sparse-checkout set lampOS/dev && cd lampOS/dev
```

You end up in `lampOS/dev`, with the programs in `showcase/` and `examples/`.

Stand the lamp fully (100% in the app) first: a partly standing
lamp drops moves. On `lm sim` you play the room yourself
([how](lampOS/dev/concepts.md#real-lamp-and-simulated-lamp-lm-sim)); 5, 7 and 9 have nothing to sense
there: they need a lamp.

1. [Hello nod](lampOS/dev/showcase/hello-nod/README.md): back at your desk, a small nod and a warm glow.
2. [A curious look](lampOS/dev/examples/new_gesture.py): a gesture of your own.
3. [Clap twice for light](lampOS/dev/showcase/clap-light/README.md): two claps switch the light, in your colour.
4. [See you](lampOS/dev/showcase/see-you/README.md) (think fast): you leave after a long sitting; it turns your way with one warm line.
5. [Light that listens](lampOS/dev/examples/sound_light.py): the room's loudness gently brightens the light.
6. [Stretch reminder](lampOS/dev/examples/sitting_nudge.py): one nudge after a long sitting.
7. [Look this way](lampOS/dev/examples/turn_to_face.py): it turns toward your face.
8. [Replay a minute](lampOS/dev/examples/record_replay.py): record a minute of topics, play it back.
9. [A little dance](lampOS/dev/showcase/little-dance/README.md): music plays, it sways in time, then listens.
10. [Plan my evening](lampOS/dev/showcase/plan-evening/README.md) (think slow): its agent plans your evening; you watch it think, then hear it.
11. [Focus buddy](lampOS/dev/showcase/focus-buddy/README.md) (runs on the lamp all day): a quiet pomodoro of stretch, break and pride.

**Looking for an idea?** [20 things to build](lampOS/dev/ideas.md), from a no-code Magic 8-ball to two lamps that call each other.

## Deploy on your lamp

When it works, put it on the lamp: it runs there, no laptop needed.

1. **A Physical Skill:** `lm skill push pep-talk` ([Part 2](#part-2-physical-skills)).
2. **A program:** `lm deploy hello.py` ([deploy, apps and logs](lampOS/dev/cli.md#deploy--put-a-program-on-the-lamp)).
3. **On the simulated lamp:** no lamp yet? Run `lm sim`, then `lm deploy` to it the same way (programs only: it doesn't run skills yet).

## Concepts

[How a lamp program fits together](lampOS/dev/concepts.md): body, senses and brains, topics and services,
in depth.

## Reference

- [The Python library](lampOS/dev/python/README.md): every call at a glance, what raises and what returns,
  a first program.
- [The `lm` command](lampOS/dev/cli.md): every command.
- [For coding agents](lampOS/dev/AGENTS.md): one page an AI coding agent reads to build lamp programs.
- [Topics and services](lampOS/dev/reference/): every one, with its fields and an example.
- [Any language](lampOS/dev/reference/wire.md): the bridge's wire, with a whole program in Node.

## About this repository

lampOS, the OS every Autonomous lamp ships, is in [`lampOS/`](lampOS/README.md); this guide lives in
[`lampOS/dev/`](lampOS/dev/). The other top-level folders are V1, the earlier OS, kept for
reference; V1's home is the [`main`](../../tree/main) branch. The overview this page replaced is
[here](https://github.com/autonomous-ai/lampOS/blob/ad74973ba91725e5c41a35c4eef147ecf265e7cf/README.md).
