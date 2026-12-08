"""Memory layer 2, short-term memory: per user_id, at most 20 items and ~800 tokens, each <= 200 chars,
dated, optionally with an expiry. One SQLite file in the service's data folder, mode 0600, so it survives restarts.
Fed in full into the system prompt at session.start (fixed for the session: it stays in the cached prefix).
Only the end-of-conversation loop changes it."""
import datetime
import os
import sqlite3
import threading

MAX_ITEMS = 20
MAX_TOKENS = 800
ITEM_CHARS = 200


def tokens(text: str) -> int:
    """A rough count (no tokenizer on this path): ~4 characters a token, at least one a word."""
    return max(len(text) // 4, len(text.split()))


class ShortTerm:
    def __init__(self, path: str):
        os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
        new = not os.path.exists(path)
        self.db = sqlite3.connect(path, check_same_thread=False, isolation_level=None)
        if new:
            os.chmod(path, 0o600)
        self.lock = threading.Lock()
        self.db.execute("CREATE TABLE IF NOT EXISTS items (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id TEXT NOT NULL, "
                        "text TEXT NOT NULL, created TEXT NOT NULL, expires TEXT)")
        self.db.execute("CREATE INDEX IF NOT EXISTS items_user ON items(user_id)")

    def items(self, user_id: str, today: datetime.date | None = None) -> list[dict]:
        today = (today or datetime.date.today()).isoformat()
        with self.lock:
            rows = self.db.execute("SELECT id, text, created, expires FROM items WHERE user_id=? AND "
                                   "(expires IS NULL OR expires >= ?) ORDER BY id", (user_id, today)).fetchall()
        return [{"id": r[0], "text": r[1], "created": r[2], "expires": r[3]} for r in rows]

    def pin(self, user_id: str, text: str, expires: str | None = None) -> dict:
        text = " ".join((text or "").split())
        if not text:
            return {"error": "empty"}
        if len(text) > ITEM_CHARS:
            return {"error": f"longer than {ITEM_CHARS} characters"}
        if expires:
            try:
                expires = datetime.date.fromisoformat(str(expires)[:10]).isoformat()
            except ValueError:
                return {"error": "expires must be a date, YYYY-MM-DD"}
        cur = self.items(user_id)
        if len(cur) >= MAX_ITEMS:
            return {"error": f"full ({MAX_ITEMS} items): unpin one first"}
        if sum(tokens(i["text"]) for i in cur) + tokens(text) > MAX_TOKENS:
            return {"error": f"full (~{MAX_TOKENS} tokens): unpin one first"}
        with self.lock:
            c = self.db.execute("INSERT INTO items (user_id, text, created, expires) VALUES (?, ?, ?, ?)",
                                (user_id, text, datetime.date.today().isoformat(), expires))
        return {"status": "pinned", "id": c.lastrowid}

    def unpin(self, user_id: str, item_id) -> dict:
        with self.lock:
            c = self.db.execute("DELETE FROM items WHERE user_id=? AND id=?", (user_id, int(item_id)))
        return {"status": "unpinned"} if c.rowcount else {"error": "no such item for this person"}

    def told(self, user_id: str, today=None, lang=None, now=None) -> str | None:
        items = self.items(user_id)
        if not items:
            return None
        from .dates import day, day_label, mark_pin_days, mark_relative
        code = getattr(lang, "code", lang) or "en"

        def line(i: dict) -> str:
            if not today:
                return f"- ({day(i['created'])}{', until ' + day(i['expires']) if i['expires'] else ''}) {i['text']}"
            try:
                written = datetime.date.fromisoformat(i["created"][:10])
            except (TypeError, ValueError):
                written = None
            # The day a pin was written with how far it is ("Mon 7 Dec, yesterday"), and its "tomorrow" read from
            # that day: a pin from 7 Dec saying "tomorrow" was told as today's or tomorrow's plan on the 8th.
            made = day_label(written, today, code) if written else day(i["created"])
            text = mark_pin_days(i["text"], today, code, now)
            if written:
                text = mark_relative(text, written, today, code)
            return f"- (written {made}{', until ' + day(i['expires']) if i['expires'] else ''}) {text}"
        lines = [line(i) for i in items]
        return ("\n\nWhat you keep in mind about this person now (your short-term memory; older things can be "
                "found with memory_search). Background only: bring an item up only when the person asks about it "
                "or it clearly fits what they just said:\n" + "\n".join(lines) + "\n")
