"""Private half of Fifth's lamp_check. Run on the guest with python3 -B.

Only counts, keyed comparison tags and audio state leave the guest. The host
supplies a new random key for each pair. Never print a receipt or its key.
"""

import hashlib
import hmac
import json
import math
import re
import sqlite3
import stat
import time
from contextlib import closing, contextmanager
from pathlib import Path


def _require(ok):
    if not ok:
        raise ValueError("invalid or unavailable lamp state")


def _stat(path):
    # Refuse links, including a dangling ancestor masquerading as missing data.
    for part in (*reversed(path.parents), path):
        try:
            info = part.lstat()
        except FileNotFoundError:
            return None
        _require(
            stat.S_ISDIR(info.st_mode) or (part == path and stat.S_ISREG(info.st_mode))
        )
    return info


def _read(path, limit=262144):
    info = _stat(path)
    _require(info and stat.S_ISREG(info.st_mode) and info.st_size <= limit)
    with path.open("rb") as stream:
        raw = stream.read(limit + 1)
    _require(len(raw) == info.st_size)
    return raw


def _tag(key, label, data):
    return hmac.digest(key, label.encode() + b"\0" + data, "sha256").hex()


def _stamp(path):
    for suffix in ("-journal", "-wal", "-shm"):
        _require(_stat(Path(str(path) + suffix)) is None)
    st = _stat(path)
    _require(st and stat.S_ISREG(st.st_mode) and st.st_size)
    return st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns, st.st_ctime_ns


@contextmanager
def _database(path):
    # Memory uses DELETE journals. Never create a lock, sidecar or temp file.
    # Reject an overlapping writer rather than trusting an immutable stale read.
    start = _stamp(path)
    with closing(
        sqlite3.connect(path.as_uri() + "?mode=ro&immutable=1", uri=True)
    ) as db:
        db.executescript(
            "PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;"
        )
        _require(db.execute("PRAGMA quick_check(1)").fetchone() == ("ok",))
        _require(db.execute("PRAGMA foreign_key_check").fetchone() is None)
        yield db
    _require(_stamp(path) == start)


def _memory(root, account):
    path = root / "memory-days.sqlite3"
    with _database(path) as db:
        for (person,) in db.execute("SELECT person FROM people"):
            account(person)["days"] = 1
        for person, kind, active, count in db.execute(
            "SELECT person,kind,active,count(*) FROM entries GROUP BY person,kind,active"
        ):
            _require(kind in ("kept", "exchange", "observation") and active in (0, 1))
            row = account(person)
            _require("days" in row)
            row[kind if active else "inactive_" + kind] = count

    # Keep import files and tier copies separate from the authoritative counts.
    for folder in root.iterdir():
        if not stat.S_ISDIR(_stat(folder).st_mode) or folder.name == "memory-tiers.d":
            continue
        for path in folder.iterdir():
            if path.name == "kept.jsonl" or path.match("journal-*.jsonl"):
                row = account(folder.name)
                kind = "legacy_kept" if path.name == "kept.jsonl" else "legacy_exchange"
                row.setdefault(kind, 0)
                for line in _read(path, 64 << 20).splitlines():
                    if line.strip():
                        _require(isinstance(json.loads(line), dict))
                        row[kind] += 1

    tiers = root / "memory-tiers.d"
    if _stat(tiers):
        for path in tiers.iterdir():
            if path.suffix != ".sqlite3":
                continue
            with _database(path) as db:
                if path.name == "mirror.sqlite3":
                    for table in ("map", "nights"):
                        for scope, count in db.execute(
                            f"SELECT scope,count(*) FROM {table} GROUP BY scope"
                        ):
                            account(scope)["mirror_" + table] = count
                    continue
                _require(
                    db.execute("SELECT owner FROM meta WHERE one=1").fetchall()
                    == [(path.stem,)]
                )
                row = account(path.stem)
                row["tier_records"] = db.execute(
                    "SELECT count(*) FROM records"
                ).fetchone()[0]
                row["tier_facts"] = db.execute(
                    "SELECT count(*) FROM facts WHERE active=1"
                ).fetchone()[0]


def _gallery(eyes, account, key):
    gallery = eyes / "people.json"
    if _stat(gallery):
        data = json.loads(_read(gallery))
        people = data["people"]
        _require(
            data["version"] == 1 and isinstance(people, list) and len(people) <= 20
        )
        # Reserve stable IDs before allocating legacy names (msgs::known).
        ids = [p["id"] for p in people if p.get("id") is not None]
        taken = set(ids)
        _require(len(ids) == len(taken))
        for person in people:
            owner = person.get("id")
            if owner is None:
                base = (
                    "p-"
                    + hashlib.sha256(
                        person["name"].strip().lower().encode()
                    ).hexdigest()[:16]
                )
                owner = base
                n = 2
                while owner in taken:
                    owner = f"{base}-{n}"
                    n += 1
                taken.add(owner)
            _require(re.fullmatch(r"p-[a-f0-9]{16}(-[0-9]{1,3})?", owner))
            prints = person["prints"]
            _require(isinstance(prints, list) and 1 <= len(prints) <= 5)
            for vector in prints:
                _require(
                    isinstance(vector, list)
                    and len(vector) == 128
                    and all(map(math.isfinite, vector))
                )
            row = account(owner)
            row["faces"] = len(prints)
            row["face_tag"] = _tag(key, "face:" + owner, json.dumps(prints).encode())
    voice = eyes / "owner-voice.json"
    if _stat(voice):
        raw = _read(voice)
        record = json.loads(raw)
        vector = record.get("print", [])
        _require(isinstance(vector, list) and all(map(math.isfinite, vector)))
        _require(record.get("declined", False) is (not vector))
        row = account(record["owner"])
        row["voice_prints"] = int(bool(vector))
        row["voice_tag"] = _tag(key, "owner-voice", raw)
    return bool(_stat(gallery))


def _settings(root, old, key):
    # Personal choices in update/src/private_stores.rs. Never read providers,
    # credentials or session logs. Auto-update remains at its old path.
    config = root / ("etc/lampOS" if old else "etc/pai")
    state = root / ("var/lib/lampOS" if old else "var/lib/pai")
    unit = "lamp" if old else "pai"
    files = {
        name: config / name
        for name in (
            "person/name",
            "person/place",
            "setup/display-name",
            "setup/voice",
            "setup/character",
            "setup/energy",
            "setup/language",
            "setup/quiet-hours",
            "setup/reports.json",
            "zone.env",
            "sysstat-on",
        )
    }
    files["auto-update"] = root / "etc/lampOS/setup/auto-update-off"
    for name in (
        "light/person.json",
        "light/privacy.json",
        "consent/room-sounds.json",
        "consent/face-expressions.json",
        "consent/seen-activity.json",
        "consent/app-revs.json",
        "consent/seen-activity-mark.json",
    ):
        files[name] = state / name
    for name in (
        "control.service.d/developer.conf",
        "control.service.d/agent.conf",
        "peek.service.d/monitor.conf",
        "cmedia-speaker.service.d/zzz-loudness-boost.conf",
    ):
        files[name] = root / "etc/systemd/system" / (unit + "-" + name)
    result = {}
    for name, path in files.items():
        if _stat(path):
            raw = _read(path)
            if name == "zone.env" or ".service.d/" in name:
                raw = raw.replace(b"LAMP_", b"PAI_")
            result[name] = _tag(key, name, raw)
    return result


def _latest(root, topic, source, lifetime=None):
    # The renamed bus still uses the physical lampos-bus root (pai.conf).
    header, body = _read(root / "run/lampos-bus" / topic / "latest").split(b"\n", 1)
    meta = json.loads(header)
    _require(
        meta["topic"] == topic
        and meta["source"] == source
        and meta["enc"] == "json"
        and meta["kind"] == "latest"
    )
    if lifetime is not None:
        age = time.time_ns() // 1000000 - meta["at_unix_ms"]
        _require(0 <= age <= lifetime)
    return json.loads(body)


def _audio(root, old):
    saved = (
        root
        / ("var/lib/lampos-output-caps" if old else "var/lib/pai-output-caps")
        / "kept-volume"
    )
    kept = int(_read(saved, 16)) if _stat(saved) else None
    _require(kept is None or 1 <= kept <= 100)
    speaker = _latest(root, "speaker/volume", "actions")
    level = speaker["volume"]
    _require(
        type(level) is int and 0 <= level <= 100 and speaker["muted"] is (level == 0)
    )
    mute = _latest(root, "voice/mute", "voice", 3000)
    _require(type(mute["muted"]) is bool and type(mute.get("control", False)) is bool)
    _require(mute.get("reason") in (None, "sleep"))
    _require(mute.get("muted_by") in (None, "sleep", "button", "restart_guard"))
    record = (
        root / ("var/lib/lampOS" if old else "var/lib/pai") / "voice/mute/record.json"
    )
    durable = None
    if _stat(record):
        value = json.loads(_read(record))
        _require(
            type(value["muted"]) is bool and value.get("reason") in (None, "sleep")
        )
        durable = [value["muted"], value.get("reason")]
    privacy = _latest(root, "voice/privacy", "voice", 50)
    physical = privacy.get("physical_muted")
    if privacy.get("no_slide") is True:
        _require(physical is None)
        physical = "no slide"
    else:
        _require(type(physical) is bool)
    return {
        "saved_mute": durable,
        "volume": level,
        "kept_volume": kept,
        "muted": mute["muted"],
        "physical": physical,
        "mute_reason": mute.get("reason"),
        "muted_by": mute.get("muted_by"),
        "control": mute.get("control", False),
    }


def capture(root: Path, phase: str, key: bytes) -> dict:
    """Capture one side. Fail closed without propagating private exception text."""
    stage = "input"
    try:
        _require(
            phase in ("before", "after") and isinstance(key, bytes) and len(key) == 32
        )
        root = Path(root).absolute()
        old = phase == "before"
        prefix = "lampos-" if old else "pai-"
        people = {}

        def account(owner):
            _require(re.fullmatch("[a-z0-9_-]{1,32}", owner))
            return people.setdefault(_tag(key, "person", owner.encode()), {})

        stage = "memory"
        _memory(root / "var/lib" / (prefix + "memory"), account)
        stage = "faces and voice"
        gallery = _gallery(root / "var/lib" / (prefix + "eyes"), account, key)
        stage = "settings"
        settings = _settings(root, old, key)
        stage = "mute and volume"
        audio = _audio(root, old)
        return {
            "phase": phase,
            "pair": _tag(key, "pair", b""),
            "people": people,
            "gallery": gallery,
            "settings": settings,
            "audio": audio,
        }
    except Exception:  # noqa: BLE001 - never disclose personal data in a diagnostic
        return {"error": stage}


def compare(before: dict, after: dict) -> list[str]:
    """Only fixed diagnostic labels may be shown in the operator's report."""
    for snap in (before, after):
        if isinstance(snap, dict) and snap.get("error") in (
            "input",
            "memory",
            "faces and voice",
            "settings",
            "mute and volume",
        ):
            return ["cannot verify " + snap["error"]]
    fields = ("pair", "people", "gallery", "settings", "audio")
    if (
        not isinstance(before, dict)
        or not isinstance(after, dict)
        or before.get("phase") not in ("before", "after")
        or (
            before is not after
            and (before["phase"], after.get("phase")) != ("before", "after")
        )
        or any(k not in snap for snap in (before, after) for k in fields)
    ):
        return ["missing or invalid personal state receipt"]
    return [
        label + " changed"
        for name, label in (
            ("pair", "capture key"),
            ("people", "per-person memory or prints"),
            ("gallery", "face gallery presence"),
            ("settings", "personal settings"),
            ("audio", "mute or volume"),
        )
        if before[name] != after[name]
    ]
