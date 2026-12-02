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
