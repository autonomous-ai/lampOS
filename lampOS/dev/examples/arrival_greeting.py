# Greet once after observed absence and three seconds of face-backed presence.
# Topic: room/presence; services: think/fast, voice/say.
# Run: python arrival_greeting.py [address]; or set LAMP.
from concurrent.futures import ThreadPoolExecutor
import sys
import time
import unicodedata

import lamp


def main(address=None):
    armed, since, previous, pending, dropped = False, None, None, None, 0
    try:
        with lamp.connect(address):
            with lamp.listen("room/presence", timeout=3, queue_size=1) as messages, ThreadPoolExecutor(max_workers=1) as worker:
                next(messages, None)  # Never infer arrival from the startup snapshot.
                for message in messages:
                    now = time.monotonic()
                    gap = messages.dropped != dropped or (previous is not None and now - previous >= 3)
                    previous, dropped = now, messages.dropped
                    if gap:
                        armed, since = False, None
                    present = isinstance(message, dict) and message.get("someone") is True and message.get("by") == "face"
                    if pending is not None:
                        if gap or not present or now - requested > 5:
                            print("Greeting opportunity ended; no speech submitted.")
                            return
                        if not pending.done():
                            continue
                        text = pending.result()
                        if not isinstance(text, str) or not text.strip():
                            return
                        if len(text.encode("utf-8")) > 900 or any(unicodedata.category(c) == "Cc" for c in text):
                            raise ValueError("Greeting must be at most 900 UTF-8 bytes with no control characters")
                        reply = lamp.call("voice/say", {"skill": "kit-demo", "text": text, "exact": True,
                                          "quiet": True, "expires_in_ms": 5000}, timeout=30)
                        print("voice/say:", reply)
                        if not isinstance(reply, dict) or reply.get("outcome") != "spoken" or reply.get("error"):
                            raise RuntimeError(f"Greeting was not spoken: {reply!r}")
                        return reply
                    if not isinstance(message, dict) or type(message.get("someone")) is not bool:
                        armed, since = False, None
                    elif message["someone"] is False:
                        armed, since = True, None
                    elif not present:
                        armed, since = False, None
                    elif armed:
                        since = now if since is None else since
                        if now - since >= 3:  # Intentional dwell; model deadline begins here.
                            requested = now
                            pending = worker.submit(lamp.think_fast, "Write one short, friendly greeting line, under 900 UTF-8 bytes. No name or explanation.", timeout=5)
    except (TimeoutError, KeyboardInterrupt):
        print("Stopped; presence is unknown or a request timed out. Remote work/speech may continue.")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else None)
