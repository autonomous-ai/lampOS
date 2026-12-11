# Build for your lamp

Make your lamp sense, move, light up, talk and think, with or without code.

<a id="1-set-up"></a>

## Set up (5 minutes)

### With a lamp

In the app, open it → `</>` → **Connect SDK**. Run this with the name on its label in place of
`lamp-1a2b`:

```sh
curl -LsSf https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/dev/start.sh | sh -s -- lamp-1a2b
```

It nods; paste the lines it prints. A sleeping lamp won't: tap its head. If it isn't found, look for
it (on a Mac, first allow your terminal in System Settings > Privacy & Security > Local Network):

<!-- checked: read-only -->
```sh
export LAMP=lamp-1a2b.local
lm find lamp-1a2b
```

### Without a lamp

On an Apple silicon Mac or x86_64 Linux. **Start the simulated lamp** (no Docker, no build) and
leave it running:

```sh
curl -fsSL https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/tools/native-sim.sh | bash
```

Open the browser link it prints: your browser is its camera, microphone and speaker. Then, **in a
second terminal**:

```sh
export LAMP=127.0.0.1:8765
curl -LsSf https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/dev/start.sh | sh
```

It nods; paste the lines it prints. `lm mirror` shows it in 3D. Its thinking is a fixed line: no
model or agent.

### Have a lamp?

Skip the two steps above. In the app, open it → `</>` → **Connect SDK**, then run this with the name
on its label in place of `lamp-1a2b`. It nods; paste the lines it prints.

```sh
curl -LsSf https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/dev/start.sh | sh -s -- lamp-1a2b
```

A lamp put to sleep won't nod: tap its head first.

**Or step by step.**

**1. Install** (Python 3.10 or newer). If `python3 --version` is older, as on a stock Mac,
run `brew install python@3.12` and use `python3.12` below.

```sh
python3 -m venv --clear .venv && . .venv/bin/activate
pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.95/lampos_kit-0.1.95-py3-none-any.whl
```

**2. Turn it on:** in the app, open your lamp → `</>` → **Connect SDK**.

**3. Find your lamp** by the name on its label:

<!-- checked: read-only -->
```sh
export LAMP=lamp-1a2b.local
lm find lamp-1a2b
```

Not found on a Mac? Allow your terminal in System Settings > Privacy & Security > Local Network,
then reopen it.

</details>

## How your lamp works

A lamp, real or simulated, is a set of programs: `lamp-eyes` sees, `lamp-ears` hears, `lamp-voice` talks,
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
  YOUR COMPUTER                              YOUR LAMP
   your program, lm, Mirror  ◀── Wi-Fi ──▶   bridge ──▶ eyes, voice, body …
            │
            └─────── same names ───────▶     SIMULATED LAMP, on your computer
```

`lm deploy` moves your program onto a real lamp, no computer needed.

- **Any language:** Python has the library; others talk to the bridge directly ([WebSocket, JSON](reference/wire.md)).
- **Moves and gestures:** the body plays them and says when each is done.
- **Light:** borrow the ring for a while, then give it back.
- **Think fast:** a quick line from the lamp's chat model, in its character.
- **Think slow:** a task for its agent (OpenClaw or Hermes; by voice, also Claude Code, Codex or OpenCode).

More in [Concepts](concepts.md).

## Part 1: CLI

No code: the `lm` command, about 5 minutes a step, on either lamp.

1. [At a glance](tutorials/cli/01-at-a-glance.md): reach your lamp, see what it has.
2. [Topics](tutorials/cli/02-topics.md): read what the lamp senses, live.
3. [Services](tutorials/cli/03-services.md): make it speak and nod.
4. [Your topic](tutorials/cli/04-your-topic.md): publish your own messages.
5. [Move and light](tutorials/cli/05-move-and-light.md): a move of your own, the ring's light.
6. [Think fast](tutorials/cli/06-think-fast.md): a quick line from the lamp's chat model.
7. [Think slow](tutorials/cli/07-think-slow.md): a task for the lamp's agent, and the brains a lamp can use.
8. [Mirror](tutorials/cli/08-mirror.md): watch the lamp live in your browser.

## Part 2: Physical Skills

Most agents' skills are digital. Your lamp's Physical Skills move, light up and speak in the room:
two small files, no code. Simulated, you run and push them with `lm`; asking by voice, noticing you
and its agent need a real lamp.

1. [Physical Skills on your lamp](tutorials/skills/01-on-your-lamp.md): list them, run one, remove one.
2. [Your first Physical Skill](tutorials/skills/02-first-skill.md): a pep talk with a nod and a warm light, when you ask.
3. [Proactive Skills](tutorials/skills/03-proactive-skills.md): they start themselves when the lamp notices something, like you arriving.
4. [Celebrate](tutorials/skills/04-celebrate.md): say "I did it!" and it cheers, with a happy move and a bright light.
5. [Goodnight](tutorials/skills/05-goodnight.md) (proactive): you leave late at night; it dims and rests.
6. [Plan my evening](tutorials/skills/06-plan-my-evening.md) (think slow): its agent plans your evening while the light breathes.

## Part 3: Code your lamp

Each step does in Python what its Part 1 twin did, on either lamp. In your own Python (3.10+):

```sh
pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.89/lampos_kit-0.1.89-py3-none-any.whl
```

1. [Connect](tutorials/01-connect.md): your first program.
2. [Topics](tutorials/02-topics.md): listen to the joints, read a kept value.
3. [Services](tutorials/03-services.md): say one word, request one nod.
4. [Publish](tutorials/04-publish.md): your own topic, read back.
5. [A reflex](tutorials/05-reflex.md): a nod when someone sits down.
6. [A move](tutorials/06-move.md): three poses, in degrees from standing.
7. [Camera and microphone](tutorials/07-camera-and-mic.md): frames and sound, without recording.
8. [Think fast](tutorials/08-think-fast.md): a line from the lamp's chat model.
9. [Think slow](tutorials/09-think-slow.md): a task for the lamp's agent, followed to its answer.

## Part 4: Build full programs

Complete programs, simple to advanced, in [showcase/](showcase/) and [examples/](examples/).
Stand a real lamp at 100% in the app first. 5, 7 and 9 need one; to
[play the room yourself](concepts.md#real-lamp-and-simulated-lamp-lm-sim), use `lm sim`.

1. [Hello nod](showcase/hello-nod/README.md): back at your desk, a small nod and a warm glow.
2. [A curious look](examples/new_gesture.py): a gesture of your own.
3. [Clap twice for light](showcase/clap-light/README.md): two claps switch the light, in your colour.
4. [See you](showcase/see-you/README.md) (think fast): you leave after a long sitting; it turns your way with one warm line.
5. [Light that listens](examples/sound_light.py): the room's loudness gently brightens the light.
6. [Stretch reminder](examples/sitting_nudge.py): one nudge after a long sitting.
7. [Look this way](examples/turn_to_face.py): it turns toward your face.
8. [Replay a minute](examples/record_replay.py): record a minute of topics, play it back.
9. [A little dance](showcase/little-dance/README.md): music plays, it sways in time, then listens.
10. [Plan my evening](showcase/plan-evening/README.md) (think slow): its agent plans your evening; you watch it think, then hear it.
11. [Focus buddy](showcase/focus-buddy/README.md) (runs on the lamp all day): a quiet pomodoro of stretch, break and pride.

**Looking for an idea?** [20 things to build](ideas.md), from a no-code Magic 8-ball to two lamps that call each other.

## Deploy on your lamp

1. **A Physical Skill**, on either lamp: `lm skill push pep-talk` ([Part 2](#part-2-physical-skills)).
2. **A program**, on a real lamp only: save [heartbeat.py](cli.md#deploy--put-a-program-on-the-lamp), then
   `lm deploy heartbeat.py`. Read it with `lm logs heartbeat`; stop it with `lm stop heartbeat`.

## Reference

- [The Python library](python/README.md): every call.
- [The `lm` command](cli.md): every command.
- [For coding agents](AGENTS.md): one page for an AI coding agent.
- [Topics and services](reference/): every one, with its fields and an example.
- [Any language](reference/wire.md): the bridge's wire, with a whole program in Node.
