# Plan my evening

**Level 5 · Advanced · think slow** · `plan-evening/main.py`, 104 lines

## What you'll see the lamp do

While its agent works, it glows warm and sways at the start, then every 20 s. Then it says the answer and nods.

## Features it uses

`lamp.think_slow` (with `on_step`), `lamp.light`, `lamp.move`, `lamp.say`.

## Run it

Save the code below as `main.py`, then:

```sh
python main.py
```

Or your own task:

```sh
python main.py "Give me tomorrow's weather in one sentence"
```

The virtual lamp with no relay key answers with a stand-in plan.

## The code

```python
"""Plan my evening: hand a task to the lamp's agent (OpenClaw, or Hermes) with think slow. While it works,
the lamp glows warm and its head sways gently: at the start, every 20 s, and for a step the agent streams
(at most once in 8 s); then the lamp says the answer and nods.
Run: python main.py ["any task for the agent"]"""
import sys
import threading
import time

import lamp

TASK = " ".join(sys.argv[1:]) or (
    "Plan a relaxed evening for me at home tonight, given the time now: three things, in two short sentences.")
SWAY = [[0, 0, 0, 0, 0], [3, 0, 5, 0, 0], [4, 0, -5, 0, 0], [0, 0, 0, 0, 0]]   # a slow "hmm", looking up: 3 s
NOD = [[0, 0, 0, 0, 0], [1, 0, 0, -5, -8], [0, 0, 0, -2, -3], [0, 0, 0, 0, 0]]  # a bow of the arm, the head level
MOST_BYTES = 900                                     # the most the voice says at once, in bytes of UTF-8


def move(frames, step_ms):
    """One of this program's moves, waited for until the body says it's over; False if it dropped it."""
    try:
        lamp.move(frames, step_ms=step_ms, name="plan-evening", source="skill:plan-evening", priority="skill", timeout=20)
        return True
    except lamp.LampError as e:                      # dropped, and why (someone talking, the lamp asleep)
        print("  the body:", e)
        return False


stepped = threading.Event()


def on_step(step):
    """Each step the agent streams (its words, or its kind and tool): printed, and a sway asked for it."""
    print(f"  step {step.get('n')}: {step.get('about') or step.get('kind')} {step.get('tool') or ''}".rstrip())
    stepped.set()


def show_thinking(done):
    """While the agent works, a sway at the start, every 20 s and for a step (8 s apart at least). Only this
    thread moves the lamp, each move to its end: none overlap."""
    swayed_at = -1e9
    while not done.is_set():
        since = time.monotonic() - swayed_at
        if since >= 20 or (stepped.is_set() and since >= 8):
            stepped.clear()
            swayed_at = time.monotonic()
            move(SWAY, 1000)
        done.wait(1)


def bounded(text):
    """The agent's words on one line, at most MOST_BYTES of UTF-8, cut at a word where there is one."""
    words = " ".join("".join(c if c.isprintable() else " " for c in text).split())
    data = words.encode()
    if len(data) <= MOST_BYTES:
        return words
    cut = data[:MOST_BYTES].decode("utf-8", "ignore")  # never half a character
    return cut.rsplit(" ", 1)[0] if " " in cut[len(cut) // 2:] else cut


def think():
    """The agent's answer (or None), the lamp glowing and swaying while it works. The glow is held until
    released: the library asks for it again on a thread of its own, so a move waited for never lets it lapse."""
    try:
        glow = lamp.light("warm", 3, wait=False)
    except lamp.LampError:                           # a lamp (or the sim) without the clock a light is timed on
        glow = None
    done = threading.Event()
    thinking = threading.Thread(target=show_thinking, args=(done,), daemon=True)
    thinking.start()
    print("thinking:", TASK)
    try:
        return lamp.think_slow(TASK, on_step=on_step, timeout=300)
    except lamp.LampError as e:                      # no agent on this lamp, or it failed: nothing to say
        print("the lamp's agent could not:", e)
        return None
    finally:
        done.set()
        thinking.join()                              # its sway is over before anything else moves
        if glow:
            glow.release()                           # the person's light, back


def main():
    lamp.connect()
    answer = think()
    if not answer or not bounded(answer):
        return 1
    print("answer:", answer)
    try:
        said = lamp.say(bounded(answer), retries=1, timeout=120)   # the agent's words, said as they are, never run
    except lamp.LampError as e:                      # the voice didn't answer in time, or isn't there
        said = {"outcome": "not said", "why": str(e)}
    print(said)
    if said.get("outcome") != "spoken":
        return 1                                     # no nod for an answer nobody heard
    return 0 if move(NOD, 600) else 1


try:
    code = main()
except KeyboardInterrupt:                            # Ctrl-C: a quiet end
    code = 130
lamp.close()                                         # what was published goes out first: the light given back
sys.exit(code)
```

## How it works

- `think_slow` gives the task to the lamp's agent. `on_step` gets each step it sends.
- The glow is held until `release()`. One thread plays the sways, so moves never overlap.
- The answer, cut to 900 bytes, is said as written; the nod only once heard.

## Try changing

- A morning briefing: "Today's weather and my first meeting, in two sentences."
- Brighter steps: `lamp.light("warm", 4, seconds=1)` in `on_step`.
