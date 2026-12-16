"""A reflex: after two hours at the desk, the lamp stretches and suggests a break.

    python sitting_nudge.py lamp-xxxx.local      (or set ROBOT=lamp-xxxx.local)
"""

import sys
import time

import pai

SIT_S = 2 * 60 * 60  # two hours at the desk
BREAK_S = 5 * 60  # five minutes away counts as a break


def main(address: str | None = None) -> None:
    with pai.connect(address):
        since = None
        for presence in pai.listen("room/presence"):  # {"someone": bool, "nobody_s": int, "by": "face"}
            now = time.monotonic()
            if presence["someone"]:
                if since is None:
                    since = now
                if now - since >= SIT_S:
                    try:
                        pai.gesture("stretching")  # one of the body's own, waited for until it has played
                    except pai.ServiceError as dropped:  # a hand on it, asleep, busy: the words still come
                        print(dropped, flush=True)
                    print(pai.say("Two hours already. Time to stand up and stretch?"), flush=True)  # word for word: its outcome
                    since = now  # the next nudge in two more hours
            elif presence["nobody_s"] >= BREAK_S:
                since = None


if __name__ == "__main__":
    pai.run(lambda: main(sys.argv[1] if len(sys.argv) > 1 else None))  # Ctrl-C ends it quietly
