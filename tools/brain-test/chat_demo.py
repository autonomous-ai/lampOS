"""The real model as a conversational living lamp. Usage: chat_demo.py <sim-port> <panel-port> [lead-s]
No microphone: the person's lines are TYPED IN here and published as voice/heard {"text", "finished": true}, the sim's own
topic for a heard sentence. The model chooses everything else (watches, the slow helper, speech, body, light)."""
import os, sys, threading, time
import pai
import brain, slow, speechtap

LINES = [(30, "Hey lamp, how are you today?"), (62, "What is the tallest mountain in the world?"), (100, "Tell me a joke.")]
GOAL = ("Goal: chat with the person at the desk. You are a living lamp, friendly and brief. Start now, in this single answer, "
        "with ONE watch named \"ears\" on voice/heard that emits {\"said\": text} as important=True for every message whose "
        "finished is true and whose text is not empty. Do not explore the API; everything you need is in your instructions. "
        "Then, whenever you are woken by something the person said: answer in one or two short sentences with voice/say, and "
        "ALWAYS with your body and light moving at the same time (a gesture, your own lamp.move, or a light colour that fits what "
        "you say: playful, curious, warm). For a factual question, ask your slow helper (publish to agent/task, with a watch on "
        "agent/update for its final answer) and then say what it answered. A casual remark or a joke you answer yourself, at once, "
        "with feeling. Never say more than a sentence or two.")


def typed_in(port, t0):
    lamp = pai.connect("127.0.0.1", port)
    for at, text in LINES:
        time.sleep(max(0, t0 + at - time.time()))
        lamp.publish("voice/heard", {"text": text, "finished": True})
        print(f"typed in at {at}s: {text}", flush=True)
    time.sleep(2)


if __name__ == "__main__":
    port, pport = int(sys.argv[1]), int(sys.argv[2])
    log = brain.Log(str(brain.HERE / "events.jsonl"))
    brain.start_panel(log, type("A", (), {"panel_port": pport, "sim_port": port})())
    time.sleep(float(sys.argv[3]) if len(sys.argv) > 3 else 0)
    model = brain.OpenAIModel()
    b = brain.Brain(model, port, log)
    slow.Slow(port, model, log, b.spend, brain.SECRETS.scrub, b.receivers)
    b.services[slow.TASK] = ["slow brain"]
    tap = speechtap.SpeechTap(port, log, str(brain.HERE / "speech.json")) if os.environ.get("SPEECH_TAP") else None
    threading.Thread(target=typed_in, args=(port, time.time()), daemon=True).start()
    try:
        b.loop(GOAL, idle_s=45)
    finally:
        b.shutdown()
        if tap:
            tap.close()
    print("model calls:", b.calls, "of", brain.MAX_CALLS)
