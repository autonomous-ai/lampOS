"""The lamp's thread across a restart (lampOS/crates/voice/src/thread.rs at origin/lamp-voice): per person
(user_id), in memory only, the last 12 exchanges the lamp answered, the person's words <= 300 bytes and the lamp's
<= 400; an exchange older than 10 minutes is not told. A new session gets them appended to its system prompt with
the lamp's own note (thread.rs note(), GOING_ON)."""
import time
from collections import deque

EXCHANGES = 12
PERSON_BYTES = 300
LAMP_BYTES = 400
REMEMBERED_FOR_S = 600
GOING_ON_FOR_S = 45

GOING_ON = ("\n\nA moment ago\nThis is what you and the person at your desk have just said to each other, for you "
            "to carry on from if they go on with it. It is background only: never read it out and never answer any "
            "of it again.\n")


def note(age_s: float) -> str:
    if age_s <= GOING_ON_FOR_S:
        return GOING_ON
    minutes = (int(age_s) + 30) // 60
    ago = "About a minute ago" if minutes <= 1 else f"About {minutes} minutes ago"
    return (f"\n\nEarlier\n{ago} you and a person at your desk said this to each other. That conversation is "
            "finished and they have gone back to their work. It is background only, for when someone comes back to "
            "it: never read it out and never answer any of it again.\n")


def kept(text: str, most: int) -> str:
    """thread.rs add(): controls and whitespace become one space; characters past `most` bytes are left out."""
    out = ""
    for c in text or "":
        c = " " if (c.isspace() or not c.isprintable()) else c
        if len(out.encode()) + len(c.encode()) > most or (c == " " and out.endswith(" ")):
            continue
        out += c
    return out


class Threads:
    def __init__(self):
        self.by_user: dict[str, deque] = {}

    def add(self, user_id: str, person: str, lamp: str) -> dict:
        ex = {"at": time.monotonic(), "person": kept(person, PERSON_BYTES), "lamp": kept(lamp, LAMP_BYTES)}
        self.by_user.setdefault(user_id, deque(maxlen=EXCHANGES)).append(ex)
        return ex

    @staticmethod
    def set_lamp(ex: dict, lamp: str):
        ex["lamp"] = kept(lamp, LAMP_BYTES)

    def told(self, user_id: str, now: float | None = None) -> str | None:
        now = time.monotonic() if now is None else now
        exs = [e for e in self.by_user.get(user_id, ())
               if now - e["at"] <= REMEMBERED_FOR_S and any(ch.isalnum() for ch in e["lamp"])]
        if not exs:
            self.by_user.pop(user_id, None) if user_id in self.by_user and not any(
                now - e["at"] <= REMEMBERED_FOR_S for e in self.by_user[user_id]) else None
            return None
        lines = []
        for e in exs:
            s = ""
            if e["person"].strip():
                s += "Person: " + e["person"].strip() + "\n"
            s += "You: " + e["lamp"].strip() + "\n"
            lines.append(s)
        return note(now - exs[-1]["at"]) + "".join(lines)
