"""Plan my evening: hand a task to the lamp's agent (OpenClaw, or Hermes) with think slow. While it
works, the lamp's light breathes and its head sways gently now and then, and at the steps it streams;
then the lamp says the answer and nods. Run: python main.py ["any task for the agent"]"""
import sys
import threading
import time

import lamp

TASK = " ".join(sys.argv[1:]) or (
    "Plan a relaxed evening for me at home tonight, given the time now: three things, in two short sentences.")
SWAY = [[0, 0, 0, 0, 0], [-3, 0, 5, 0, 0], [-4, 0, -5, 0, 0], [0, 0, 0, 0, 0]]  # a slow "hmm": 3 s
NOD = [[0, 0, 0, 0, 0], [-3, 0, 0, -5, -8], [-1, 0, 0, -2, -3], [0, 0, 0, 0, 0]]  # a bow of the head and arm


def glow(seconds):
    """A warm breath on the ring for this long (renewed while the agent works); 0 gives the light back."""
    try:
        clock = lamp.latest("expression/state")["stamp"]   # the lamp's own clock, which the claim is timed on
    except (lamp.LampError, TypeError, KeyError):
        return                                             # a lamp (or the sim) without it: no breath
    lamp.publish("light/request", {
        "claim": {"source": "skill:plan-evening", "priority": "skill",
                  "clock_id": clock["clock_id"], "until_us": clock["at_us"] + int(seconds * 1e6)},
        "light": {"on": True, "colour": "warm", "level": 3},
        "pattern": {"kind": "breathe", "period_ms": 6000, "low": 1}})


swayed_at = 0.0


def sway():
    """A slow "hmm" of the head, at most once in 8 s."""
    global swayed_at
    if time.monotonic() - swayed_at > 8:
        swayed_at = time.monotonic()
        lamp.move(SWAY, step_ms=1000, name="plan-evening")


def show_thinking(done):
    """While the agent works: the breath, asked again every 10 s, and a sway every 20 s."""
    while not done.is_set():
        glow(12)
        sway()
        done.wait(10)
        if not done.is_set():
            glow(12)
            done.wait(10)


def on_step(step):
    """Each step the agent streams (a tool call, a reply; no words): printed, with a sway."""
    print(f"  step {step.get('n')}: {step.get('kind')} {step.get('tool') or ''}".rstrip())
    sway()


lamp.connect()
done = threading.Event()
breathing = threading.Thread(target=show_thinking, args=(done,), daemon=True)
breathing.start()
print("thinking:", TASK)
try:
    answer = lamp.think_slow(TASK, on_step=on_step, timeout=300)
except lamp.LampError as e:                          # no agent on this lamp, or it failed: nothing to say
    print("the lamp's agent could not:", e)
    answer = None
finally:
    done.set()
    breathing.join()
    glow(0)                                          # the person's light, back
if answer:
    print("answer:", answer)
    spoken = " ".join(answer.split())[:400]          # the agent's words, said as they are, never run
    said = lamp.call("voice/say", {"text": spoken, "exact": True}, timeout=120)
    print(said)
    if said.get("outcome") == "spoken":              # a nod for an answer heard, not for one refused
        lamp.move(NOD, step_ms=600, name="plan-evening")   # one name for all its moves: the body keeps 64
lamp.close()
