# One stretch invitation after observed presence (a proxy, not posture).
# Topic: room/presence; services: body/mood, voice/say.
# Run: python sitting_nudge.py [address] [--minutes 50]; or set ROBOT.
import argparse
import math
import time

import pai

HELD_S = 20  # someone ends 3.5 or 5 s after the last sight once the room is seen empty; a leaving waits 20 s


def present(message, held):
    """Someone at the lamp, held through a pause: a leaving is nobody_s 20 or more."""
    if not isinstance(message, dict):
        return False
    nobody_s = message.get("nobody_s")
    return message.get("someone") is True or (held and isinstance(nobody_s, int) and nobody_s < HELD_S)


def main(address=None, minutes=50):
    if not math.isfinite(minutes) or minutes <= 0:
        raise ValueError("minutes must be finite and positive")
    since = previous = None
    dropped = 0
    try:
        with pai.connect(address):
            with pai.listen("room/presence", timeout=3, queue_size=1) as messages:
                next(messages, None)  # Retained startup state is not elapsed presence.
                for message in messages:
                    now = time.monotonic()
                    if messages.dropped != dropped or (previous is not None and now - previous >= 3):
                        since = None
                    previous, dropped = now, messages.dropped
                    if not present(message, since is not None):
                        since = None
                        continue
                    since = now if since is None else since
                    if now - since < minutes * 60:
                        continue
                    body = pai.call("body/mood", {"gesture": "nod", "source": "skill:kit-demo",
                                                 "priority": "skill", "lively": False}, timeout=3)
                    print("body/mood:", body)  # sent means dispatch, not motion completion.
                    if not isinstance(body, dict) or body.get("sent") is not True or body.get("error"):
                        raise RuntimeError(f"Nod was not sent: {body!r}")
                    fresh = next(messages, None)  # Recheck after the possibly slow nod reply.
                    if (messages.dropped != dropped or time.monotonic() - previous >= 3
                            or not present(fresh, True)):
                        print("Presence changed or became unknown; no speech submitted.")
                        return
                    reply = pai.call("voice/say", {"skill": "kit-demo", "text": "How about a quick stretch?",
                                      "exact": True, "quiet": True, "expires_in_ms": 20000}, timeout=30)
                    print("voice/say:", reply)
                    if not isinstance(reply, dict) or reply.get("outcome") != "spoken" or reply.get("error"):
                        raise RuntimeError(f"Stretch invitation was not spoken: {reply!r}")
                    return reply  # One nudge per explicit run; no independent repeating policy.
    except (TimeoutError, KeyboardInterrupt):
        print("Stopped; missing presence is unknown. Any submitted remote speech may continue.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Presence proxy demo; default threshold is 50 minutes.")
    parser.add_argument("address", nargs="?")
    parser.add_argument("--minutes", type=float, default=50, help="continuous observed presence minutes (default: 50)")
    args = parser.parse_args()
    main(args.address, args.minutes)
