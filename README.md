https://github.com/user-attachments/assets/c3d3083c-ef1f-4012-be53-89b2b9959f87

# PhysicalAI: The "Android" for physical AI agents

**PhysicalAI is an open-source OS that joins AI agents and robots.** Agents have a mind but no body. Robots have a body but no mind. PhysicalAI gives each what the other has.

- **You have an agent.** Give Claude Code, Codex, OpenClaw or Hermes a body: eyes, ears, a voice, and joints it can move.
- **You have a robot.** Give it a mind: it sees, hears, talks and gets things done, powered by the agent you choose.

People are starting to call this agentic robotics. PhysicalAI makes it simple, and every part is open for you to change.

<p><b>Works with these agents</b></p>
<table>
  <tr>
    <td align="center"><a href="https://claude.com/claude-code"><img src="https://github.com/anthropics.png?size=96" alt="Anthropic's mark" height="48"><br><b>Claude Code</b></a></td>
    <td align="center"><a href="https://github.com/openai/codex"><img src="https://github.com/openai.png?size=96" alt="OpenAI's mark" height="48"><br><b>Codex</b></a></td>
    <td align="center"><a href="https://github.com/openclaw/openclaw"><img src="https://github.com/openclaw.png?size=96" alt="OpenClaw's mark" height="48"><br><b>OpenClaw</b></a></td>
    <td align="center"><a href="https://nousresearch.com"><img src="https://github.com/NousResearch.png?size=96" alt="Nous Research's mark" height="48"><br><b>Hermes</b></a></td>
  </tr>
</table>

<p><b>Works with these robots</b> · <a href="robots/_template">Bring your own robot</a></p>
<table>
  <tr>
    <td align="center"><a href="robots/lamp"><img src="robots/lamp/images/lamp-white.webp" alt="Lamp, a white desk lamp on a jointed arm" height="160"><br><b>Lamp</b></a></td>
    <td align="center"><a href="https://autonomous.ai/intern"><img src="sdk/media/intern.webp" alt="Intern, a black pyramid with a glowing tip" height="160"><br><b>Intern</b></a></td>
    <td align="center"><a href="robots/reachy-mini"><img src="robots/reachy-mini/images/reachy-mini.webp" alt="Reachy Mini, a small white robot with two antennas" height="160"><br><b>Reachy Mini</b></a></td>
    <td align="center"><a href="robots/unitree-go2w"><img src="robots/unitree-go2w/images/go2-w-tile.webp" alt="Unitree Go2-W, a four-legged robot on wheels" height="160"><br><b>Unitree Go2-W</b></a></td>
  </tr>
</table>

## Install

```sh
pip install physical-ai-sdk
```

Python 3.10 or newer, in a fresh virtual environment. [Step by step](#1-set-up).

## Try your first program

No robot needed. Start the simulated one that comes with the kit:

```sh
pai sim
```

In a second terminal:

```python
$ python
>>> import pai
>>> robot = pai.connect("localhost")
>>> robot.say("Hello, world")
{'outcome': 'spoken'}
>>> robot.gesture("nod")
{'name': 'nod', 'state': 'over'}
```

Run `pai mirror` to watch it nod in your browser. On a real robot, connect by its name instead: `pai.connect("lamp-1a2b.local")`.

## Give your agent a body

One line gives Claude Code the same robot as tools:

```sh
claude mcp add robot -- "$(command -v pai)" mcp --robot localhost --allow-actions
```

Then ask it: *"Say hello and nod."* Codex, Cursor and other agents take the same server: see [`pai mcp`](sdk/guide/cli.md#mcp--your-robot-as-tools-for-an-agent-0158).

## Build for your robot

Use `pai` to discover your robot, read its sensors and call its services.
The desk lamp is the worked example. You can also follow along with the simulator.

<a id="1-set-up"></a>

## Set up (5 minutes)

**Install the kit** in a new Python 3.10+ virtual environment.
Another Python package also installs a module named `pai`, so use separate environments.

```sh
command -v uv >/dev/null || curl -LsSf https://astral.sh/uv/install.sh | sh
. "$HOME/.local/bin/env" 2>/dev/null || true
uv venv --seed --python 3.12 .venv && . .venv/bin/activate
pip install physical-ai-sdk==0.1.113rc3
```

This installs release candidate 3 from PyPI. To test an unreleased checkout, use `pip install ./sdk/python` from the repository root.

Other ways to get Python 3.10+: [Python setup](sdk/guide/python-setup.md).

**Connect a robot.** Put the computer and robot on the same network and enable the SDK bridge.
On the desk lamp, open the lamp in its app and choose **</> → Connect SDK**.
Run `pai robots` to see names, kinds and addresses. Older bridges may show `unknown`.

Use your robot’s address in place of the example below. Both the CLI and Python read `ROBOT`.

<!-- checked: read-only -->
```sh
export ROBOT=lamp-1a2b.local
pai find
```

It prints:

```text
lamp-1a2b.local  192.168.1.42
```

For one command, use `pai --robot NAME doctor`. To save a CLI default, run `pai use NAME`.
The explicit target wins over `ROBOT`, which wins over the saved choice. Clear it with `pai use --clear`.
Use `pai ls --services` and `pai ls --topics` to see what your robot offers.

Not found on a Mac? Allow your terminal in System Settings > Privacy & Security > Local Network,
then reopen it.

**No hardware?** Run `pai sim` in a second terminal with the same environment active.
Copy the printed `export ROBOT=…` line into the first terminal, then run `pai doctor`.
Keep the simulator running. Open `pai mirror` to see the simulated lamp in 3D.
`pai robots` lists network devices. A local simulator uses the address it prints.
`pai find` omits the port when it is the default, 8765.

**Choose a simulator for the lesson.** The Python kit’s `pai sim` runs locally and uses
sample data. You can publish events from another terminal. For browser camera and microphone
input, room controls such as **They leave**, or running Physical Skills, use the
[full virtual lamp](os/crates/sim/README.md#without-a-build-or-docker) on Apple silicon
or x86-64 Linux. Use its printed `export ROBOT=…` line in each terminal.

## How your robot works

```text
  TOPICS    One program shares news with anyone listening. Nobody waits.

     lamp-eyes ──▶ room/presence ──┬──▶ a skill
                                   └──▶ your program

  SERVICES  One program asks and waits for one answer.

     lamp-voice ──── schedule/call  "status" ──▶ lamp-schedule
     lamp-voice ◀─── 1 item ──────────────────── lamp-schedule

  ACTIONS   Start work, follow it and get one result. You can ask it to stop.

     lamp-skills ─── voice/say  "Hi there" ────▶ lamp-voice
     lamp-skills ◀── accepted, with a goal ID ── lamp-voice
     lamp-skills ◀── feedback (begun) ────────── lamp-voice
     lamp-skills ◀── result (spoken) ─────────── lamp-voice
```

| Use | When | Does the sender wait? |
|---|---|---|
| A **topic** | Share a change or the latest state | No |
| A **service** | Ask one program for a short answer | Yes, up to a time limit |
| An **action** | Start longer work such as speaking or running a task | Only for acceptance. Progress and the result follow separately |

### How you build for it

```text
  YOUR LAPTOP                                 YOUR ROBOT
 ┌────────────────────────────┐    Wi-Fi     ┌────────────────────────────┐
 │  your program  (Python)    │              │           ┌─▶ lamp-eyes    │
 │  pai           (terminal)  │◀────────────▶│  bridge ──┼─▶ lamp-voice   │
 │  Mirror        (browser)   │              │           └─▶ lamp-body …  │
 └────────────────────────────┘              └────────────────────────────┘
               │                                            ▲
               └─────────────── pai deploy ─────────────────┘
                     your program then runs on the robot, no laptop needed
```
[More about topics, services and actions](os/docs/bus.md#services-and-actions).

- Use Python or talk to the bridge directly over [WebSocket with JSON](sdk/reference/wire.md).
- Play moves and gestures, or borrow the light ring and give it back.
- Ask the robot’s chat model for a quick reply in character.
- Give longer tasks to the robot’s agent (OpenClaw or Hermes). By voice, you can also use Claude Code, Codex or OpenCode.

The motion lesson uses the lamp’s five joints. On a robot without an arm or a matching
`body/mood` service, skip the move. On a robot without a ring, skip light commands.
A missing service returns an error, and publishing a topic alone does not confirm a physical change.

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
