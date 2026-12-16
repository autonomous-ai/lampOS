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
