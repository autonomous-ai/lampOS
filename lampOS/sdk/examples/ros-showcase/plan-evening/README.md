# Plan my evening

**Level 5 · Advanced · think slow with the lamp's agent (OpenClaw)** · `plan-evening/main.py`, 104 lines

## What you'll see the lamp do

Ask, and the lamp thinks where you can see it: its light glows warm and its head sways slowly, "hmm", at the start and every 20 s while the agent works, sooner when the agent streams a step (at most once in 8 s). Then it says the agent's answer and gives a small nod.

## Features it uses

`lamp.think_slow(task, on_step=...)` (each step as the agent works, then its answer), `lamp.light("warm", 3)` held while it works and released after, `lamp.move(...)` (it waits for the body's word that the move is over), `lamp.say(text, retries=1)`.

## Run it

```sh
# once: lamp pair CODE --pin PIN --host lamp-xxxx.local   (a pairing with the `bus` grant and the program's own)
python main.py  # Or: python main.py "Give me tomorrow's weather in one sentence"
```

## The code

```python
"""Plan my evening: hand a task to the lamp's agent (OpenClaw, or Hermes) with think slow. While it works,
the lamp glows warm and its head sways gently: at the start, every 20 s, and for a step the agent streams
(at most once in 8 s); then the lamp says the answer and nods.
Run: python main.py ["any task for the agent"]"""
import sys
import threading
import time

import lampos.ros as lamp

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

1. `think_slow` hands the task to the lamp's agent and follows its events; `on_step` gets each step (a tool call, a reply) as it comes.
2. A warm light is held while the agent works: the kit asks for it again every 4 s on a thread of its own, so a move waited for never lets it lapse, and gives it back (`release()`) when the agent ends. A thread sways now and then, each sway waited for to its end, so the final nod never cuts one short.
3. The answer is the agent's words on one line (white space collapsed, control characters made spaces), cut to the voice's 900 bytes of UTF-8 at a word where it can be; said exactly as written, never run, tried once more if the speech wasn't made in time; a nod only once it was heard, else it exits 1. Ctrl-C ends it quietly (exit code 130), the light given back.

## Try changing

- A morning briefing: "Today's weather and my first meeting, in two sentences."
- Let the light tell progress: a brighter `lamp.light("warm", 4, seconds=1)` at each step, over the held glow.

*An agent that streams no steps still shows its thinking: the sway comes every 20 s.*

Its tests, on the kit's fake bridge: `../tests/test_plan_evening.py` (`pytest tests` in the showcase folder).
