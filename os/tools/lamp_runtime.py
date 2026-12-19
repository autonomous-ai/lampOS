"""Read-only systemd and activity evidence for lamp_check. Never return journal text."""

import hmac
import json
import re
import sqlite3
import subprocess
import time

from lamp_people import _database

AGENTS = ("hermes", "openclaw")
WINDOW = 300_000
LEGACY_VOICE = "lampos-voice.slice"


def run(*args):
    return subprocess.run(
        args,
        capture_output=True,
        text=True,
        check=True,
        timeout=20,
        env={"LC_ALL": "C", "PATH": "/usr/bin:/bin"},
    ).stdout


def private_unit(name, key):
    """Keep the template visible for renaming, tag the instance on the guest."""
    base, marker, suffix = name.partition("@")
    if not marker:
        return name
    instance, dot, kind = suffix.rpartition(".")
    if not dot or not kind:
        raise ValueError("invalid unit instance")
    if not instance:
        return name
    tag = hmac.digest(key, b"unit-instance\0" + instance.encode(), "sha256").hex()
    return f"{base}@{tag}.{kind}"


def unit_template(name):
    base, marker, suffix = name.partition("@")
    return base + "@." + suffix.rsplit(".", 1)[-1] if marker else name


def units(key, unit_map):
    def names(command, state):
        rows = run(
            "systemctl",
            command,
            "--plain",
            "--full",
            "--no-legend",
            "--no-pager",
            "--state=" + state,
        )
        return {line.split()[0] for line in rows.splitlines() if line.strip()}

    def product(names):
        return sorted(
            private_unit(n, key)
            for n in names
            if n.startswith(("lamp-", "lampos-", "lampos.", "pai-", "pai."))
        )

    # The updater ships under the same names on both sides of the rename.
    catalog = (
        set(unit_map)
        | set(unit_map.values())
        | {
            "lamp-update.service",
            "lamp-update-apply.service",
            "lamp-update-back.service",
            "lamp-update-back.timer",
        }
    )
    return {
        "enabled": product(names("list-unit-files", "enabled,enabled-runtime")),
        "active": product(names("list-units", "active")),
        "failed": sum(
            unit_template(n) in catalog for n in names("list-units", "failed")
        ),
    }


def renamed(name, mapping):
    if "@" in name:
        _, instance = name.split("@", 1)
        template = unit_template(name)
        if template in mapping:
            return mapping[template].split("@")[0] + "@" + instance
    return mapping.get(name, name)


def legacy_voice_empty(root):
    # cgroup v2 counts descendants too. Require one unambiguous populated row.
    events = root / "sys/fs/cgroup/lampos.slice" / LEGACY_VOICE / "cgroup.events"
    try:
        rows = events.read_bytes().splitlines()
    except OSError:
        return False
    return [row for row in rows if row.split()[:1] == [b"populated"]] == [
        b"populated 0"
    ]


# 21233's camera socket and its template: the rename table still maps them (it is the rename's record, and its
# replay test holds it to 21233's units), but since #10152 the move leaves them as found under their old names, as an
# update leaves any unit its build no longer carries (docs/updates.md, "A unit a build no longer carries").
LEFT_AS_FOUND = ("lamp-eyes-camera.socket", "lamp-eyes-camera@.service")
# The units the move adds, which no 21233 lamp has (the updater's catalog::ADDED), enabled and started with the
# target: never counted as extra. #10152: the eyes' camera helper, resident on the bus in place of that socket.
ADDED = ("pai-eyes-camera-helper.service",)


def compare_units(before, after, manifest):
    # The installed image keeps this pair. Only fresh images rename it.
    mapping = manifest["unit"].copy()
    mapping.pop("lamp-journal-setup.timer", None)
    mapping.pop("lamp-journal-setup.service", None)
    for name in LEFT_AS_FOUND:
        mapping.pop(name, None)
    errors = []
    for field in ("enabled", "active"):
        expected = {renamed(n, mapping) for n in before[field]}
        # A unit the move adds is never extra. It is not required here: the
        # updater's own tests hold the add (Graph::adding_unit).
        expected.update(set(ADDED) & set(after[field]))
        if field == "active":
            # The fixed updater still uses the old parent slices.
            expected.update(set(before[field]) & set(manifest["retain"]))
            if (
                LEGACY_VOICE in before[field]
                and LEGACY_VOICE in after[field]
                and after.get("legacy_voice_empty") is True
            ):
                expected.add(LEGACY_VOICE)
        actual = set(after[field])
        for label, diff in (
            ("missing", expected - actual),
            ("extra", actual - expected),
        ):
            if diff:
                errors.append(f"{field} {label} {len(diff)}")
    return errors


def answered(lines, prefix, start, now):
    """Pair a detection with a played request and its audio in the same voice process."""
    wake = None
    evidence = {}
    for row in lines:
        at = int(row["__REALTIME_TIMESTAMP"]) // 1000
        msg = row.get("MESSAGE")
        if not start <= at <= now or not isinstance(msg, str):
            continue
        unit = row.get("_SYSTEMD_UNIT")
        if unit == prefix + "-name.service" and msg.startswith(
            prefix + "-name: heard its name: score="
        ):
            wake, evidence = at, {}
        if (
            wake is None
            or not 0 <= at - wake <= 30000
            or unit != prefix + "-voice.service"
        ):
            continue
        match = re.match(
            prefix + r"-voice(?: second| provider)?: request (\d+)(.*)", msg
        )
        if not match:
            continue
        request, suffix = match.groups()
        seen = evidence.setdefault((row["_PID"], request), set())
        if suffix.startswith(
            (
                ": its answer is played: its name was heard ",
                ': its answer is played: "Hey Lamp" at the line',
                ": its answer is played: it follows the lamp's name said alone",
            )
        ):
            seen.add("play")
        if re.match(
            r" (?:piece \d+ handed to the speaker: [1-9]\d* ms of audio|first answer audio \d+ ms)",
            suffix,
        ):
            seen.add("audio")
        if len(seen) == 2:
            return True
    return False


def update_ok(folder, start, now):
    # Repeated identical results are suppressed in journald, but not here.
    events = []
    for name in ("log.jsonl.1", "log.jsonl"):
        path = folder / name
        if not path.exists():
            continue
        for line in path.read_bytes().splitlines():
            row = json.loads(line)
            if row.get("round") is True and row["at_unix_ms"] > start:
                events.append(row)
    return bool(events) and all(
        e["at_unix_ms"] <= now and e["event"] in ("up-to-date", "switched")
        for e in events
    )


def task_answers(state, boot, start, now, minimum):
    done = set()
    for task in state["tasks"]:
        dispatch = task["dispatch"]
        target = task["launch"]["target"]
        if (
            task["id"] < minimum
            or dispatch["state"] != "accepted"
            or dispatch.get("joined")
            or dispatch.get("joined_on")
            or not re.fullmatch(
                r"[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}",
                target["machine_id"],
            )
            or not task["observations"]
        ):
            continue
        latest = task["observations"][-1]
        data, observed = latest["data"], latest["observed"]
        read = task.get("read") or {}
        created = task["created"]
        if (
            created["boot_id"] == observed["boot_id"] == boot
            and start < created["monotonic_ms"] <= observed["monotonic_ms"] <= now
            and read.get("state") == "finished"
            and read.get("observation_id") == latest["id"]
            and data["state"] == "idle"
            and data["answer"].strip()
            and data["agent_id"] == dispatch["agent_id"]
        ):
            done.add(target["engine"])
    return sorted(done.intersection(AGENTS))


def read_tasks(path):
    # Use the same immutable, change-checked snapshot as the personal stores.
    with _database(path) as db:
        [(snapshot,)] = db.execute(
            "SELECT snapshot FROM state WHERE singleton=1"
        ).fetchall()
        return json.loads(snapshot)


def capture(root, phase, key, previous, unit_map):
    after = phase == "after"
    prefix = "pai" if after else "lamp"
    target = "pai.target" if after else "lampos.target"
    result = units(key, unit_map)
    if after and LEGACY_VOICE in result["active"]:
        result["legacy_voice_empty"] = legacy_voice_empty(root)
    now = time.time_ns() // 1_000_000
    uptime = time.clock_gettime_ns(time.CLOCK_BOOTTIME) // 1_000_000
    entered = (
        int(
            run(
                "systemctl",
                "show",
                target,
                "-p",
                "ActiveEnterTimestampMonotonic",
                "--value",
            )
        )
        // 1000
        if target in result["active"]
        else 0
    )
    monotonic = time.monotonic_ns() // 1_000_000
    start = now - (monotonic - entered) if 0 < entered <= monotonic else now
    result["time"] = now
    result["started"] = start < now
    result["start"] = start
    result["machine"] = hmac.digest(
        key, (root / "etc/machine-id").read_bytes().strip(), "sha256"
    ).hex()
    since = max(now - WINDOW, start)
    lines = run(
        "journalctl",
        "-b",
        "--no-pager",
        "-o",
        "json",
        "--since=@" + str(since // 1000),
        "_SYSTEMD_UNIT=" + prefix + "-name.service",
        "+",
        "_SYSTEMD_UNIT=" + prefix + "-voice.service",
    )
    result["answered"] = answered(
        map(json.loads, lines.splitlines()), prefix, since, now
    )
    folder = root / "var/lib/lampos-update"
    result["update"] = update_ok(folder, start if after else now - 1800000, now)
    result["installed"] = []
    for engine in AGENTS:
        record = folder / (engine + "-install.json")
        install = (
            json.loads(record.read_bytes())["install"] if record.exists() else "absent"
        )
        if install == "absent" and (root / "usr/local/bin" / engine).is_file():
            raise ValueError("agent without record")
        if install == "installed":
            result["installed"].append(engine)
        elif install != "absent":
            raise ValueError("incomplete installation")
    result["tasks"] = []
    if result["installed"]:
        path = root / ("var/lib/pai-tasks" if after else "var/lib/lampos-tasks")
        try:
            state = read_tasks(path / "store/tasks.sqlite3")
        except (OSError, sqlite3.Error, ValueError):
            return result
        result["store"] = hmac.digest(key, state["store_id"].encode(), "sha256").hex()
        result["next"] = state["next_task_id"]
        boot = (root / "proc/sys/kernel/random/boot_id").read_text().strip()
        lower = uptime - (now - start if after else 1800000)
        result["tasks"] = task_answers(
            state, boot, lower, uptime, previous["next"] if after and previous else 1
        )
    return result


def failures(sample, phase):
    bad = []
    if not sample["started"]:
        bad.append("target start unproven")
    if sample["failed"]:
        bad.append(f"{sample['failed']} failed product units")
    for field in ("enabled", "active"):
        if ("lampos.target" if phase == "before" else "pai.target") not in sample[
            field
        ]:
            bad.append("target not " + field)
    if not sample["answered"]:
        bad.append("no recent wake and answer audio")
    if not sample["update"]:
        bad.append("successful update round unproven")
    for name in set(sample["installed"]) - set(sample["tasks"]):
        bad.append(name + " task unproven")
    return bad


def compare(before, after, manifest):
    bad = compare_units(before, after, manifest)
    if before["machine"] != after["machine"] or after["start"] <= before["time"]:
        bad.append("same machine and new target start unproven")
    if before["installed"] != after["installed"] or before.get("store") != after.get(
        "store"
    ):
        bad.append("agent installation or task store changed")
    return bad
