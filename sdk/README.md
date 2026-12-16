# Build for your robot

## Build a physical skill (no coding required)

Most agents' skills are digital. Your robot's Physical Skills move, light up and speak in the room:
two small files, no code. [Install the Python kit](#1-set-up), then start the
[full virtual lamp](../os/crates/sim/README.md#without-a-build-or-docker) on Apple silicon
or x86-64 Linux. The smaller `pai sim` cannot run Physical Skills.

1. [Physical Skills on your robot](guide/tutorials/skills/01-on-your-lamp.md): list them, run one, remove one.
2. [Your first Physical Skill](guide/tutorials/skills/02-first-skill.md): a pep talk with a nod and a warm light, when you ask.
3. [Proactive Skills](guide/tutorials/skills/03-proactive-skills.md): they start themselves when the robot notices something, like you arriving.
4. [Celebrate](guide/tutorials/skills/04-celebrate.md): say "I did it!" and it cheers, with a happy move and a bright light.
5. [Goodnight](guide/tutorials/skills/05-goodnight.md) (proactive): a late departure triggers a minute of warm light and a rest request.
6. [Plan my evening](guide/tutorials/skills/06-plan-my-evening.md) (think slow): its agent plans your evening while the light breathes.

## Build with the PhysicalAI SDK

Use `pai` to discover your robot, read its sensors and call its services.
The desk lamp is the worked example. You can also follow along with the simulator.

<a id="1-set-up"></a>

### Set up (5 minutes)

On minimal Linux systems, install `curl` and `ca-certificates` first.

**Install the kit** in a new Python 3.10+ virtual environment.
Another Python package also installs a module named `pai`, so use separate environments.

```sh
command -v uv >/dev/null || curl -LsSf https://astral.sh/uv/install.sh | sh
. "$HOME/.local/bin/env" 2>/dev/null || true
uv venv --seed --python 3.12 .venv && . .venv/bin/activate
pip install physical-ai-sdk==0.1.113rc2
```

This installs release candidate 2 from PyPI. To test an unreleased checkout, use `pip install ./sdk/python` from the repository root.

Other ways to get Python 3.10+: [Python setup](guide/python-setup.md).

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
[full virtual lamp](../os/crates/sim/README.md#without-a-build-or-docker) on Apple silicon
or x86-64 Linux. Use `export ROBOT=127.0.0.1:8765` in each client terminal.

### How your robot works

[See the diagrams for topics, services and actions, and how to build for your robot](../os/docs/bus.md#services-and-actions).

- Use Python or talk to the bridge directly over [WebSocket with JSON](reference/wire.md).
- Play moves and gestures, or borrow the light ring and give it back.
- Ask the robot’s chat model for a quick reply in character.
- Give longer tasks to the robot’s agent (OpenClaw or Hermes). By voice, you can also use Claude Code, Codex or OpenCode.

The motion lesson uses the lamp’s five joints. On a robot without an arm or a matching
`body/mood` service, skip the move. On a robot without a ring, skip light commands.
A missing service returns an error, and publishing a topic alone does not confirm a physical change.

### Part 1: CLI

No code: the `pai` command, about 5 minutes a step.

1. [At a glance](guide/tutorials/cli/01-at-a-glance.md): find your robot, see what it has.
2. [Topics](guide/tutorials/cli/02-topics.md): read what the robot senses, live.
3. [Services](guide/tutorials/cli/03-services.md): make it speak and nod.
4. [Your topic](guide/tutorials/cli/04-your-topic.md): publish your own messages.
5. [Move and light](guide/tutorials/cli/05-move-and-light.md): a move of your own, the ring's light.
6. [Think fast](guide/tutorials/cli/06-think-fast.md): a quick line from your robot's chat model.
7. [Think slow](guide/tutorials/cli/07-think-slow.md): a task for your robot's agent, and the available models.
8. [Mirror](guide/tutorials/cli/08-mirror.md): watch the simulated lamp in your browser.

### Part 2: Code your robot

Each step does in Python what its Part 1 twin did. [Other languages](reference/wire.md) talk to the bridge directly.

1. [Connect](guide/tutorials/01-connect.md): your first program.
2. [Topics](guide/tutorials/02-topics.md): listen to the joints, read a kept value.
3. [Services](guide/tutorials/03-services.md): say one word, request one nod.
4. [Publish](guide/tutorials/04-publish.md): your own topic, read back.
5. [A reflex](guide/tutorials/05-reflex.md): a nod when someone sits down.
6. [A move](guide/tutorials/06-move.md): three poses, in degrees from standing.
7. [Camera and microphone](guide/tutorials/07-camera-and-mic.md): frames and sound, without recording.
8. [Think fast](guide/tutorials/08-think-fast.md): a line from your robot's chat model.
9. [Think slow](guide/tutorials/09-think-slow.md): a task for your robot's agent, followed to its answer.

### Part 3: Build full programs

Complete programs, simple to advanced, in [showcase/](examples/showcase/) and [examples/](examples/).
Stand the lamp at 100% in the app first. 5, 7 and 9 use lamp hardware; on `pai sim`,
[play the room yourself](guide/concepts.md#real-lamp-and-simulated-lamp-pai-sim).

1. [Hello nod](examples/showcase/hello-nod/README.md): back at your desk, a small nod and a warm glow.
2. [A curious look](examples/new_gesture.py): a gesture of your own.
3. [Clap twice for light](examples/showcase/clap-light/README.md): two claps switch the light, in your colour.
4. [See you](examples/showcase/see-you/README.md) (think fast): you leave after a long sitting; it turns your way with one warm line.
5. [Light that listens](examples/sound_light.py): the room's loudness gently brightens the light.
6. [Stretch reminder](examples/sitting_nudge.py): one nudge after a long sitting.
7. [Look this way](examples/turn_to_face.py): it turns toward your face.
8. [Replay a minute](examples/record_replay.py): record a minute of topics, play it back.
9. [A little dance](examples/showcase/little-dance/README.md): music plays, it sways in time, then listens.
10. [Plan my evening](examples/showcase/plan-evening/README.md) (think slow): its agent plans your evening; you watch it think, then hear it.
11. [Focus buddy](examples/showcase/focus-buddy/README.md) (runs on the lamp all day): a quiet pomodoro of stretch, break and pride.

**Looking for an idea?** [20 things to build](guide/ideas.md), from a no-code Magic 8-ball to two lamps that call each other.

### Part 4: Deploy on your robot

It runs on the lamp, no laptop needed.

1. **A Physical Skill:** `pai skill push pep-talk` ([Build a physical skill](#build-a-physical-skill-no-coding-required)).
2. **A program:** save [heartbeat.py](guide/cli.md#deploy--put-a-program-on-the-lamp), then
   `pai deploy heartbeat.py`. Read it with `pai logs heartbeat`; stop it with `pai stop heartbeat`.
3. **No hardware:** `pai deploy` to `pai sim` the same way (programs only).

### Concepts

[How a lamp program fits together](guide/concepts.md) covers the body, senses and brains. [Choose a topic, service or action](#how-your-robot-works).

### Reference

- [The Python library](python/README.md): every call.
- [The `pai` command](guide/cli.md): every command.
- [For coding agents](AGENTS.md): one page for an AI coding agent.
- [Bridge topics and services](reference/) and [on-lamp topics, services and actions](../os/docs/bus.md#services-and-actions).
- [Any language](reference/wire.md): the bridge's wire, with a whole program in Node.
