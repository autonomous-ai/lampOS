https://github.com/user-attachments/assets/c3d3083c-ef1f-4012-be53-89b2b9959f87

# PhysicalAI: Where Agents Meet Robots

PhysicalAI is an open-source OS that joins AI agents and robots. Agents have a mind but no body. Robots have a body but no mind. With PhysicalAI, Claude Code, Codex, OpenClaw or Hermes gets eyes, ears, a voice and joints it can move, and any robot gets a mind that sees, hears, talks and gets things done.

People are starting to call this agentic robotics. PhysicalAI makes it simple, and every part is open for you to change.

<p><b>Works with these agents</b> · <a href="agents/_template">Bring your own agent</a></p>
<p>
  <a href="https://claude.com/claude-code"><img src="sdk/media/cards/agent-claude-code.webp" alt="Claude Code" width="24%"></a>
  <a href="https://github.com/openai/codex"><img src="sdk/media/cards/agent-codex.webp" alt="Codex" width="24%"></a>
  <a href="https://github.com/openclaw/openclaw"><img src="sdk/media/cards/agent-openclaw.webp" alt="OpenClaw" width="24%"></a>
  <a href="https://nousresearch.com"><img src="sdk/media/cards/agent-hermes.webp" alt="Hermes" width="24%"></a>
</p>

<p><b>Works with these robots</b> · <a href="robots/_template">Bring your own robot</a></p>
<p>
  <a href="robots/lamp"><img src="sdk/media/cards/robot-lamp.webp" alt="Lamp, a white desk lamp on a jointed arm" width="24%"></a>
  <a href="https://autonomous.ai/intern"><img src="sdk/media/cards/robot-intern.webp" alt="Intern, a black pyramid with a glowing tip" width="24%"></a>
  <a href="robots/reachy-mini"><img src="sdk/media/cards/robot-reachy-mini.webp" alt="Reachy Mini, a small white robot with two antennas" width="24%"></a>
  <a href="robots/unitree-go2w"><img src="sdk/media/cards/robot-go2-w.webp" alt="Unitree Go2-W, a four-legged robot on wheels" width="24%"></a>
</p>

<a id="1-set-up"></a>

## Install

```sh
curl -LsSf https://raw.githubusercontent.com/autonomous-ai/physical-ai/main/sdk/start.sh | sh
```

One command on a Mac or Linux. It installs the `pai` command with everything it needs: no Python to set up, no sudo.

## Try it

No robot needed. Start the simulated one that comes with the kit:

```sh
pai sim
```

In a second terminal, make it speak and nod:

```sh
export ROBOT=localhost
pai say "Hello, world"
pai hello
```

Run `pai mirror` to watch it in your browser.

<details>
<summary><b>The same in Python</b></summary>

```sh
pip install physical-ai-sdk
```

Python 3.10 or newer. Use a fresh virtual environment: another package also installs a module named `pai`. [More ways to install](sdk/guide/python-setup.md).

```python
import pai

robot = pai.connect("localhost")
robot.say("Hello, world")
robot.gesture("nod")
```

</details>

<details>
<summary><b>The same in JavaScript</b></summary>

```sh
npm install @autonomous-ai/physical-ai@0.1.113-rc.3
```

```js
import * as pai from "@autonomous-ai/physical-ai";

const robot = await pai.connect("localhost");
await robot.call("voice/say", { text: "Hello, world" });
await robot.call("body/mood", { gesture: "nod" });
robot.close();
```

</details>

Your robot has two minds: a quick one that answers in about a second, and an agent for longer work.

```sh
pai fast "Say good morning in five words"
pai slow "Plan my evening"
```

The simulator gives stand-in answers. A real robot answers with its own chat model and its agent.

## Connect your robot

Put your computer and the robot on the same network and turn on the SDK bridge. On the desk lamp, open the lamp in its app and choose **</> → Connect SDK**.

```sh
pai robots                     # robots nearby: name, kind, address
export ROBOT=lamp-1a2b.local   # yours
pai doctor                     # checks the way to it, and says how to fix what fails
```

Not found on a Mac? Allow your terminal in System Settings > Privacy & Security > Local Network, then reopen it.

For camera, microphone and Physical Skills without hardware, use the [full virtual lamp](os/crates/sim/README.md#without-a-build-or-docker). Every command is in [the `pai` guide](sdk/guide/cli.md).

## Key concepts

**Programs** are the apps that run on the robot. Each has one job: `pai-eyes` sees, `pai-voice` listens and speaks, `pai-body` moves, `pai-skills` runs skills. Your own programs run beside them.

**Programs talk in three ways:** topics, services and actions.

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

| Use | When | Does the sender wait? |
|---|---|---|
| A **topic** | Share a change or the latest state | No |
| A **service** | Ask one program for a short answer | Yes, up to a time limit |
| An **action** | Start longer work such as speaking or running a task | Only for acceptance. Progress and the result follow separately |

[More about topics, services and actions](os/docs/bus.md#services-and-actions).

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

- Use Python or talk to the bridge directly over [WebSocket with JSON](sdk/reference/wire.md).
- Play moves and gestures, or borrow the light ring and give it back.
- Ask the robot’s chat model for a quick reply in character.
- Give longer tasks to the robot’s agent (OpenClaw or Hermes). By voice, you can also use Claude Code, Codex or OpenCode.

The motion lesson uses the lamp’s five joints. On a robot without an arm or a matching
`body/mood` service, skip the move. On a robot without a ring, skip light commands.
A missing service returns an error, and publishing a topic alone does not confirm a physical change.

The lessons below use the desk lamp as the worked example. You can follow every one on the simulator.

## Part 1: CLI

No code: the `pai` command, about 5 minutes a step.

1. [At a glance](sdk/guide/tutorials/cli/01-at-a-glance.md): find your robot, see what it has.
2. [Topics](sdk/guide/tutorials/cli/02-topics.md): read what the robot senses, live.
3. [Services](sdk/guide/tutorials/cli/03-services.md): make it speak and nod.
4. [Your topic](sdk/guide/tutorials/cli/04-your-topic.md): publish your own messages.
5. [Move and light](sdk/guide/tutorials/cli/05-move-and-light.md): a move of your own, the ring's light.
6. [Think fast](sdk/guide/tutorials/cli/06-think-fast.md): a quick line from your robot's chat model.
7. [Think slow](sdk/guide/tutorials/cli/07-think-slow.md): a task for your robot's agent, and the available models.
8. [Mirror](sdk/guide/tutorials/cli/08-mirror.md): watch the simulated lamp in your browser.

## Part 2: Physical Skills

Most agents' skills are digital. Your robot's Physical Skills move, light up and speak in the room:
two small files, no code. Try them on the full virtual lamp first.

1. [Physical Skills on your robot](sdk/guide/tutorials/skills/01-on-your-lamp.md): list them, run one, remove one.
2. [Your first Physical Skill](sdk/guide/tutorials/skills/02-first-skill.md): a pep talk with a nod and a warm light, when you ask.
3. [Proactive Skills](sdk/guide/tutorials/skills/03-proactive-skills.md): they start themselves when the robot notices something, like you arriving.
4. [Celebrate](sdk/guide/tutorials/skills/04-celebrate.md): say "I did it!" and it cheers, with a happy move and a bright light.
5. [Goodnight](sdk/guide/tutorials/skills/05-goodnight.md) (proactive): you leave late at night; it dims and rests.
6. [Plan my evening](sdk/guide/tutorials/skills/06-plan-my-evening.md) (think slow): its agent plans your evening while the light breathes.

## Part 3: Code your robot

Each step does in Python what its Part 1 twin did. [Other languages](sdk/reference/wire.md) talk to the bridge directly.

1. [Connect](sdk/guide/tutorials/01-connect.md): your first program.
2. [Topics](sdk/guide/tutorials/02-topics.md): listen to the joints, read a kept value.
3. [Services](sdk/guide/tutorials/03-services.md): say one word, request one nod.
4. [Publish](sdk/guide/tutorials/04-publish.md): your own topic, read back.
5. [A reflex](sdk/guide/tutorials/05-reflex.md): a nod when someone sits down.
6. [A move](sdk/guide/tutorials/06-move.md): three poses, in degrees from standing.
7. [Camera and microphone](sdk/guide/tutorials/07-camera-and-mic.md): frames and sound, without recording.
8. [Think fast](sdk/guide/tutorials/08-think-fast.md): a line from your robot's chat model.
9. [Think slow](sdk/guide/tutorials/09-think-slow.md): a task for your robot's agent, followed to its answer.

## Part 4: Build full programs

Complete programs, simple to advanced, in [showcase/](sdk/examples/showcase/) and [examples/](sdk/examples/).
Stand the lamp at 100% in the app first. 5, 7 and 9 use lamp hardware; on `pai sim`,
[play the room yourself](sdk/guide/concepts.md#real-lamp-and-simulated-lamp-pai-sim).

1. [Hello nod](sdk/examples/showcase/hello-nod/README.md): back at your desk, a small nod and a warm glow.
2. [A curious look](sdk/examples/new_gesture.py): a gesture of your own.
3. [Clap twice for light](sdk/examples/showcase/clap-light/README.md): two claps switch the light, in your colour.
4. [See you](sdk/examples/showcase/see-you/README.md) (think fast): you leave after a long sitting; it turns your way with one warm line.
5. [Light that listens](sdk/examples/sound_light.py): the room's loudness gently brightens the light.
6. [Stretch reminder](sdk/examples/sitting_nudge.py): one nudge after a long sitting.
7. [Look this way](sdk/examples/turn_to_face.py): it turns toward your face.
8. [Replay a minute](sdk/examples/record_replay.py): record a minute of topics, play it back.
9. [A little dance](sdk/examples/showcase/little-dance/README.md): music plays, it sways in time, then listens.
10. [Plan my evening](sdk/examples/showcase/plan-evening/README.md) (think slow): its agent plans your evening; you watch it think, then hear it.
11. [Focus buddy](sdk/examples/showcase/focus-buddy/README.md) (runs on the lamp all day): a quiet pomodoro of stretch, break and pride.

**Looking for an idea?** [20 things to build](sdk/guide/ideas.md), from a no-code Magic 8-ball to two lamps that call each other.

## Deploy on your robot

It runs on the lamp, no laptop needed.

1. **A Physical Skill:** `pai skill push pep-talk` ([Part 2](#part-2-physical-skills)).
2. **A program:** save [heartbeat.py](sdk/guide/cli.md#deploy--put-a-program-on-the-lamp), then
   `pai deploy heartbeat.py`. Read it with `pai logs heartbeat`; stop it with `pai stop heartbeat`.
3. **No hardware:** `pai deploy` to `pai sim` the same way (programs only).

https://github.com/user-attachments/assets/08a8f109-a165-4604-be5f-39e5ec9e8d11

**More:** [Concepts](sdk/guide/concepts.md) · [The Python library](sdk/python/README.md) · [The `pai` command](sdk/guide/cli.md) · [For coding agents](sdk/AGENTS.md) · [Topics and services](sdk/reference/) · [On the robot](os/docs/bus.md#services-and-actions) · [Any language](sdk/reference/wire.md) · [Repository layout](os/README.md#repository-layout) · [Build and test](os/README.md#build-and-test)
