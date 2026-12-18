"""The same demo with the REAL model (~/brain-test/.env, read in place). Usage: real_demo.py <sim-port> <panel-port> [lead-s]
The model chooses everything; this only plays the room: presence goes away, then someone comes back."""
import sys, threading, time
import pai
import brain, slow

GOAL = ("Goal: get one short tip for resting tired eyes at a desk from your slow helper, and say it aloud once to whoever is "
        "at the desk. Nobody is at the desk now, so do not speak yet. Do not explore the API; everything you need is in your "
        "instructions. Start now, in this single answer, with three tool calls IN THIS ORDER (a message sent before a watch is "
        "subscribed is lost): (1) watch named \"tip\" on agent/update that emits the tip's text as important when its kind is "
        "final; (2) watch named \"desk\" on room/presence that emits important when someone comes back (false to true); "
        "(3) run: publish the question to agent/task. "
        "Then, when you are woken: if you have the tip and someone is at the desk, say it with voice/say; if only one of "
        "the two has happened, wait.")


def drive(lamp, away_s=30):
    """The room: nobody is at the desk for a while (said again every 2 s: the sim's own scene says someone is there),
    then someone comes back."""
    t0 = time.time()
    while time.time() - t0 < away_s:
        lamp.publish("room/presence", {"someone": False, "nobody_s": int(time.time() - t0) + 30, "by": "face"}, latest=True)
        time.sleep(2)
    while True:
        lamp.publish("room/presence", {"someone": True, "nobody_s": 0, "by": "face"}, latest=True)
        time.sleep(2)


if __name__ == "__main__":
    port, pport = int(sys.argv[1]), int(sys.argv[2])
    log = brain.Log(str(brain.HERE / "events.jsonl"))
    brain.start_panel(log, type("A", (), {"panel_port": pport, "sim_port": port})())
    time.sleep(float(sys.argv[3]) if len(sys.argv) > 3 else 0)
    room = pai.connect("127.0.0.1", port)
    model = brain.OpenAIModel()
    b = brain.Brain(model, port, log)
    slow.Slow(port, model, log, b.spend, brain.SECRETS.scrub, b.receivers)
    b.services[slow.TASK] = ["slow brain"]
    time.sleep(2)
    threading.Thread(target=drive, args=(room,), daemon=True).start()  # the away period starts now
    try:
        b.loop(GOAL, idle_s=60)
    finally:
        b.shutdown()
    print("model calls:", b.calls, "of", brain.MAX_CALLS)
