# Lamp hackathon

<p align="center">
  <a href="https://www.autonomous.ai/lamp-hackathon"><img src="images/hackathon-banner.webp" alt="#1 Lamp Hackathon: win a real Lamp. The Lamp at a desk, its ring lit." width="900"></a>
</p>

**Teach Lamp, our desk robot, a new trick.** Theme: **Lamp at Work**.

- 🗓️ **Fri Dec 18 – Jan 3** (PST) · online, free, worldwide
- 💻 **No lamp needed:** build a skill or an app on the simulator (macOS or Linux, Python 3.10+)
- 🏆 **The most-loved entry wins a real Lamp** · submit by Jan 3, 11:59 pm PST
- ✉️ Starter kit and rules by email on Dec 18 · [join the waitlist](https://www.autonomous.ai/lamp-hackathon)

Start building below. 👇

## Build for your lamp

Make your lamp sense, move, light up, talk and think, with or without code.

<a id="1-set-up"></a>

## Set up (5 minutes)

**One command** (Mac or Linux): turn on **Connect SDK** (step 2), then run this with your lamp's
name from its label in place of `lamp-1a2b`. Your lamp nods; paste the lines it prints.

```sh
curl -LsSf https://raw.githubusercontent.com/autonomous-ai/physical-ai/main/sdk/start.sh | sh -s -- lamp-1a2b
```

A lamp put to sleep won't nod: tap its head first.

**Or step by step.**

**1. Install.** [uv](https://docs.astral.sh/uv/) fetches the Python it needs: no Python or brew first.

```sh
command -v uv >/dev/null || curl -LsSf https://astral.sh/uv/install.sh | sh
. "$HOME/.local/bin/env" 2>/dev/null || true
uv venv --seed --python 3.12 .venv && . .venv/bin/activate
uv pip install physical-ai-sdk==0.1.113rc3
```

Other ways to get Python 3.10+: [Python setup](../../sdk/guide/python-setup.md). In JavaScript:
[the JavaScript library](../../sdk/js/README.md).

**2. Start with a real lamp:** in the app, open your lamp → `</>` → **Connect SDK**, then find it by the name on its label:

<!-- checked: read-only -->
```sh
export ROBOT=lamp-1a2b.local
pai find lamp-1a2b
```

It prints:

```text
lamp-1a2b.local  192.168.1.42
```

Not found on a Mac? Allow your terminal in System Settings > Privacy & Security > Local Network,
then reopen it.

**3. Without a lamp:** in a second terminal, in the same folder, run:

```sh
. .venv/bin/activate
pai sim
```

It starts a simulated lamp on your computer. Paste the `export ROBOT=…` line it prints into your
first terminal, then `pai doctor`; `pai mirror` shows it in 3D. Port taken? `pai sim --port PORT`.

For the full virtual lamp (your browser's camera and microphone, Physical Skills, a real voice with a
key below), run instead:

```sh
curl -fsSL https://raw.githubusercontent.com/autonomous-ai/physical-ai/main/os/tools/native-sim.sh | bash
```

Port taken? End with `| bash -s -- --kit=PORT`.

Or own one from our website, [autonomous.ai/lamp](https://www.autonomous.ai/lamp), and go back to step 2.

**For the simulated lamp, to hear and talk, get a key** at https://www.autonomous.ai/api-keys/lamp-hackathon: your
email, the link it sends you, **Get my key**. Copy it; it shows once. Put it in a `.env` file in the folder you
run step 3 from (the virtual lamp of kit 0.1.99 and newer; a real lamp needs no `.env`):

```text
PAI_RELAY_KEY=your-key
```

For an older `lamp-sim` bundle, use `LAMP_RELAY_KEY` instead, as the launcher prints.
Never commit `.env` or share the key. Your daily limit, when it resets and when your key ends are on the
usage page: https://www.autonomous.ai/api-keys/usage. Lost the key? Register again with the same email; the
old one stops in a minute.

## How your lamp works

Your lamp is a set of programs: `pai-eyes` sees, `pai-ears` hears, `pai-voice` talks,
`pai-body` moves, `pai-tasks` thinks. Yours is one more. They talk through **topics** (one program
tells, any listens) and **services** (one asks, another answers), from your laptop over Wi-Fi.

- **Any language:** Python has the library; others talk to the bridge directly ([WebSocket, JSON](../../sdk/reference/wire.md)).
- **Moves and gestures:** the body plays them and says when each is done.
- **Light:** borrow the ring for a while, then give it back.
- **Think fast:** a quick line from the lamp's chat model, in its character.
- **Think slow:** a task for the lamp's agent (OpenClaw or Hermes); by voice, also Claude Code, Codex or OpenCode.

More in [Concepts](../../sdk/guide/concepts.md).

## Part 1: CLI

No code: the `pai` command, about 5 minutes a step.

1. [At a glance](../../sdk/guide/tutorials/cli/01-at-a-glance.md): find your lamp, see what it has.
2. [Topics](../../sdk/guide/tutorials/cli/02-topics.md): read what the lamp senses, live.
3. [Services](../../sdk/guide/tutorials/cli/03-services.md): make it speak and nod.
4. [Your topic](../../sdk/guide/tutorials/cli/04-your-topic.md): publish your own messages.
5. [Move and light](../../sdk/guide/tutorials/cli/05-move-and-light.md): a move of your own, the ring's light.
6. [Think fast](../../sdk/guide/tutorials/cli/06-think-fast.md): a quick line from the lamp's chat model.
7. [Think slow](../../sdk/guide/tutorials/cli/07-think-slow.md): a task for the lamp's agent, and the brains a lamp can use.
8. [Mirror](../../sdk/guide/tutorials/cli/08-mirror.md): watch the lamp live in your browser.

## Part 2: Physical Skills

Most agents' skills are digital. Your lamp's Physical Skills move, light up and speak in the room:
two small files, no code. Runs on either lamp.

1. [Physical Skills on your lamp](../../sdk/guide/tutorials/skills/01-on-your-lamp.md): list them, run one, remove one.
2. [Your first Physical Skill](../../sdk/guide/tutorials/skills/02-first-skill.md): a pep talk with a nod and a warm light, when you ask.
3. [Proactive Skills](../../sdk/guide/tutorials/skills/03-proactive-skills.md): they start themselves when the lamp notices something, like you arriving.
4. [Celebrate](../../sdk/guide/tutorials/skills/04-celebrate.md): say "I did it!" and it cheers, with a happy move and a bright light.
5. [Goodnight](../../sdk/guide/tutorials/skills/05-goodnight.md) (proactive): you leave late at night; it dims and rests.
6. [Plan my evening](../../sdk/guide/tutorials/skills/06-plan-my-evening.md) (think slow): its agent plans your evening while the light breathes.

## Part 3: Code your lamp

Each step does in Python what its Part 1 twin did. [Other languages](../../sdk/reference/wire.md) talk to the bridge directly.

1. [Connect](../../sdk/guide/tutorials/01-connect.md): your first program.
2. [Topics](../../sdk/guide/tutorials/02-topics.md): listen to the joints, read a kept value.
3. [Services](../../sdk/guide/tutorials/03-services.md): say one word, request one nod.
4. [Publish](../../sdk/guide/tutorials/04-publish.md): your own topic, read back.
5. [A reflex](../../sdk/guide/tutorials/05-reflex.md): a nod when someone sits down.
6. [A move](../../sdk/guide/tutorials/06-move.md): three poses, in degrees from standing.
7. [Camera and microphone](../../sdk/guide/tutorials/07-camera-and-mic.md): frames and sound, without recording.
8. [Think fast](../../sdk/guide/tutorials/08-think-fast.md): a line from the lamp's chat model.
9. [Think slow](../../sdk/guide/tutorials/09-think-slow.md): a task for the lamp's agent, followed to its answer.

## Part 4: Build full programs

Complete programs, simple to advanced, in [showcase/](../../sdk/examples/showcase/) and [examples/](../../sdk/examples/).
Stand the lamp at 100% in the app first. 5, 7 and 9 need a lamp; on `pai sim`,
[play the room yourself](../../sdk/guide/concepts.md#real-lamp-and-simulated-lamp).

1. [Hello nod](../../sdk/examples/showcase/hello-nod/README.md): back at your desk, a small nod and a warm glow.
2. [A curious look](../../sdk/examples/new_gesture.py): a gesture of your own.
3. [Clap twice for light](../../sdk/examples/showcase/clap-light/README.md): two claps switch the light, in your colour.
4. [See you](../../sdk/examples/showcase/see-you/README.md) (think fast): you leave after a long sitting; it turns your way with one warm line.
5. [Light that listens](../../sdk/examples/sound_light.py): the room's loudness gently brightens the light.
6. [Stretch reminder](../../sdk/examples/sitting_nudge.py): one nudge after a long sitting.
7. [Look this way](../../sdk/examples/turn_to_face.py): it turns toward your face.
8. [Replay a minute](../../sdk/examples/record_replay.py): record a minute of topics, play it back.
9. [A little dance](../../sdk/examples/showcase/little-dance/README.md): music plays, it sways in time, then listens.
10. [Plan my evening](../../sdk/examples/showcase/plan-evening/README.md) (think slow): its agent plans your evening; you watch it think, then hear it.
11. [Focus buddy](../../sdk/examples/showcase/focus-buddy/README.md) (runs on the lamp all day): a quiet pomodoro of stretch, break and pride.

**Looking for an idea?** [20 things to build](../../sdk/guide/ideas.md), from a no-code Magic 8-ball to two lamps that call each other.

## Deploy on your lamp

It runs on the lamp, no laptop needed.

1. **A Physical Skill:** `pai skill push pep-talk` ([Part 2](#part-2-physical-skills)).
2. **A program:** save [heartbeat.py](../../sdk/guide/cli.md#deploy--put-a-program-on-the-lamp), then
   `pai deploy heartbeat.py`. Read it with `pai logs heartbeat`; stop it with `pai stop heartbeat`.
3. **No lamp:** `pai deploy` to `pai sim` the same way (programs only).

## Concepts

[How a lamp program fits together](../../sdk/guide/concepts.md): body, senses, brains, topics and services.

## Reference

- [The Python library](../../sdk/python/README.md): every call.
- [The `pai` command](../../sdk/guide/cli.md): every command.
- [For coding agents](../../sdk/AGENTS.md): one page for an AI coding agent.
- [Topics and services](../../sdk/reference/): every one, with its fields and an example.
- [Any language](../../sdk/reference/wire.md): the bridge's wire, with a whole program in Node.
