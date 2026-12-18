"""The scripted demo on a running `pai sim`: no model, no key. A stand-in model returns the tool calls a
real one would: one watch that crashes once and is fixed, a presence watch that waits for someone to be
back at the desk, then speaks. Usage: demo.py <sim-port>"""
import sys, threading, time
import pai
import brain
import slow

DESK = '''
state = {"was": None}
def on(m):
    here = bool(m.get("someone"))
    if here and state["was"] is False:
        emit({"someone_back": True, "after_s": 0}, important=True)
    state["was"] = here
lamp.subscribe("room/presence", on)
import time
time.sleep(100)
'''
TICK_BAD = '''
def tick(m):
    emit({"voice": m.get("text")}, important=False)
lamp.subscribe("voice/heard", tick)
print(undefined_name_here)
'''
TICK_OK = '''
def tick(m):
    emit({"voice": m.get("text")}, important=False)
lamp.subscribe("voice/heard", tick)
import time
time.sleep(100)
'''
SLOW_WATCH = '''
def upd(m):
    if m.get("kind") != "idle":
        emit(m, important=(m.get("kind") == "final"))
lamp.subscribe("agent/update", upd)
import time
time.sleep(100)
'''
ASK = '''lamp.publish("agent/task", {"id": "w1", "text": "What is the weather like today?"})'''
SAY = '''lamp.call("voice/say", {"text": "Welcome back. The weather update you asked for is ready: sunny and mild."})'''

steps = [
    lambda w: ("Ask the slow brain, watch its updates, and watch for presence; a side watch too.",
               [("watch", {"name": "desk", "code": DESK}), ("watch", {"name": "ticker", "code": TICK_BAD}),
                ("watch", {"name": "slow", "code": SLOW_WATCH}), ("run", {"code": ASK})]),
    lambda w: ("The ticker crashed on a typo; re-creating it fixed.", [("watch", {"name": "ticker", "code": TICK_OK})]),
    lambda w: ("The slow result is ready but nobody is at the desk: I wait for them (the desk watch is already on).", []),
    lambda w: ("Someone is back, so I speak now.", [("run", {"code": SAY})]),
]


def drive(port):
    lamp = pai.connect("127.0.0.1", port)
    time.sleep(5)
    lamp.publish("room/presence", {"someone": False, "nobody_s": 30, "by": "face"}, latest=True)
    time.sleep(10)
    lamp.publish("room/presence", {"someone": True, "nobody_s": 0, "by": "face"}, latest=True)


if __name__ == "__main__":
    port = int(sys.argv[1])
    log = brain.Log(str(brain.HERE / "events.jsonl"))
    if len(sys.argv) > 2:  # demo.py <sim-port> <panel-port>
        import argparse
        brain.start_panel(log, argparse.Namespace(panel_port=int(sys.argv[2]), sim_port=port))
        time.sleep(float(sys.argv[3]) if len(sys.argv) > 3 else 0)
    b = brain.Brain(brain.FakeModel(steps), port, log)
    class SlowAnswer:  # the slow brain's model, scripted
        def chat(self, messages):
            time.sleep(5)
            return {"content": "It is sunny and mild today."}
    s = slow.Slow(port, SlowAnswer(), log, b.spend, brain.SECRETS.scrub, b.receivers)
    b.services[slow.TASK] = ["slow brain"]
    time.sleep(2)  # the service's topics are up before the brain asks
    threading.Thread(target=drive, args=(port,), daemon=True).start()
    try:
        b.loop("Goal: greet whoever is back at the desk. Nobody is there now.", idle_s=45)
    finally:
        b.shutdown()
    print("calls:", b.calls)
