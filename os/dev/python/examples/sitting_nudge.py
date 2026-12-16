"""A reflex: after two hours at the desk, the lamp stretches and suggests a break.

    python sitting_nudge.py lamp-xxxx.local      (or set LAMP=lamp-xxxx.local)
"""

import sys
import time

import lamp

SIT_S = 2 * 60 * 60  # two hours at the desk
BREAK_S = 5 * 60  # five minutes away counts as a break


def main(address: str | None = None) -> None:
    with lamp.connect(address):
        since = None
        for presence in lamp.listen("room/presence"):  # {"someone": bool, "nobody_s": int, "by": "face"}
            now = time.monotonic()
            if presence["someone"]:
                if since is None:
                    since = now
                if now - since >= SIT_S:
                    try:
                        lamp.gesture("stretching")  # one of the body's own, waited for until it has played
                    except lamp.ServiceError as dropped:  # a hand on it, asleep, busy: the words still come
                        print(dropped, flush=True)
                    print(lamp.say("Two hours already. Time to stand up and stretch?"), flush=True)  # word for word: its outcome
                    since = now  # the next nudge in two more hours
            elif presence["nobody_s"] >= BREAK_S:
                since = None


if __name__ == "__main__":
    lamp.run(lambda: main(sys.argv[1] if len(sys.argv) > 1 else None))  # Ctrl-C ends it quietly
