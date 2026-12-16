# Plan my evening

## Background

A Physical Skill that thinks slow: it hands a task to the robot's agent, which runs the skill's script.
A minute or so later, the robot tells you the plan.

Use a robot or the [full virtual lamp](../../../../os/crates/sim/README.md#without-a-build-or-docker) for this lesson. `pai sim` can check and store folders but omits the permission summary and cannot run the skills.

Make a folder named `evening-plan` with these two files and a small script.

`evening-plan/SKILL.md`: the agent reads it to do the task.

```markdown
---
name: evening-plan
description: Call when the person asks you to plan their evening ("plan my evening", "plan my night"). The robot's agent makes a three-step plan, and the robot tells it when it is ready, a minute or so later. Say only that you'll think it over; never make the plan yourself. Only when asked.
when: When the person asks you to plan their evening or tonight. Only when asked, never on your own.
---

# Evening plan

## Uses

- `scripts/main.py`, with no arguments: it prints the time now, the hours until 23:00, and one idea each to wind down, to tidy up and to do something kind.

## Result

- What `scripts/main.py` prints, four lines.

## Answer

- Three short spoken sentences: a plan for the evening in order, built only from what the script printed. No list, no question.
```

`evening-plan/skill.toml`:

```toml
version = "1.0.0"
tool = "evening_plan"
needs = ["voice", "light"]
asks = ["plan my evening", "plan my night"]   # the words that run it; its name, "evening plan", too
grants = []                                   # what the script may reach on the lamp: nothing

[permissions]
speak = true
light = true

[[do]]
light = { colour = "warm", level = 2, for = "90s", pattern = { kind = "breathe", period = "6s" } }   # breathes while the agent thinks

[[do]]
say = "Say in a few words that you'll think it over and tell them when the plan is ready. Nothing more: the plan comes later."

[[do]]                                        # the agent's task: one sentence, at most 120 characters
task = { task = "Plan my evening in three short steps", run = "scripts/main.py" }
```

`evening-plan/scripts/main.py`:

```python
"""What the lamp's agent plans from: the time, the hours left, and three ideas."""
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

Check and push it:

```sh
pai skill check evening-plan
```

It prints:

```text
evening-plan 1.0.0: ready to push. It may use: speak, light. The voice's model may call it in a conversation, as its function evening_plan. It hands one task to the robot's agent, "Plan my evening in three short steps", running scripts/main.py, and the robot tells the agent's answer when it is ready.
```

```sh
pai skill push evening-plan
```

It prints:

```text
pushed evening-plan 1.0.0 (on)
  it changes the light; speaks and plays sounds
```

As in [lesson 2](02-first-skill.md), check `pai call skills/tools` until `evening_plan` appears.

**A real robot:** Say **"Hey Lamp, plan my evening."** In the robot's quiet hours, the plan waits until they end.

**Full virtual lamp:** run the function directly.

```sh
pai call skills/call '{"name":"evening_plan"}'
```

Look for `ok: true` and a `next` instruction. This confirms the request. The simulator does not produce a plan.


Next → [Part 2: Code your robot](../01-connect.md)
