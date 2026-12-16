# Lamp hackathon

**Lamp at Work** · online, free, worldwide · 17 December to 3 January (PST).

Build a skill or an app that helps at work. No lamp needed: you build on the simulator on your
computer (macOS or Linux, Python 3.10+) and watch the lamp in 3D in your browser. Submit by
3 January, 11:59 pm PST; the most-loved entry wins a real Lamp. The starter kit and rules come by
email on 17 December. The generic kit: [the SDK start page](../../sdk/README.md).

## First steps

In a new Python 3.10+ virtual environment ([Python setup](../../sdk/guide/python-setup.md)):

```sh
pip install physical-ai-sdk==0.1.113rc3
pai sim        # in a second terminal: copy the export ROBOT=… line it prints
pai doctor
pai mirror     # the lamp in 3D in your browser
```

## Step by step

**Part 1: CLI.** No code, about 5 minutes a step.

1. [At a glance](../../sdk/guide/tutorials/cli/01-at-a-glance.md): find the lamp, see what it has.
2. [Topics](../../sdk/guide/tutorials/cli/02-topics.md): what it senses, live.
3. [Services](../../sdk/guide/tutorials/cli/03-services.md): make it speak and nod.
4. [Your topic](../../sdk/guide/tutorials/cli/04-your-topic.md): publish your own.
5. [Move and light](../../sdk/guide/tutorials/cli/05-move-and-light.md): a move, the ring's light.
6. [Think fast](../../sdk/guide/tutorials/cli/06-think-fast.md): a quick line.
7. [Think slow](../../sdk/guide/tutorials/cli/07-think-slow.md): a task for its agent.
8. [Mirror](../../sdk/guide/tutorials/cli/08-mirror.md): the lamp in 3D.

**Part 2: Physical Skills.** Two small files, no code; on the [full virtual lamp](#the-relay-key).

1. [On your lamp](../../sdk/guide/tutorials/skills/01-on-your-lamp.md): list, run, remove.
2. [Your first Physical Skill](../../sdk/guide/tutorials/skills/02-first-skill.md): a pep talk.
3. [Proactive Skills](../../sdk/guide/tutorials/skills/03-proactive-skills.md): they start themselves.
4. [Celebrate](../../sdk/guide/tutorials/skills/04-celebrate.md): "I did it!".
5. [Goodnight](../../sdk/guide/tutorials/skills/05-goodnight.md): it dims and rests.
6. [Plan my evening](../../sdk/guide/tutorials/skills/06-plan-my-evening.md): its agent plans.

**Part 3: Code your lamp.** Python.

1. [Connect](../../sdk/guide/tutorials/01-connect.md): your first program.
2. [Topics](../../sdk/guide/tutorials/02-topics.md): listen, read a kept value.
3. [Services](../../sdk/guide/tutorials/03-services.md): a word, a nod.
4. [Publish](../../sdk/guide/tutorials/04-publish.md): your own topic.
5. [A reflex](../../sdk/guide/tutorials/05-reflex.md): a nod when someone sits.
6. [A move](../../sdk/guide/tutorials/06-move.md): three poses.
7. [Camera and microphone](../../sdk/guide/tutorials/07-camera-and-mic.md): frames and sound.
8. [Think fast](../../sdk/guide/tutorials/08-think-fast.md): a line.
9. [Think slow](../../sdk/guide/tutorials/09-think-slow.md): a task, to its answer.

**Part 4:** full programs in [showcase](../../sdk/examples/showcase/) and [examples](../../sdk/examples/).

## Quick card

```python
import pai

with pai.connect():
    pai.say("Hello!")
    pai.gesture("nod")
    with pai.light("blue", 3):          # yellow red green blue cyan purple orange pink white warm, 1-5
        pai.move([[0] * 5, [0, 0, 3, 0, 0], [0] * 5], step_ms=1000, name="turn")
    print(pai.think_fast("One short desk-break tip."))
```

Save it as `team.py`; run it with `python team.py`, or on the simulator as a program with
`pai deploy team.py`, `pai logs team`, `pai stop team`. Play the room yourself:
`pai pub room/presence '{"someone": true}' --latest`.

**An app** (a folder with `app.json`) runs on the Python fake lamp, not in `pai sim` yet:
`pip install "git+https://github.com/autonomous-ai/physical-ai@main#subdirectory=os/crates/tasks/script-helper"`,
then [Can I ship today?](../../sdk/guide/ship.md).

**Help:** bring `pai --version`, `pai doctor` and the exact error; never a key.

## The relay key

`pai sim` needs none. The [full virtual lamp](../../os/crates/sim/README.md#without-a-build-or-docker)
hears you and answers with a real agent when it has your team's relay key. Put it in a file `.env`
in the folder you start it from, kept out of git:

```sh
LAMP_RELAY_KEY=<your team's key>
```

Then run `curl -fsSL https://raw.githubusercontent.com/autonomous-ai/physical-ai/main/os/tools/native-sim.sh | bash`
there, and `pai hello` in another terminal.

**Issuing (organisers):** one key per team, handed over directly, never in a chat or document, listed
for revoking after the hackathon. <!-- TO BE FILLED BY THE ORGANISERS: who issues relay keys, how a team asks, its limit. -->

## Ideas to build

- **Skills:** *Build light* (tests pass: a happy wiggle; it breaks: a sad droop) · *Rubber duck* ·
  *Inbox nudge* · *Review ping* · *Standup host* · *Ticket triage*.
- **Apps and programs:** *Meeting sidekick* (glows orange before a call) · *Do not disturb* ·
  *Focus timer* · *Talk coach* · *Demo buddy* · *Desk greeter* · *Day recap* · *Agent watcher*.
- **Your own.** [20 things to build](../../sdk/guide/ideas.md).
