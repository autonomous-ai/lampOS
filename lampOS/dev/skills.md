# Add a skill

A skill is a folder the lamp runs itself: when it starts, and what it does. Push one from your
laptop, and the voice can call it in a conversation. It runs on the lamp, under the lamp's own
rules, with your laptop closed.

You need what the [start guide](README.md) sets up: `lm`, your lamp in `LAMP`, and the kit on
(`lamp-setup kit on`, root's own switch on the lamp; the app's Connect SDK changes nothing for it). The two examples on this page are in [examples/skills](examples/skills/): copy one, rename it,
change it.

## 1. A skill or a program?

A program you deploy (`lm deploy`) is your own Python on the lamp: it listens to topics and calls
services while the bridge runs, and stops when the kit goes off. The voice can't call it.
A skill is a folder of rules, with no process of yours:

| | A program: `lm deploy` | A skill: `lm skill push` |
|---|---|---|
| You write | Python | `SKILL.md` and `skill.toml`; a script only for a task |
| The voice can call it in a conversation | no | yes: its function |
| Runs with your laptop closed | yes, while the kit is on | yes, and after the kit goes off |
| Kept in line by | your code | the lamp: cooldowns, quiet hours, the Policy for a run its trigger starts, `[stop]`, the app's on and off |
| What the model can pass it | nothing | a word of a fixed list (`[choice]`) and a yes or no (`[flag]`): never free text |

**How the voice calls a skill.** `lamp-skills` writes each skill's function to
`/run/lampos-skills/tools.json`. The voice gives its model one function for all of them,
`use_skill(skill, choice, flag)`, and a "Your skills" section in its system prompt: each skill's
name, description and choice. When the person asks, the model calls it. The call runs the skill's
steps, and the skill's `say` note goes back to the model, which speaks from it in the same turn.

## 2. The folder

```text
pep-talk/            the folder's name is the skill's name
  SKILL.md           name, description, when: what the voice's model reads
  skill.toml         what it may use, how it starts, its steps
  moves/ sounds/     your recorded moves (NAME.json); short sounds, 3 s at most (NAME.wav)
  lights/ shows/     named lights; light shows (NAME.toml)
  scripts/           a task's script
  tests/             recorded cases, which lamp-skills test replays
```

Only `SKILL.md` and `skill.toml` are needed. **`SKILL.md`** starts with front matter between two
`---` lines: `name`, the folder's name; `description`, one line for the voice's model, what the
skill does and when to call it; and `when`, if there, a shorter line of at most 200 bytes that the
voice lists in its place with `LAMP_USE_SKILL_SUMMARY=on` (off in the product). The rest is for
people. **`skill.toml`** says:

- `version`, such as `"1.0.0"`: a push needs one.
- How it starts: `tool = "pep_talk"`, a function the voice's model calls when someone asks; or a
  `[trigger]`, a topic and a test, to start itself, with an `[ask]` policy. One or both.
- `[permissions]`: what it may use, and nothing more: `body`, `light`, `speak`, and the `topics`
  its triggers read. The app shows them.
- `[[do]]`: its steps. **They all start together**, never one after another: a light's `for`
  holds the light, and the other steps don't wait for it.

| Step | In `skill.toml` | Needs |
|---|---|---|
| A gesture | `body = { gesture = "nod" }` | `body` |
| Your own move | `body = { move = "wave" }`, from `moves/wave.json` | `body` |
| A look at the face | `body = { look_at = "face" }` | `body`, `topics = ["humans/faces/tracked"]` |
| A light | `light = { colour = "warm", level = 4, for = "30s" }` | `light` |
| A note the model words | `say = "Tell them it's nearly done."` | `speak` |
| Exact words, a trigger's only | `say = { text = "Time to stretch!" }` | `speak` |
| A sound, a trigger's only | `sound = "chime"`, from `sounds/chime.wav` | `speak` |
| A stand, a function's only | `stand = 60`: 60 percent of its height | `body` |
| A rest, a trigger's only | `rest = { op = "rest", during = { from = "23:00", to = "06:00" } }` | `body` |
| A reminder, a trigger's only | `remind = { in = "25m", words = "Stretch again!" }` | `actions = ["set_timer"]` |
| A task for the lamp's agent | `task = { task = "Plan my evening", run = "scripts/main.py" }` | top-level `grants` |
| A script, with no agent | `run = "scripts/main.py"`: 30 s at most | top-level `grants` |

A note is what the model speaks from, in the lamp's own character; a `text` is said as written, so
a skill the model calls has notes only. Colours are `yellow`, `red`, `green`, `blue`, `cyan`,
`purple`, `orange`, `pink`, `white` and `warm`, levels 1 to 5, held up to 10 minutes, still or with
a `pattern` (`breathe`, `candle`, `pulse`). The model passes a skill one word of its `[choice]`
(`name`, `about`, `one_of = ["warm", "blue"]`) and a yes or no for its `[flag]`; a step with
`if_choice = ["blue"]` runs only for those words. Every key, trigger and step is in
[the skill format](../docs/skill-format.md), and why each rule is there in
[the skills design](../docs/skills.md).

## 3. A think fast skill: pep-talk

[pep-talk](examples/skills/pep-talk/): asked for a pep talk, the lamp nods, warms its light for half
a minute, and the voice's own model gives the pep talk in the lamp's character, in the same turn.
About a second, with no agent and no code of yours.

`SKILL.md`:

```markdown
---
name: pep-talk
description: Call when the person asks for a pep talk, some encouragement or a boost before something hard ("give me a pep talk", "cheer me on", "I need a boost"). The lamp nods and warms its light, and you give the pep talk yourself, in your own words, in this same turn. Only when asked.
when: When the person asks for a pep talk, encouragement or a boost. Only when asked, never on your own.
---

# Pep talk

A **think fast** skill, from the kit's guide ([Add a skill](../../../skills.md)).
Asked for a pep talk, the lamp nods, warms its light for half a minute, and
the voice's own model gives the pep talk in the lamp's own character, in the
same turn: about a second, no agent and no program of yours running.

- **How it starts:** its function, `pep_talk`, which the voice's model calls
  when what the person said asks for it. This file's `description` says when.
- **What it does:** a nod, a warm light, and one note the model speaks from.
- **What it may use:** the body, the light and the voice (`[permissions]`).
```

`skill.toml`:

```toml
# Pep talk: a think fast skill (lampOS/dev/skills.md).
#
# The voice's model calls its function, pep_talk, when someone asks for a pep
# talk; SKILL.md's description tells it when. Its steps all start together:
# a nod, a warm light for 30 s, and a note the model speaks from, in the lamp's
# own character, in the same turn.
version = "1.0.0"
tool = "pep_talk"
needs = ["voice", "body", "light"]

# What it may use, and nothing more: the app shows these before it runs.
[permissions]
speak = true
body = true
light = true

[[do]]
body = { gesture = "nod" }

[[do]]
light = { colour = "warm", level = 4, for = "30s" }

# A note, not the words: the voice's model answers from it in its own
# words. (Fixed words, say = { text = "..." }, are for a skill its triggers
# start; a skill with a function always answers through the model.)
[[do]]
say = "Give the person a short pep talk in your own words: two or three warm sentences about what they just told you, specific and sure of them. Then stop, with no question at the end."
```

How it runs:

1. "Hey Lamp, give me a pep talk." The model finds `pep_talk` in "Your skills", by its
   description, and calls `use_skill` with `skill` set to `pep_talk`.
2. `lamp-skills` starts the three steps at once: the nod, the warm light for 30 s, and the note.
3. The note comes back to the model as the call's answer, and the model gives the pep talk in its
   own words, in the same turn.

A function is the model's to call, so say plainly when not: its description ends "Only when asked".

## 4. A think slow skill: evening-plan

Some work takes longer than a turn: the voice hands anything over about 10 s to the lamp's agent,
and a skill can too, with a `task` step. [evening-plan](examples/skills/evening-plan/): asked to
plan the evening, the lamp says it will think it over and breathes a warm light, and the lamp's
agent (Hermes or OpenClaw) runs the skill's script and turns what it prints into a plan.

`skill.toml`:

```toml
# Evening plan: a think slow skill (lampOS/dev/skills.md).
#
# The voice calls its function, evening_plan, when someone says one of its
# asks, or its name. The light and the line come at once; the task goes to
# the lamp's agent (Hermes or OpenClaw), which runs scripts/main.py, follows
# SKILL.md's Uses, Result and Answer, and its last answer is what the lamp
# tells when it is ready.
version = "1.0.0"
tool = "evening_plan"
needs = ["voice", "light"]
# A skill's task runs only when the person asks for it by name: its name,
# "evening plan", or one of these, said plainly, runs it at once.
asks = ["plan my evening", "plan my night"]
# What the script may reach on the lamp: nothing.
grants = []

[permissions]
speak = true
light = true

[[do]]
light = { colour = "warm", level = 2, for = "20s", pattern = { kind = "breathe", period = "6s" } }

[[do]]
say = "Say in a few words that you'll think it over and tell them when the plan is ready. Nothing more: the plan comes later."

# One plain sentence of at most 120 characters: the agent's task.
[[do]]
task = { task = "Plan my evening in three short steps", run = "scripts/main.py" }
```

`SKILL.md`:

```markdown
---
name: evening-plan
description: Call when the person asks you to plan their evening ("plan my evening", "plan my night"). The lamp's agent makes a three-step plan, and the lamp tells it when it is ready, a minute or so later. Say only that you'll think it over; never make the plan yourself. Only when asked.
when: When the person asks you to plan their evening or tonight. Only when asked, never on your own.
---

# Evening plan

A **think slow** skill, from the kit's guide ([Add a skill](../../../skills.md)).
Asked to plan the evening ("plan my evening", "plan my night", or its name,
"evening plan"), the lamp says it will think it over, breathes a warm light,
and hands one task to the lamp's agent (Hermes or OpenClaw). The agent runs
this skill's script and turns what it prints into a plan; the lamp tells the
plan when it is ready.

## Uses

- `scripts/main.py`, with no arguments and nothing of the lamp's: it prints
  the time now, the hours until 23:00, and one idea each to wind down, to tidy
  up and to do something kind.

## Result

- What `scripts/main.py` prints, four lines.

## Answer

- Three short spoken sentences: a plan for the evening in order, built only
  from what the script printed, fitting the hours left. No list, no markdown,
  no question.
```

`scripts/main.py`:

```python
"""Evening plan's script: what the lamp's agent plans from (lampOS/dev/skills.md).

It runs on the lamp, started by the agent, with nothing of the lamp's: it only
prints four lines, and the agent turns them into the plan the lamp tells.
"""

import datetime
import random

IDEAS = {
    "wind down": ["a ten-minute walk outside", "five minutes of stretching", "a cup of tea by a window"],
    "tidy up": ["clear the desk for tomorrow", "put today's papers away", "close the tabs you are done with"],
    "be kind": ["send someone a thank-you note", "write down one good thing from today", "set out what you need for the morning"],
}

now = datetime.datetime.now()
left = (now.replace(hour=23, minute=0, second=0, microsecond=0) - now).total_seconds() / 3600
if 0 < left <= 18:
    print(f"It is {now:%H:%M} on {now:%A}, about {left:.1f} hours until 23:00.")
else:
    print(f"It is {now:%H:%M} on {now:%A}: late, past 23:00, so keep it short.")
for kind, choices in IDEAS.items():
    print(f"To {kind}: {random.choice(choices)}.")
```

How it runs:

1. "Hey Lamp, plan my evening." It is one of the skill's `asks`, so the voice runs its function
   at once. The light and the note start together: a slow warm breath, and the model says it
   will think it over.
2. The task goes to the lamp's agent. It is told to read the skill's `SKILL.md` and follow its
   `## Uses`, `## Result` and `## Answer`, running `python3 scripts/main.py` in the skill's
   folder, read-only. The script prints four lines.
3. The agent's last answer is what the lamp tells, a minute or so later: a sentence or two, at most
   about 400 characters ("There's more; ask me if you want it." past that). Asked for by voice
   just now, it is said as soon as the run ends; a run its trigger started waits for the owner
   alone at the lamp, half an hour at most.

**Name it, or list the words that ask for it.** On a product lamp (`LAMP_TASK_NO_YES`), a skill
whose run hands a task to the agent runs only when the person names it: its function's name as
words, "evening plan", or one of its `asks`, said plainly, with nothing around it but a greeting,
"please", "run" or "can you". From other words ("what should I do tonight?") nothing runs, and the
model asks them to say the skill's name. That is why evening-plan lists
`asks = ["plan my evening", "plan my night"]`: at most 8 phrases of 2 to 8 words, never a
question, a stop or a no.

**No yes to wait for.** The check says what the task hands over:

```console
$ lm skill check evening-plan
evening-plan 1.0.0: ready to push. It may use: speak, light. The voice's model may call it in a conversation, as its function evening_plan. It hands one task to the lamp's agent, "Plan my evening in three short steps", running scripts/main.py, and the lamp tells the agent's answer when it is ready.
```

A product lamp asks no yes: it runs the task on what `skill.toml` declares. (On a lamp with
`LAMP_TASK_NO_YES` off, the first run reads back what the skill uses and runs only once the person
agrees.) `grants` says what the script may reach of the lamp, and `grants = []` is nothing.

## 5. The voice, think fast and think slow

| | The voice's model | Think fast | Think slow |
|---|---|---|---|
| What it is | DeepSeek, as the voice runs it | the same model, one bare call | the lamp's agent: Hermes or OpenClaw |
| How you reach it | a skill's function and its `say` note | `lamp.think_fast`, `lm fast`, `think/fast` | a skill's `task`; or `lamp.think_slow`, `lm slow`, `think/slow` |
| What it is told | the lamp's persona, its skills, and the hand-over rule: work over about 10 s goes to the agent | your own system prompt, nothing else | the lamp's agent notes |
| Tools and history | its skills, and the conversation | none | the agent's own |
| How long | within the turn, about a second | about a second | seconds to minutes |
| Its words | spoken in the same turn | back to your code; nothing is said | a skill's: told once, by the lamp; a program's: back to your code, and the lamp's task news tells them too |

The lamp's agent notes are an `AGENTS.md` lampOS writes in the agent's work folder: the voice hands
it longer tasks, and its last answer is said aloud, so under about 800 characters, with no
markdown. A job your program gives `think/slow` is an ordinary hand-over, so the lamp's own task
news tells its answer too. A skill's task is not: the lamp tells its answer once.

## 6. Check, push, try, list, remove

From the folder that holds the skill (in the kit, `lampOS/dev/examples/skills`):

```console
$ lm skill check pep-talk
pep-talk 1.0.0: ready to push. It may use: speak, light, body. The voice's model may call it in a conversation, as its function pep_talk.
$ lm skill push pep-talk
pushed pep-talk 1.0.0 (on)
  it moves the lamp's body; changes the light; speaks and plays sounds
```

`check` sends the folder to the lamp, which runs every check a push meets (`lamp-skills check`,
with the lamp's own settings, as its skills run) and installs nothing. Not ready, `lm` says the
lamp's why and exits 1; for a folder named `dance`:
`dance is a core skill, which comes with the lamp: a pushed skill never takes its place, so give
yours another name`. `push` checks it again, and the lamp's skills manage helper puts it on; the
running `lamp-skills` loads it within 2 s. Push the folder again after a change: it replaces your
last push.

Try it: say "Hey Lamp, give me a pep talk." Or run its steps from your laptop:

```console
$ lm call skills/call '{"name": "pep_talk"}'
ok: true
result:
  next: Give the person a short pep talk in your own words: two or three warm sentences about what they just told you, specific and sure of them. Then stop, with no question at the end.
```

The lamp nods and warms its light, and says nothing: the note comes back to you, not to the
voice's model. While the lamp is private (its privacy slide closed) or asleep, such a call is
refused.

```console
$ lm skill ls
name      version  on   function  pushed
pep-talk  1.0.0    yes  pep_talk  3 min ago
$ lm skill rm pep-talk
removed pep-talk
```

`ls` says what the lamp runs: a skill it does not load now is `on: no`, with a line under the table
saying why (`pep-talk: not loaded: its tool "pep_talk" is the installable skill ...'s`, when a skill
put on later took its function).

With none pushed, `lm skill ls` says `no skills pushed from the kit on this lamp: lm skill push
puts one there`. From Python: `lamp.check_skill(path)`, `lamp.push_skill(path)`,
`lamp.list_skills()` and `lamp.remove_skill(name)`. Underneath are the services `skills/check`,
`skills/push`, `skills/list` and `skills/remove` ([the services](reference/services.md)).

## 7. What the kit allows, and refuses

A skill from the kit lands in `/var/lib/lampOS/skills-dev/NAME`, said as pushed by the "developer
kit". The kit turned on is the owner's yes to it, so:

- **What its `[permissions]` ask is allowed**, and the app shows it as for any skill: any topic,
  the actions part's functions, and the camera, whose yes the lamp keeps for it.
- **Every other rule a skill loads by holds.** It is installable, never `kind = "core"` or
  `"addon"`. A name, a function or a `[budget]` or `apart` group of the lamp's own skills refuses
  it, and it never stands in for a group (`stands_in_for_group`).
- **It never takes another's place:** not a core skill, a Store skill, one made on the lamp, nor a
  paired computer's push of that name. The push is refused, saying why. Your own earlier push of
  the name is replaced.
- **A function is one skill's.** Its function (`tool`) and its `[stop]` function are names no
  skill on the lamp has, pushed ones included, so a push never turns another skill off: `its tool
  "X" is the installable skill NAME's`. `check` says it too.
- **It stays.** When the kit goes off, your skills stay installed and keep running. Remove one
  with `lm skill rm` while the kit is on, or in the app.
- **Only the kit's own switch counts.** The lamp's skills manage helper takes the bridge's asks
  only while the kit's flag, `/etc/lampOS/kit/on`, is on. The app's Connect SDK (the older SDK's
  door) is never read for it: turning it on or off changes nothing for the kit.

## 8. Other ways to add a skill

| Way | What it takes |
|---|---|
| By voice: "Lamp, make me a skill that..." | the lamp's own model writes it, and it is on at once |
| The app's "Make a skill" | typed in the app, made the same way |
| The app's "Add from a file" | `skill.toml` and `SKILL.md` only, capped: a function, no triggers; a bare `SKILL.md` becomes an agent skill the lamp's agent runs |
| The Skills Store | signed packages |
| A paired computer's push, through lamp-control | the older SDK, outside this kit |
| Root over SSH | `lamp-skills install FOLDER`, on the lamp |

## 9. Limits

- 1 MiB in all, at most 512 files: plain files and folders, no links; paths of letters, digits,
  `-`, `_` and `.`, at most 4 parts. The lamp holds the packed skill to 1 MiB too, and a file
  packed takes a header and is padded, so many small files reach it first: `check` says `packed,
  it is N bytes, over the 1048576 a push from the kit may be: make its folder smaller`.
- A `version` in `skill.toml`, as `MAJOR.MINOR.PATCH`.
- One name, three times: the folder's, the skill's and `SKILL.md`'s `name`, 1 to 64 of `a-z`,
  `0-9` and `-`.
- A function's name (`tool`): a lowercase letter, then up to 47 of `a-z`, `0-9` and `_`. Its
  description: at most 1024 bytes.
- A task's words: one plain sentence of at most 120 characters.
- One check or push at a time on a lamp.
