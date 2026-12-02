"""See you: when you stand up to leave after a long sitting, the lamp turns your way and says one warm
line that fits the moment (the hour, how long you sat, the air), written by think fast. Once in a while,
never chatter. Try it at once with: python main.py --now"""
import sys
import time

import lamp

lamp.connect()
said_at = -1e9
departures = [{"sitting_s": 50 * 60, "side": "left"}] if "--now" in sys.argv else lamp.listen("room/stood_up")
for left in departures:                              # someone at the desk stood up and left
    minutes = left.get("sitting_s", 0) // 60
    if minutes < 30 or time.monotonic() - said_at < 2 * 3600:
        continue                                     # a short sitting, or a goodbye said lately
    air = (lamp.latest("air/state") or {}).get("feel", "fine")
    try:
        line = lamp.think_fast(
            f"It is {time.strftime('%H:%M')}. Someone is leaving their desk after {minutes} minutes there, and "
            f"the air feels {air}. Say one warm goodbye that fits, under ten words. Mention the air only if stuffy.",
            system="You are a small desk lamp. You speak rarely, warmly and briefly. No emoji, no quotes.", timeout=5)
        line = line.strip().splitlines()[0].strip('"')[:150]
    except lamp.LampError:                           # no think fast on this lamp, or too slow: a plain goodbye
        line = "See you later."
    yaw = {"left": -12, "right": 12}.get(left.get("side"), 0)       # toward the side they went
    lamp.move([[0, 0, 0, 0, 0], [0, 0, yaw, 0, 0], [-5, 0, yaw, 0, 0], [0, 0, yaw, 0, 0], [0, 0, 0, 0, 0]],
              step_ms=800, name="see-you")                    # a look their way, and a small nod
    print(line, lamp.call("voice/say", {"text": line, "exact": True, "quiet": True, "expires_in_ms": 8000}))
    said_at = time.monotonic()
