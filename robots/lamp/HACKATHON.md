# Lamp hackathon

**Lamp at Work** · online, free, worldwide · 17 December to 3 January (PST).

Build something for the Autonomous Lamp that helps at work: a skill or an app. No lamp is needed:
you build and test on the simulator on your own computer (macOS or Linux, Python 3.10+), and watch
the lamp move and light in 3D in your browser. Submit by 3 January, 11:59 pm PST; the most-loved
entry wins a real Lamp (likes on its post on X and stars on its GitHub repository). The starter kit
and the rules come by email on 17 December.

This page is the lamp's: the first steps, the step-by-step lessons, a quick card, the relay key and
ideas to build. The generic kit is [the SDK start page](../../sdk/README.md).

## First steps

**Set up.** Python 3.10+, macOS or Linux. In a new virtual environment
([Python setup](../../sdk/guide/python-setup.md)):

```sh
pip install physical-ai-sdk==0.1.113rc3
pai --version
```

The package is `physical-ai-sdk`; it gives the `pai` command and the `pai` Python module.

**Start the simulator** in a second terminal, in the same environment:

```sh
pai sim
```

Copy the `export ROBOT=…` line it prints into your first terminal, then:

```sh
pai doctor
pai mirror
```

`pai doctor` says what is wrong if anything is. `pai mirror` opens the lamp in 3D in your browser
(the same address the simulator prints). Keep the simulator running. `pai ls --topics` and
`pai ls --services` list what it offers.

The simulator plays the lamp: it speaks into its log, moves in Mirror, takes light requests and
runs your programs; its think answers are samples. Play the room yourself, for example
`pai pub room/presence '{"someone": false}' --latest`. Nothing here needs a lamp.

## Step by step

The start page's lessons, each about 5 minutes, all on the simulator:

**Part 1: CLI** (no code, the `pai` command):
[at a glance](../../sdk/guide/tutorials/cli/01-at-a-glance.md) ·
[topics](../../sdk/guide/tutorials/cli/02-topics.md) ·
[services](../../sdk/guide/tutorials/cli/03-services.md) ·
[your topic](../../sdk/guide/tutorials/cli/04-your-topic.md) ·
[move and light](../../sdk/guide/tutorials/cli/05-move-and-light.md) ·
[think fast](../../sdk/guide/tutorials/cli/06-think-fast.md) ·
[think slow](../../sdk/guide/tutorials/cli/07-think-slow.md) ·
[Mirror](../../sdk/guide/tutorials/cli/08-mirror.md).

**Part 2: Physical Skills** (two small files, no code; they run on the
[full virtual lamp](#the-relay-key-the-full-virtual-lamp-with-a-real-voice-and-agent), not on `pai sim`):
[on your robot](../../sdk/guide/tutorials/skills/01-on-your-lamp.md) ·
[your first Physical Skill](../../sdk/guide/tutorials/skills/02-first-skill.md) ·
[proactive skills](../../sdk/guide/tutorials/skills/03-proactive-skills.md) ·
[celebrate](../../sdk/guide/tutorials/skills/04-celebrate.md) ·
[goodnight](../../sdk/guide/tutorials/skills/05-goodnight.md) ·
[plan my evening](../../sdk/guide/tutorials/skills/06-plan-my-evening.md).

**Part 3: Code your robot** (Python):
[connect](../../sdk/guide/tutorials/01-connect.md) ·
[topics](../../sdk/guide/tutorials/02-topics.md) ·
[services](../../sdk/guide/tutorials/03-services.md) ·
[publish](../../sdk/guide/tutorials/04-publish.md) ·
[a reflex](../../sdk/guide/tutorials/05-reflex.md) ·
[a move](../../sdk/guide/tutorials/06-move.md) ·
[camera and microphone](../../sdk/guide/tutorials/07-camera-and-mic.md) ·
[think fast](../../sdk/guide/tutorials/08-think-fast.md) ·
[think slow](../../sdk/guide/tutorials/09-think-slow.md).

**Part 4: Full programs** to start from: [showcase](../../sdk/examples/showcase/) and
[examples](../../sdk/examples/).

## Quick card

**Ten calls.** Put one row inside the connection below, indented four spaces, save as `team.py`
and run `python team.py`. One row at a time.

```python
import time
import pai

# a move's frames: degrees from standing, as pitch, roll, base yaw, shoulder, elbow
frames = [[0] * 5, [0, 0, 3, 0, 0], [0] * 5]  # a small base turn, then home
with pai.connect(timeout=5):
    print(pai.topics())  # replace this line with one row below
```

| Use | Inside the connection |
|---|---|
| 1 · List topics | `print(pai.topics())` |
| 2 · Read the latest joints | `print(pai.latest("body/joint_states", timeout=2))` |
| 3 · Listen for five seconds | `for p in pai.listen("room/presence", seconds=5, timeout=2): print(p)` |
| 4 · Keep your team's value | `pai.publish("demo/score", {"points": 1}, latest=True)` |
| 5 · Say one line | `print(pai.say("Hello!"))` |
| 6 · Play a named gesture | `print(pai.gesture("nod", timeout=20))` |
| 7 · Play your frames | `print(pai.move(frames, step_ms=1000, name="team-turn", timeout=20))` |
| 8 · Borrow the light | `with pai.light("blue", 3): time.sleep(2)` |
| 9 · Think fast | `print(pai.think_fast("One short desk-break tip.", timeout=15))` |
| 10 · Think slow | `print(pai.think_slow("One desk-break tip. Do not use tools.", on_step=print, timeout=60))` |

Checked on 16 Dec 2026 against `pai sim` from `physical-ai-sdk 0.1.113rc3`: all ten answer.

**Read the result.** A refused move or gesture raises `ServiceError` with its reason. Keep the base
within ±22°. Light colours are yellow, red, green, blue, cyan, purple, orange, pink, white and warm,
at level 1 (the dimmest) to 5; the `with` block gives the light back. What the ring shows is
`light/drawn`; `light/state` is its lasting setting. A `latest` of `None` means no sample yet.

**Deploy a program** to the simulator, as you would to a lamp:

```sh
pai deploy team.py
pai apps
pai logs team
pai stop team
```

A program that crashes is started again every few seconds until `pai stop`; `pai logs` shows why.

**An app** (a folder with `app.json`, the format the lamp's store installs) runs on the fake lamp
in Python, not in `pai sim` yet. It needs a second package:

```sh
pip install "git+https://github.com/autonomous-ai/physical-ai@main#subdirectory=os/crates/tasks/script-helper"
pai app check my-app
```

Then follow [Can I ship today?](../../sdk/guide/ship.md): the app's folder, its checks, and a test
against `FakeLamp`.

**More:** the [CLI](../../sdk/guide/tutorials/cli/01-at-a-glance.md) and Python tutorials from the
[start page](../../sdk/README.md#part-1-cli), and every topic's and service's fields in
[the reference](../../sdk/reference/).

**Help.** Stop your program and ask the help desk. Bring `pai --version`, the `pai doctor` output and
the exact error. Never send a key, a recording or private task text.

## The relay key: the full virtual lamp with a real voice and agent

`pai sim` needs no key. The full virtual lamp (the lamp's own programs on your computer, Apple silicon
Mac or x86-64 Linux, no Docker) hears your words through the browser and answers with a real agent
when it has a relay key. The key is your team's, issued by the organisers; it is never written in
code, a commit or a chat.

**Configure it.** In the folder you start the virtual lamp from, make a file `.env` with one line:

```sh
LAMP_RELAY_KEY=<your team's key>
```

Then start the virtual lamp from that folder:

```sh
curl -fsSL https://raw.githubusercontent.com/autonomous-ai/physical-ai/main/os/tools/native-sim.sh | bash
```

In another terminal, with the kit installed: `export ROBOT=127.0.0.1:8765`, then `pai hello`, and open
the link it prints. Without a key it still runs; it speaks with the stand-in voice and its think
answers are samples. Keep `.env` out of git (add it to `.gitignore`). More:
[the virtual lamp](../../os/crates/sim/README.md#without-a-build-or-docker) and
[its voice keys](../../os/crates/sim/README.md#your-own-voice-keys).

**Issue a key (organisers).** One key per team. <!-- TO BE FILLED BY THE ORGANISERS: who issues relay keys, how a team asks for one, its limit, and how a key is revoked. -->
Hand it to the team directly, outside any chat or ticket, and note which team holds which key so it
can be revoked when the hackathon ends.

## Organisers: checklist

- [ ] **Kit:** `pip install physical-ai-sdk==0.1.113rc3` in a fresh virtual environment on macOS and on
  Linux; `pai sim`, `pai doctor`, `pai mirror` and the ten calls above answer.
- [ ] **Deploy:** `pai deploy team.py`, `pai apps`, `pai logs team` on the simulator.
- [ ] **Apps:** the second install line above, `pai app check`, and the FakeLamp test in
  [Can I ship today?](../../sdk/guide/ship.md).
- [ ] **Keys:** one relay key per team that wants the full virtual lamp, handed over directly, listed
  for revoking; none in any document or chat.
- [ ] **Hackathon page:** its commands are `pai` (there is no `lm`), its link to the kit is
  [sdk](../../sdk/README.md), and it names `pip install physical-ai-sdk`.
- [ ] **Help desk:** who answers kit questions, and where.

Known limits: the simulator runs no apps (only programs; apps run on the Python fake lamp); there is
no JavaScript package on npm yet; nothing here moves a real lamp.

## Ideas to build

From the hackathon page, for the theme **Lamp at Work**:

- **Skills** (no code, on the full virtual lamp): *Build light* (tests pass: a happy wiggle; the build
  breaks: a sad droop) · *Rubber duck* (asks the question you missed) · *Inbox nudge* · *Review ping* ·
  *Standup host* · *Ticket triage*.
- **Apps and programs**: *Meeting sidekick* (glows orange five minutes before a call; the ring has no
  amber) · *Do not disturb* · *Focus timer* · *Talk coach* · *Demo buddy* · *Desk greeter* · *Day recap* ·
  *Agent watcher* (reads out a coding agent's summary).
- **Your own.** More in [20 things to build](../../sdk/guide/ideas.md).

A program deploys to `pai sim` with `pai deploy`; an app runs on the Python fake lamp for now.
