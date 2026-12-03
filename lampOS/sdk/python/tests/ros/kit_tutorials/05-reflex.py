import time
import lamp


def main():
    with lamp.connect(timeout=5):
        deadline = time.monotonic() + 60
        saw_empty = False
        with lamp.listen("room/presence", timeout=2, queue_size=8) as messages:
            next(messages)  # Ignore the startup value; it may be kept from before this program.
            print("Waiting for empty, then occupied (up to 60 seconds)")
            for message in messages:
                if time.monotonic() >= deadline:
                    print("No transition in the window")
                    break
                if message.get("someone") is False:
                    saw_empty = True
                elif saw_empty and message.get("someone") is True:
                    reply = lamp.call("body/mood", {"gesture": "nod"}, timeout=5)
                    if reply.get("sent") is not True:
                        raise RuntimeError("Nod request was not delivered")
                    print("One nod requested")
                    break
            else:
                raise RuntimeError("Presence stream ended before the transition")


lamp.run(main)  # Ctrl-C stops it quietly
