![The lamp, moving and lighting up](lampOS/dev/media/banner.gif)

# Build for your lamp

**In 30 seconds:** your lamp is a small robot on your Wi-Fi. From your computer, see what it senses
and make it move, light up, talk and think.

- **No code:** type `lm` commands ([Part 1](#part-1-cli)), or write a Physical Skill, two small text
  files that run on the lamp ([Part 2](#part-2-physical-skills)).
- **Code:** Python ([Part 3](#part-3-code-your-lamp)), then whole programs ([Part 4](#part-4-build-full-programs)).
- **ROS 2:** its topics and services in ROS, with `lm ros2`, from a clone for now ([ROS 2](lampOS/dev/ros2/README.md)).

<a id="1-set-up"></a>

## Set up (5 minutes)

**Cloning this repository?** Use these two lines, not a plain `git clone`: about 60 MB, not 760.

```sh
git clone --depth 1 --filter=blob:none --sparse -b lamp-voice https://github.com/autonomous-ai/lampOS
cd lampOS && git sparse-checkout set lampOS/dev lampOS/sdk lampOS/docs/vi
```

These pages' `lampOS/…` paths start in the folder you are then in (from above it they read
`lampOS/lampOS/…`). This page is the guide; `lampOS/README.md` is about what runs on the lamp.

> **No lamp?** Three steps:
> 1. Run the one command below without the lamp's name (end it at `| sh`). It installs the kit, says
>    no lamp answered, and prints an `export PATH=…` line: paste it. With kit 0.1.87, if it finds
>    exactly one lamp with Connect SDK on, that lamp nods, even if it is not yours (from 0.1.90 it is
>    only named). If it finds several, it lists them and moves none.
> 2. In a second terminal, run `export PATH="$HOME/.local/bin:$PATH"; lm sim`. (This is the one way
>    these pages use; it works with every kit.)
> 3. Paste the `export LAMP=…` line it prints into the first terminal. Step 1 may have printed an
>    `export … LAMP=…` of its own, naming a lamp it found: for the simulated one use `lm sim`'s line,
>    and check with `echo $LAMP`.
>
> To watch it, run `lm mirror` in the first terminal: its page opens in your browser. Is `lm sim` on
> another computer you reach over `ssh`? From yours, run
> `ssh -L 8765:127.0.0.1:8765 you@that-computer` and open <http://127.0.0.1:8765/>. The last number
> is the port `lm sim` printed (not always 8765); the first is any free port on your computer, and
> the one you open. (With `ControlMaster`, the forward stays in the shared connection:
> `ssh -O cancel -L 8765:127.0.0.1:8765 you@that-computer` closes it.)
>
> **All over `ssh`, or no second terminal?** In a [clone](#cloning-this-repository):
>
> ```sh
> sh lampOS/dev/start.sh                                      # no lamp name needed
> export PATH="$HOME/.local/bin:$PATH"; lm sim --background  # prints an export LAMP=… line
> export LAMP=127.0.0.1:8765                                  # that line
> ```
>
> The simulated lamp stays up after you log out; `lm sim stop` ends it.
>
> Parts 1 and 3 work on it (not Part 3's step 7); Part 2 needs a lamp.

In the app, open your lamp → `</>` → **Connect SDK**. Then run this (Mac or Linux), with the name on
your lamp's label in place of `lamp-1a2b`:

```sh
curl -LsSf https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/dev/start.sh | sh -s -- lamp-1a2b
```

No `curl`? With `wget`, put `wget -qO-` in place of `curl -LsSf`; with neither, `sudo apt install curl`.

**JavaScript or TypeScript?** After it, [set up the JS library](lampOS/dev/js/README.md#set-up): Node 22
and one `npm install`.

**Which kit you get:** that command, and the `pip` line further down, install the last published
kit; these pages can also describe work newer than it. [Versions](lampOS/dev/CHANGELOG.md) says which kit first
has what.

Or from a clone (the two lines above), which installs the clone's kit, not the last release:

```sh
sh lampOS/dev/start.sh lamp-1a2b
```

Your lamp nods once (asleep, it won't: tap its head first). It prints a line like this.
**Paste it**, so `lm` works in this terminal:

```text
  export PATH="/home/you/.local/bin:$PATH" LAMP=lamp-1a2b.local
```

For Python (Parts 3 and 4), also run this, and `python` has `import lamp`:

```sh
. "$(uv tool dir)/lampos-kit/bin/activate"
```

**Every new terminal** starts without these (`lm` or `uv`: "command not found"), the one for `lm sim`
and a script's or `ssh computer 'command'`'s shell too. Run, with your lamp's name, or `lm sim`'s
address:

```sh
export PATH="$HOME/.local/bin:$PATH" LAMP=lamp-1a2b.local
. "$(uv tool dir)/lampos-kit/bin/activate"   # Python only
```

Then `uv pip install pandas` adds a package; for notebooks, `uv pip install jupyterlab` and run
`jupyter lab`. (Running the one command again clears what you added.) These stay on your computer: a
program you `lm deploy` can't use them ([packages and models](lampOS/dev/models.md#packages-in-a-deployed-program)).
Running a model of your own? [Your model drives the lamp](lampOS/dev/models.md).

<details>
<summary>What the lamp senses, in a pandas table</summary>

Ten seconds of who is there. Any topic works the same way; `lm info <topic>` names its fields. The
lamp says it about once a second even when nothing changes, so rows alike are expected (on `lm sim`,
all of them, until you publish something else).

```python
import lamp
import pandas as pd

lamp.connect()  # the lamp in LAMP
rows = []
with lamp.listen("room/presence") as messages:
    for message in messages:
        rows.append(message)
        if len(rows) == 10:
            break
print(pd.DataFrame(rows))
```
</details>

**An AI agent?** In Claude Code (or any MCP client), then ask it to make your lamp say hello and nod:

```sh
claude mcp add lamp -- lm mcp --lamp "$LAMP" --allow-actions
```

Its tools are named after the services: `voice_say`, `body_mood`, `body_gaze`, `think_fast`,
`think_slow`, `lamp_read` (one topic), `lamp_publish`, `apps_deploy`, `skills_push` and more.
In the terminal the same one is `lm call body/mood` (there is no `lm body_mood`). A gesture is
`body_mood` too (`{"gesture": "nod"}`): there is no gesture tool. No agent here? Call a tool yourself:
`lm mcp --try body_mood '{"gesture": "nod"}' --allow-actions`.
`--allow-actions` lets it move, speak, light and deploy; without it, it can only look. It works on
`lm sim` too.
[Claude Desktop, Cursor and the rest of what it can do](lampOS/dev/cli.md#mcp--your-lamp-as-tools-for-an-agent-0158).

<details>
<summary>Fake the senses on <code>lm sim</code></summary>

Nothing sees or hears on the simulated lamp: you say what happened. Start your program first.

| What happens | Type |
|---|---|
| you leave your desk | `lm pub room/presence '{"someone": false, "nobody_s": 90}' --latest` |
| you come back | `lm pub room/presence '{"someone": true, "nobody_s": 0, "by": "face"}' --latest` |
| you stand up after sitting 30 minutes | `lm pub room/stood_up '{"side": "left", "sitting_s": 1800}'` |
| a clap or a knock | `lm pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60, "ago_ms": 0}'` |
| the room's loudness | `lm pub ears/level '{"level_db": -30, "floor_db": -60}' --latest` |
| a face, right of centre | `lm pub humans/faces/tracked '{"faces": [{"id": "me", "xmin": 0.6, "xmax": 0.8, "ymin": 0.3, "ymax": 0.6, "confidence": 0.9, "facing": true}]}' --latest` |

Every topic's fields: `lm info ears/sudden`.
</details>

**Who can control your lamp.** While **Connect SDK** is on there is no password: anyone on the
lamp's Wi-Fi can do what you can, such as make it speak and move, read what it heard, see its camera
and put programs on it. (A website you visit can't.) Keep it on only on a network you trust, and turn
it off when you're done; skills you pushed stay and keep running.

<details>
<summary>Or install step by step</summary>

**1. Install** (Python 3.10 or newer). If `python3 --version` is older, as on a stock Mac,
run `brew install python@3.12` and use `python3.12` below. If `venv` says `ensurepip is not
available` (stock Ubuntu or Debian), use the one command above: it needs no system Python.

```sh
python3 -m venv --clear .venv && . .venv/bin/activate
pip install https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.87/lampos_kit-0.1.87-py3-none-any.whl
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

</details>

## Part 1: CLI

No code. A **topic** is something the lamp reports (is someone there?), a
**service** is something it does when asked (say a line). `lm ls` lists both (there is no
`lm services`).

| Step | You type | You see |
|---|---|---|
| 1. [At a glance](lampOS/dev/tutorials/cli/01-at-a-glance.md) | `lm doctor`, `lm ls` | `all good`, then all your lamp has |
| 2. [Topics](lampOS/dev/tutorials/cli/02-topics.md) | `lm echo room/presence` | whether someone is there, live |
| 3. [Services](lampOS/dev/tutorials/cli/03-services.md) | `lm call voice/say '{"text": "Hi"}'`, `lm call body/mood '{"gesture": "nod"}'` | it speaks; then it nods |
| 4. [Your topic](lampOS/dev/tutorials/cli/04-your-topic.md) | `lm pub demo/team …` | your own message, read back |
| 5. [Move and light](lampOS/dev/tutorials/cli/05-move-and-light.md) | `lm move …` | it turns a little; the light turns blue |
| 6. [Think fast](lampOS/dev/tutorials/cli/06-think-fast.md) | `lm fast '…'` | one quick line from its chat model |
| 7. [Think slow](lampOS/dev/tutorials/cli/07-think-slow.md) | `lm slow "…"` | its agent works, then answers |
| 8. [Mirror](lampOS/dev/tutorials/cli/08-mirror.md) | `lm mirror` | the lamp live in your browser |

`body/mood` takes a `gesture`, done once (`nod`, `headshake`, `greeting`, `laugh`, `shy`,
`stretching`), or a `mood`, how it holds itself (`resting`, `listening`, `thinking`, `speaking`,
`reading`): `{"mood": "happy"}` is neither. Your
own moves are small (the base turns about 22° each way, the head looks up about 13°, and does not
roll), on `lm sim` too: [Move and light](lampOS/dev/tutorials/cli/05-move-and-light.md).

**Make it dance** (no lamp needed, from a clone, all in one terminal):

```sh
eval "$(lm sim --background)"                # starts it and sets LAMP to where it is
. "$(uv tool dir)/lampos-kit/bin/activate"   # Python on
python lampOS/dev/examples/clap_dance.py &   # listens for a clap
sleep 2
lm pub ears/sudden '{"short": true, "peak_db": -20, "floor_db": -60}'   # a clap
```

The simulator writes the dance into its log (`tail ~/.local/state/lampos-kit/sim.log`), and
`lm mirror` shows it in 3D.
`kill %1` ends the program, `lm sim stop` the simulator. On your lamp: set `LAMP` to its name, run
the program, and clap.

## Part 2: Physical Skills

Write two small text files, `lm skill push` them, and the lamp runs them, laptop closed or not.
Needs a real lamp.

| Step | You do | Your lamp |
|---|---|---|
| 1. [On your lamp](lampOS/dev/tutorials/skills/01-on-your-lamp.md) | list the skills, run `dance` | dances |
| 2. [Your first](lampOS/dev/tutorials/skills/02-first-skill.md) | say "Hey Lamp, give me a pep talk" | nods, warms its light, cheers you on |
| 3. [Proactive](lampOS/dev/tutorials/skills/03-proactive-skills.md): starts by itself | leave for 5 minutes, come back | a nod and a warm glow |
| 4. [Celebrate](lampOS/dev/tutorials/skills/04-celebrate.md) | say "Hey Lamp, I did it!" | a happy move, a bright light, a cheer |
| 5. [Goodnight](lampOS/dev/tutorials/skills/05-goodnight.md): by itself | leave after 22:30 | dims and rests |
| 6. [Plan my evening](lampOS/dev/tutorials/skills/06-plan-my-evening.md): asks its agent | say "Hey Lamp, plan my evening" | tells you a plan a minute or so later |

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

- **Any language:** Python and JavaScript have libraries; others talk to the bridge directly ([WebSocket, JSON](lampOS/dev/reference/wire.md)).
- **Moves and gestures:** the body plays them and says when each is done.
- **Light:** borrow the ring for a while, then give it back.
- **Think fast:** a quick line from the lamp's chat model, in its character.
- **Think slow:** a task for the lamp's agent (OpenClaw or Hermes); by voice, also Claude Code, Codex or OpenCode.

More in [Concepts](lampOS/dev/concepts.md).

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

To your own lamp, yes; to the Skills Store, not as an outside developer yet.
[Can I ship today?](lampOS/dev/ship.md) says what each step needs, from `lm app check` on.

## Concepts

[How a lamp program fits together](lampOS/dev/concepts.md): body, senses, brains, topics and services.

## Which tool when

Two commands look alike. **`lm`** is this guide's kit (`lampos-kit`, `import lamp`): your program talks
to your own lamp's topics and services over your network, or to `lm sim`. Start here. **`lamp`** is
the [SDK](lampOS/dev/../sdk/python/README.md) (`lampos`), for what ships to lamps: it pairs a computer with a lamp
with the permissions the owner gives, pushes apps and skills, and has its own fake lamp (`lamp fake`).
`lm app check`/`pack` and `lamp app check`/`pack` do the same.

## Cloning this repository

Take only the developer folders and the pages they link to (about 60 MB, no Git LFS needed; a plain
`git clone` is about 760 MB):

```sh
git clone --depth 1 --filter=blob:none --sparse -b lamp-voice https://github.com/autonomous-ai/lampOS
cd lampOS && git sparse-checkout set lampOS/dev lampOS/sdk lampOS/docs/vi
```

(`lampOS/docs/vi` brings the OS's own pages in `lampOS/docs/` with it, without their large records.)

A full clone fails to check out where git's settings require Git LFS and `git-lfs` is not installed:
`git status` then shows every file as deleted. Install `git-lfs`, or clone as above.

## Reference

- [The Python library](lampOS/dev/python/README.md): every call.
- [The `lm` command](lampOS/dev/cli.md): every command.
- [ROS 2](lampOS/dev/ros2/README.md): the same topics and services in ROS.
- [Versions](lampOS/dev/CHANGELOG.md): which kit, which lamp, and which version has what.
- [For coding agents](lampOS/dev/AGENTS.md): one page for an AI coding agent.
- [Topics and services](lampOS/dev/reference/): every one, with its fields and an example.
- [Any language](lampOS/dev/reference/wire.md): the bridge's wire, with a whole program in Node.

## About this repository

lampOS, the OS every Autonomous lamp ships, is in [`lampOS/`](lampOS/README.md); this guide lives in
[`lampOS/dev/`](lampOS/dev/). The other top-level folders are V1, the earlier OS, kept for
reference; V1's home is the [`main`](../../tree/main) branch. The overview this page replaced is
[here](https://github.com/autonomous-ai/lampOS/blob/ad74973ba91725e5c41a35c4eef147ecf265e7cf/README.md).
