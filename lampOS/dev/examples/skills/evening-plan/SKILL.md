---
name: evening-plan
description: Call when the person asks you to plan their evening ("plan my evening", "what should I do tonight?"). The lamp's agent makes a three-step plan, and the lamp tells it when it is ready, a minute or so later. Say only that you'll think it over; never make the plan yourself. Only when asked.
when: When the person asks you to plan their evening or tonight. Only when asked, never on your own.
---

# Evening plan

A **think slow** skill, from the kit's guide ([Add a skill](../../../skills.md)).
Asked to plan the evening, the lamp says it will think it over, breathes a warm
light, and hands one task to the lamp's agent (Hermes or OpenClaw). The agent
runs this skill's script and turns what it prints into a plan; the lamp tells
the plan when it is ready. The first time, the lamp reads back what the skill
uses and runs it only once the person agrees.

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
