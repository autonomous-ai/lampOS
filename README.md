![The lamp, moving and lighting up](lampOS/dev/media/banner.gif)

# Build for your lamp

Make your lamp sense, move, light up, talk and think, with or without code.

<a id="1-set-up"></a>

## Set up (5 minutes)

**One command** (Mac or Linux): turn on **Connect SDK** (step 2), then run this with your lamp's
name from its label in place of `lamp-1a2b`. It installs the kit and your lamp nods once.

```sh
curl -LsSf https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/dev/start.sh | sh -s -- lamp-1a2b
```

A lamp put to sleep won't nod: tap its head first.

**Or step by step.**

**1. Install** (Python 3.10 or newer). If `python3 --version` is older, as on a stock Mac,
run `brew install python@3.12` and use `python3.12` below.

```sh
python3 -m venv --clear .venv && . .venv/bin/activate
pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.56/lampos_kit-0.1.56-py3-none-any.whl
```

**2. Turn it on:** in the app, open your lamp → `</>` → **Connect SDK**.

**3. Find your lamp** by the name on its label:

<!-- checked: read-only -->
```sh
export LAMP=lamp-1a2b.local
lm find lamp-1a2b
```

It prints:

```text
lamp-1a2b.local  192.168.1.42
```

Not found on a Mac? Allow your terminal in System Settings > Privacy & Security > Local Network,
then reopen it.

**No lamp?** In a second terminal, in the same folder, run `. .venv/bin/activate && lm sim`.
Paste the `export LAMP=…` line it prints into your first terminal.
`lm mirror` shows it in 3D. Parts 1 and 3 work on it, except Part 3's step 7. Part 2 needs a lamp.

## How your lamp works

Your lamp is a set of programs: `lamp-eyes` sees, `lamp-ears` hears, `lamp-voice` talks,
`lamp-body` moves, `lamp-tasks` thinks. Yours is one more. They talk two ways:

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

- **Any language:** Python has the library; others talk to the bridge directly ([WebSocket, JSON](lampOS/dev/reference/wire.md)).
- **Moves and gestures:** the body plays them and says when each is done.
- **Light:** borrow the ring for a while, then give it back.
- **Think fast:** a quick line from the lamp's chat model, in its character.
- **Think slow:** a task for the lamp's agent (OpenClaw or Hermes); by voice, also Claude Code, Codex or OpenCode.

More in [Concepts](lampOS/dev/concepts.md).

## Part 1: CLI

No code: the `lm` command, about 5 minutes a step.

1. [At a glance](lampOS/dev/tutorials/cli/01-at-a-glance.md): find your lamp, see what it has.
2. [Topics](lampOS/dev/tutorials/cli/02-topics.md): read what the lamp senses, live.
3. [Services](lampOS/dev/tutorials/cli/03-services.md): make it speak and nod.
4. [Your topic](lampOS/dev/tutorials/cli/04-your-topic.md): publish your own messages.
5. [Move and light](lampOS/dev/tutorials/cli/05-move-and-light.md): a move of your own, the ring's light.
6. [Think fast](lampOS/dev/tutorials/cli/06-think-fast.md): a quick line from the lamp's chat model.
7. [Think slow](lampOS/dev/tutorials/cli/07-think-slow.md): a task for the lamp's agent, and the brains a lamp can use.
8. [Mirror](lampOS/dev/tutorials/cli/08-mirror.md): watch the lamp live in your browser.

## Part 2: Physical Skills

Most agents' skills are digital. Your lamp's Physical Skills move, light up and speak in the room:
two small files, no code. Needs a real lamp.

1. [Physical Skills on your lamp](lampOS/dev/tutorials/skills/01-on-your-lamp.md): list them, run one, remove one.
2. [Your first Physical Skill](lampOS/dev/tutorials/skills/02-first-skill.md): a pep talk with a nod and a warm light, when you ask.
3. [Proactive Skills](lampOS/dev/tutorials/skills/03-proactive-skills.md): they start themselves when the lamp notices something, like you arriving.
4. [Celebrate](lampOS/dev/tutorials/skills/04-celebrate.md): say "I did it!" and it cheers, with a happy move and a bright light.
5. [Goodnight](lampOS/dev/tutorials/skills/05-goodnight.md) (proactive): you leave late at night; it dims and rests.
6. [Plan my evening](lampOS/dev/tutorials/skills/06-plan-my-evening.md) (think slow): its agent plans your evening while the light breathes.

## Part 3: Code your lamp

Each step does in Python what its Part 1 twin did. [Other languages](lampOS/dev/reference/wire.md) talk to the bridge directly.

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

Complete programs, simple to advanced, in [showcase/](lampOS/dev/showcase/) and [examples/](lampOS/dev/examples/).
Stand the lamp at 100% in the app first. 5, 7 and 9 need a lamp; on `lm sim`,
[play the room yourself](lampOS/dev/concepts.md#real-lamp-and-simulated-lamp-lm-sim).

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

It runs on the lamp, no laptop needed.

1. **A Physical Skill:** `lm skill push pep-talk` ([Part 2](#part-2-physical-skills)).
2. **A program:** save [heartbeat.py](lampOS/dev/cli.md#deploy--put-a-program-on-the-lamp), then
   `lm deploy heartbeat.py`. Read it with `lm logs heartbeat`; stop it with `lm stop heartbeat`.
3. **No lamp:** `lm deploy` to `lm sim` the same way (programs only).

## Ship your app

An app is a program packaged to run on the lamp by itself: a folder with `app.json` and `src/`. This
is the smallest `app.json` the check takes, in a folder `my-app` beside `src/my_app.py`:

```json
{"version": "1.0.0", "title": "My app", "runtime": {"name": "python3", "entry": "my_app"},
 "grants": ["body"], "triggers": [], "min_build": 15672}
```

What you can do with it today:

| Step | Command | Today |
|---|---|---|
| Check it | `lm app check my-app` | Works: no account, no lamp, no network. |
| Pack it | `lm app pack my-app` | Works the same way: writes `my-app-1.0.0.tar`, unsigned. |
| Run it on your own lamp | `lamp app push my-app` | No account. Needs the [SDK](lampOS/dev/../sdk/python/README.md#install) (its command is `lamp`), developer access turned on in the phone app and a pairing with `skills`. Still marked in development; not on `lm sim` or the virtual lamp. |
| Send it to the Store | `lm app submit my-app` | Needs an Autonomous account. **There is no sign-up for outside developers yet**, so this step is closed to you. |
| List it for everyone | `lamp app request-public ID` | After a submitted app passes review; staff decide. |

To try your program with no lamp, run it against `lm sim` as an ordinary program. The package format
and every Store command are in the SDK's [Publish your app](lampOS/dev/../sdk/python/README.md#publish-your-app).

## Concepts

[How a lamp program fits together](lampOS/dev/concepts.md): body, senses, brains, topics and services.

## Reference

- [The Python library](lampOS/dev/python/README.md): every call.
- [The `lm` command](lampOS/dev/cli.md): every command.
- [For coding agents](lampOS/dev/AGENTS.md): one page for an AI coding agent.
- [Topics and services](lampOS/dev/reference/): every one, with its fields and an example.
- [Any language](lampOS/dev/reference/wire.md): the bridge's wire, with a whole program in Node.

## About this repository

lampOS, the OS every Autonomous lamp ships, is in [`lampOS/`](lampOS/README.md); this guide lives in
[`lampOS/dev/`](lampOS/dev/). The other top-level folders are V1, the earlier OS, kept for
reference; V1's home is the [`main`](../../tree/main) branch. The overview this page replaced is
[here](https://github.com/autonomous-ai/lampOS/blob/ad74973ba91725e5c41a35c4eef147ecf265e7cf/README.md).
