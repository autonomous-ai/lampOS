![The lamp, moving and lighting up](lampOS/dev/media/banner.gif)

# lampOS

lampOS is an operating system for robots with a living character. Its first
robot is a desk lamp that turns toward your voice and pauses to listen when
you interrupt. Reachy Mini and Unitree Go2-W are next.

[Try the lamp SDK](#set-up-5-minutes) · [Explore the repository](#repository-layout) · [Build and test](#build-and-test)

## Build for your lamp

Make your lamp sense, move, light up, talk and think, with or without code.

<a id="1-set-up"></a>

## Set up (5 minutes)

**One command** (Mac or Linux): turn on **Connect SDK** (step 2), then run this with your lamp's
name from its label in place of `lamp-1a2b`. Your lamp nods; paste the lines it prints.

```sh
curl -LsSf https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/dev/start.sh | sh -s -- lamp-1a2b
```

A lamp put to sleep won't nod: tap its head first.

**Or step by step.**

**1. Install.** [uv](https://docs.astral.sh/uv/) fetches the Python it needs: no Python or brew first.

```sh
command -v uv >/dev/null || curl -LsSf https://astral.sh/uv/install.sh | sh
. "$HOME/.local/bin/env" 2>/dev/null || true
uv venv --seed --python 3.12 .venv && . .venv/bin/activate
uv pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.106/lampos_kit-0.1.106-py3-none-any.whl
```

Other ways to get Python 3.10+: [Python setup](lampOS/dev/python-setup.md).

**2. Have a lamp?** In the app, open your lamp → `</>` → **Connect SDK**, then find it by the name on its label:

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

**3. No lamp?** In a second terminal, run:

```sh
curl -fsSL https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/tools/native-sim.sh | bash
```

It starts a simulated lamp on your computer. Then paste the `export LAMP=…` line it prints into your
first terminal. `lm mirror` shows it in 3D. Port taken? End with `| bash -s -- --kit=PORT`.

Or own one from our website, [autonomous.ai/lamp](https://www.autonomous.ai/lamp), and go back to step 2.

**For the simulated lamp, to hear and talk, get a key** at https://www.autonomous.ai/api-keys/lamp-hackathon: your
email, the link it sends you, **Get my key**. Copy it; it shows once. Put it in a `.env` file in the folder you
run step 3 from (the virtual lamp of kit 0.1.99 and newer; a real lamp needs no `.env`):

```text
LAMP_RELAY_KEY=your-key
```

Never commit `.env` or share the key. Your daily limit, when it resets and when your key ends are on the
usage page: https://www.autonomous.ai/api-keys/usage. Lost the key? Register again with the same email; the
old one stops in a minute.

## How your lamp works

Your lamp is a set of programs: `lamp-eyes` sees, `lamp-ears` hears, `lamp-voice` talks,
`lamp-body` moves, `lamp-tasks` thinks. Yours is one more. They talk through **topics** (one program
tells, any listens) and **services** (one asks, another answers), from your laptop over Wi-Fi.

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
two small files, no code. Runs on either lamp.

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

## Concepts

[How a lamp program fits together](lampOS/dev/concepts.md): body, senses, brains, topics and services.

## Reference

- [The Python library](lampOS/dev/python/README.md): every call.
- [The `lm` command](lampOS/dev/cli.md): every command.
- [For coding agents](lampOS/dev/AGENTS.md): one page for an AI coding agent.
- [Topics and services](lampOS/dev/reference/): every one, with its fields and an example.
- [Any language](lampOS/dev/reference/wire.md): the bridge's wire, with a whole program in Node.

## Repository layout

| Path | What lives here |
| --- | --- |
| [`lampOS/`](lampOS/) | The Rust workspace, runtime services, skills, [developer guide](lampOS/dev/README.md) and deployment files. |
| [`robots/`](robots/) | Hardware files and instructions for each robot. |
| [`goals/`](goals/Goals.md) | Product goals and the measurements used to track them. |
| [`scripts/imager/`](scripts/imager/) | The Orange Pi image builder. See the [installation guide](lampOS/docs/install.md). |

The planned robot format requires two files per robot.

- `robots/<id>/robot.toml` lists the parts, devices and limits that programs use.
- `robots/<id>/ROBOT.md` tells the brain who the robot is and how it behaves.
  It points to `robot.toml` for hardware details.

Read the [architecture](lampOS/docs/architecture.md) to follow a signal from
sensing to action. The [brain guide](lampOS/docs/brain.md) explains how the
robot makes decisions. The [joining guide](lampOS/docs/joining.md) covers
the team’s review and release process.

## Build and test

Install Rust with rustup. For native builds on Debian or Ubuntu, install
`build-essential`, `pkg-config`, `clang`, `libclang-dev` and `libasound2-dev`.
From the repository root, enter the workspace so rustup uses its
[pinned toolchain](lampOS/rust-toolchain.toml).

```sh
cd lampOS
cargo build --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

For a smaller first check, run `cargo test --locked -p lamp-body --lib` from
`lampOS/`. macOS can run the portable tests. Linux ARM64 and real hardware
are needed to verify device behavior.
