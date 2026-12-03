import lamp

frames = [
    [0, 0, 0, 0, 0],
    [0, 0, 3, 0, 0],
    [0, 0, 0, 0, 0],
]
with lamp.connect(timeout=5):
    reply = lamp.move(frames, step_ms=1000, name="tutorial-turn", wait=True, timeout=20)
    if reply.get("name") != "tutorial-turn" or reply.get("state") != "over":
        raise RuntimeError("The body did not report this move complete")
    print("Body reported tutorial-turn complete")
