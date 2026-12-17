<p align="center">
  <a href="https://www.autonomous.ai/lamp-hackathon"><img src="robots/lamp/images/hackathon-banner.webp" alt="#1 Lamp Hackathon: win a real Lamp" width="900"></a>
</p>

### 🔥 The #1 Lamp Hackathon is ON · Dec 18 → Jan 3

Your desk lamp, but it **sees, hears, talks and moves**. Teach it a new trick. Theme: **Lamp at Work** 💡
Online · free · worldwide · the most-loved build **wins a real Lamp** 🏆 · 👉 **[Grab your spot](https://www.autonomous.ai/lamp-hackathon)**

> [!TIP]
> **No lamp? No problem 🧪** [Install the CLI](#1-set-up), then start a virtual one: `pai sim --background`, and `pai mirror` to watch it. The tutorials need no key. For the full virtual lamp that hears and talks, follow [this link](https://www.autonomous.ai/api-keys/lamp-hackathon) to issue an API key, put it in a `.env` and [run your virtual lamp](os/crates/sim/README.md#without-a-build-or-docker) (Apple silicon Mac or x86-64 Linux):
>
> ```sh
> PAI_RELAY_KEY=paste-your-key-here
> ```

---

https://github.com/user-attachments/assets/c3d3083c-ef1f-4012-be53-89b2b9959f87

AI agents have a mind but no body. Robots have a body but no mind.

**PhysicalAI** is the open-source operating system that brings them together. **Give any agent a body**: eyes, ears, voice, and joints. **Give any robot a mind**: it sees, hears, talks, thinks, and acts.

Welcome to the age of agentic robotics.

<p><b>Supported agents</b> · <a href="agents">Bring your own</a></p>
<p>
  <a href="https://claude.com/claude-code"><img src="sdk/media/cards/agent-claude-code.webp" alt="Claude Code" width="24%"></a>
  <a href="https://github.com/openai/codex"><img src="sdk/media/cards/agent-codex.webp" alt="Codex" width="24%"></a>
  <a href="https://github.com/openclaw/openclaw"><img src="sdk/media/cards/agent-openclaw.webp" alt="OpenClaw" width="24%"></a>
  <a href="https://nousresearch.com"><img src="sdk/media/cards/agent-hermes.webp" alt="Hermes" width="24%"></a>
</p>

<p><b>Supported robots</b> · <a href="robots/_template">Bring your own</a></p>
<p>
  <a href="robots/lamp"><img src="sdk/media/cards/robot-lamp.webp" alt="Lamp, a white desk lamp on a jointed arm" width="24%"></a>
  <a href="https://autonomous.ai/intern"><img src="sdk/media/cards/robot-intern.webp" alt="Intern, a black pyramid with a glowing tip" width="24%"></a>
  <a href="robots/reachy-mini"><img src="sdk/media/cards/robot-reachy-mini.webp" alt="Reachy Mini, a small white robot with two antennas" width="24%"></a>
  <a href="robots/unitree-go2w"><img src="sdk/media/cards/robot-go2-w.webp" alt="Unitree Go2-W, a four-legged robot on wheels" width="24%"></a>
</p>

<a id="1-set-up"></a>

## Set up your robot

On Windows, open PowerShell and run `python -m pip install physical-ai-sdk==0.1.113rc7` with Python 3.10 or newer.

On macOS or Linux, install the CLI:

```sh
curl -LsSf https://autonomous.ai/pai | sh
```

Then open a new terminal, or run the `export PATH=` line it prints. The installer lists nearby robots and stops there. Match the name on your robot’s label, then replace `lamp-1a2b` below. Use a trusted network. Anyone on it can control the robot after setup.

```sh
pai use lamp-1a2b
pai hello lamp-1a2b
pai mirror
```

**No robot?** Start a virtual lamp and watch it in your browser. If it prints an `export ROBOT=` line, run that in each terminal you use.

```sh
pai sim --background
pai mirror
```

## Write your first program

From the CLI:

```sh
pai say "Hello, world"
pai fast "Say good morning"    # its quick mind answers
pai slow "Plan my evening"     # its agent takes the task
```

In Python (3.10+), make a project environment and install the SDK ([other ways](sdk/guide/python-setup.md)):

```sh
uv venv --seed --python 3.12 .venv && . .venv/bin/activate
uv pip install physical-ai-sdk==0.1.113rc7
```

Save this as `hello.py`, run `python hello.py` and watch Mirror for the nod:

```python
import pai

robot = pai.connect()
robot.say("Hello, world")
robot.gesture("nod")
```

In JavaScript (Node.js 22+), install the SDK:

```sh
npm install @autonomous-ai/physical-ai@0.1.113-rc.7
```

Using a virtual lamp? Set `ROBOT` to the address shown by `pai sim status --json` before running `node first.mjs`. On macOS or Linux, `eval "$(pai sim --background)"` starts the lamp if needed and sets `ROBOT` for you.

```js
import * as pai from "@autonomous-ai/physical-ai";

const robot = await pai.connect();
await robot.call("voice/say", { text: "Hello, world" });
await robot.call("body/mood", { gesture: "nod" });
robot.close();
```

## Key concepts

**Programs** are the robot's apps, one job each: `pai-eyes` sees, `pai-voice` listens and speaks, `pai-body` moves. Yours run beside them. They talk in three ways:

```text
  TOPICS    One program shares news with anyone listening. Nobody waits.

     pai-eyes ───▶ room/presence ──┬──▶ a skill
                                   └──▶ your program

  SERVICES  One program asks and waits for one answer.

     pai-voice ───── schedule/call  "status" ──▶ pai-schedule
     pai-voice ◀──── 1 item ──────────────────── pai-schedule

  ACTIONS   Start work, follow it and get one result. You can ask it to stop.

     pai-skills ──── voice/say  "Hi there" ────▶ pai-voice
     pai-skills ◀─── accepted, with a goal ID ── pai-voice
     pai-skills ◀─── feedback (begun) ────────── pai-voice
     pai-skills ◀─── result (spoken) ─────────── pai-voice
```

[More on topics, services and actions](os/docs/bus.md#services-and-actions)

## How you build for it

```text
  YOUR LAPTOP                                 YOUR ROBOT
 ┌────────────────────────────┐    Wi-Fi     ┌────────────────────────────┐
 │  your program  (Python)    │              │           ┌─▶ pai-eyes     │
 │  pai           (terminal)  │◀────────────▶│  bridge ──┼─▶ pai-voice    │
 │  Mirror        (browser)   │              │           └─▶ pai-body …   │
 └────────────────────────────┘              └────────────────────────────┘
               │                                            ▲
               └─────────────── pai deploy ─────────────────┘
                     your program then runs on the robot, no laptop needed
```

Python, JavaScript or [any language](sdk/reference/wire.md) over WebSocket.

## Tutorials

### Part 1: CLI

Control your robot from the terminal. No code.

1. [At a glance](sdk/guide/tutorials/cli/01-at-a-glance.md): run `pai robots`, say hello and open Mirror.
2. [Topics](sdk/guide/tutorials/cli/02-topics.md): read what the robot senses, live.
3. [Services](sdk/guide/tutorials/cli/03-services.md): make it speak and nod.
4. [Your topic](sdk/guide/tutorials/cli/04-your-topic.md): publish your own messages.
5. [Move and light](sdk/guide/tutorials/cli/05-move-and-light.md): a move of your own, the ring's light.
6. [Think fast](sdk/guide/tutorials/cli/06-think-fast.md): a quick line from your robot's chat model.
7. [Think slow](sdk/guide/tutorials/cli/07-think-slow.md): a task for your robot's agent, and the available models.
8. [Mirror](sdk/guide/tutorials/cli/08-mirror.md): watch the simulated lamp in your browser.
9. [What your robot senses](sdk/guide/tutorials/cli/09-senses.md): pat the head for a nod.

### Part 2: Physical Skills

Make your robot move, light up and speak with two small files. No code. No robot? Use the [virtual lamp](os/crates/sim/README.md#without-a-build-or-docker).

1. [Physical Skills on your robot](sdk/guide/tutorials/skills/01-on-your-lamp.md): list them, run one, remove one.
2. [Your first Physical Skill](sdk/guide/tutorials/skills/02-first-skill.md): a pep talk with a nod and a warm light, when you ask.
3. [Proactive Skills](sdk/guide/tutorials/skills/03-proactive-skills.md): they start themselves when the robot notices something, like you arriving.
4. [Celebrate](sdk/guide/tutorials/skills/04-celebrate.md): say "I did it!" and it cheers, with a happy move and a bright light.
5. [Goodnight](sdk/guide/tutorials/skills/05-goodnight.md) (proactive): a late departure triggers a minute of warm light and a rest request.
6. [Plan my evening](sdk/guide/tutorials/skills/06-plan-my-evening.md) (think slow): its agent plans your evening while the light breathes.

### Part 3: Code your robot

The same steps in Python. [JavaScript](sdk/js/README.md) · [other languages](sdk/reference/wire.md).

1. [Connect](sdk/guide/tutorials/01-connect.md): your first program.
2. [Topics](sdk/guide/tutorials/02-topics.md): listen to the joints, read a kept value.
3. [Services](sdk/guide/tutorials/03-services.md): say one word, request one nod.
4. [Publish](sdk/guide/tutorials/04-publish.md): your own topic, read back.
5. [A reflex](sdk/guide/tutorials/05-reflex.md): a nod when someone sits down.
6. [A move](sdk/guide/tutorials/06-move.md): three poses, in degrees from standing.
7. [Camera and microphone](sdk/guide/tutorials/07-camera-and-mic.md): frames and sound, without recording.
8. [Think fast](sdk/guide/tutorials/08-think-fast.md): a line from your robot's chat model.
9. [Think slow](sdk/guide/tutorials/09-think-slow.md): a task for your robot's agent, followed to its answer.
10. [What your robot senses](sdk/guide/tutorials/10-senses.md) (needs PhysicalAI SDK rc6): speak when the air turns stuffy.

### Part 4: Build full programs

Complete programs in [examples/](sdk/examples/), simple to advanced.

1. [Hello nod](sdk/examples/hello-nod/README.md): back at your desk, a small nod and a warm glow.
2. [A curious look](sdk/examples/new_gesture.py): a gesture of your own.
3. [Clap twice for light](sdk/examples/clap-light/README.md): two claps switch the light, in your colour.
4. [See you](sdk/examples/see-you/README.md) (think fast): you leave after a long sitting; it turns your way with one warm line.
5. [Light that listens](sdk/examples/sound_light.py): the room's loudness gently brightens the light.
6. [Stretch reminder](sdk/examples/sitting_nudge.py): one nudge after a long sitting.
7. [Look this way](sdk/examples/turn_to_face.py): it turns toward your face.
8. [Replay a minute](sdk/examples/record_replay.py): record a minute of topics, play it back.
9. [A little dance](sdk/examples/little-dance/README.md): music plays, it sways in time, then listens.
10. [Plan my evening](sdk/examples/plan-evening/README.md) (think slow): its agent plans your evening; you watch it think, then hear it.
11. [Focus buddy](sdk/examples/focus-buddy/README.md) (runs on the lamp all day): a quiet pomodoro of stretch, break and pride.

**Looking for an idea?** [20 things to build](sdk/guide/ideas.md), from a no-code Magic 8-ball to two lamps that call each other.

### Deploy on your robot

Run it on the robot, no laptop needed.

1. **A Physical Skill:** `pai skill push pep-talk` ([Part 2](#part-2-physical-skills)).
2. **A program:** `pai deploy hello.py`. Then `pai logs hello` and `pai stop hello` ([guide](sdk/guide/cli.md#deploy--put-a-program-on-the-lamp)).
3. **No hardware:** the same on `pai sim` (programs only).

https://github.com/user-attachments/assets/08a8f109-a165-4604-be5f-39e5ec9e8d11

**More:** [Concepts](sdk/guide/concepts.md) · [The Python library](sdk/python/README.md) · [The `pai` command](sdk/guide/cli.md) · [For coding agents](sdk/AGENTS.md) · [Topics and services](sdk/reference/) · [On the robot](os/docs/bus.md#services-and-actions) · [JavaScript SDK](sdk/js/README.md) · [Wire protocol](sdk/reference/wire.md) · [Repository layout](os/README.md#repository-layout) · [Build and test](os/README.md#build-and-test)
