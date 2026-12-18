"""Case 7's four per-cut checks (#10966, PM 20:45) from read-only offline evidence.

`mute ROOT OUT` reads only the mute records of a powered-down guest mounted
read-only and keeps their fields in a private 0600 file. `check` takes the
parent capture and two `guest_inventory.py` reports (the ordinary-boot control
and one recovered cut before any retry), the two private mute files and the
SHA-256 of the signed build's updater executable. It prints counts only:

1. mute: the legacy record's `muted` and `reason` equal the parent's. A changed
   `clock_id` or `through_us` is the rebase every boot does and is counted.
2. updater: each changed or added regular file in the legacy updater chain has
   the signed updater's digest, root ownership and mode 0755. Its `.prev` copy
   holds the parent's executable bytes.
3. memory: the only differing tables are the FTS5 search index's own tables.
4. additions: every path the cut has and the ordinary boot lacks is classified
   by prefix. Logs, the lamp's event journal, caches, temporary files, CLI
   data, Tasks runtime and Harness's own client folder, the update state and
   the new build's own program and Tasks folders pass. So do what every boot
   writes, judged against the ordinary boot: Voice's per-start session folder
   (its `metadata` folder and files only, a new id, and only when the ordinary
   boot wrote one too), new-layout state folders holding no file, a legacy
   store folder the return made back with nothing inside, a zero-byte timer
   stamp of a new product timer, and the Tasks root's `targets.json` with its
   `.from-machines` mark, which both builds write from the person's Harness
   machines (`serve --targets-from-machines`). People's
   data and settings (every private store of the rename, old and new names)
   and the old layout's units and binaries block. Anything else needs review
   and is not cleared.

Paths outside the pass classes go to the private file only. Never print a path
or a value from a guest.
"""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import stat

FIELDS = {"version", "clock_id", "muted", "through_us", "reason"}
MUTE = {
    "legacy": "var/lib/lampOS/voice/mute/record.json",
    "renamed": "var/lib/pai/voice/mute/record.json",
}
MEMORY = ("var/lib/lampos-memory/memory-days.sqlite3", "var/lib/pai-memory/memory-days.sqlite3")
# FTS5 keeps its index in these shadow tables. `search` itself and
# `search_content` hold the indexed text and are compared like any table.
INDEX_TABLES = {"table:search_data", "table:search_idx", "table:search_docsize"}
UPDATER = "usr/local/lib/lampos/lamp-update-back"
UPDATER_PREV = UPDATER + ".prev"
UPDATER_DIR = "usr/local/lib/lampos/"

# os/crates/update/src/private_stores.rs STORES at 8c118986ef, both names.
STATE = ("actions", "locks", "memory", "eyes", "seen", "policy", "peek", "schedule", "tasks",
         "skills-state", "cloud", "services", "control", "bridge", "apps-state",
         "apps-staging", "output-caps", "body", "agents", "hermes", "hermes.old",
         "hermes.new", "hermes-gateway", "openclaw", "openclaw.old", "openclaw.next",
         "openclaw.interrupted", "openclaw.interrupted-id", "codex", "claude",
         "setup/done", "setup/first-update")
DATA = ("voice", "light", "consent", "skills", "skills-dev", "selftest")
ETC = ("body/lamp.env", "person", "voice", "policy/jev.key", "skills/store.env", "zone.env",
       "setup/backend.json", "setup/display-name", "setup/voice", "setup/character",
       "setup/energy", "setup/language", "setup/quiet-hours", "setup/reports.json",
       "setup/wifi-setup.json", "sysstat-on", "skills/store-key.pub", "robot.toml", "ROBOT.md")
STORES = tuple(
    [f"var/lib/{side}-{name}" for side in ("lampos", "pai") for name in STATE]
    + [f"var/lib/{side}/{name}" for side in ("lampOS", "pai") for name in DATA]
    + [f"etc/{side}/{name}" for side in ("lampOS", "pai") for name in ETC]
    + ["opt/lampOS/apps", "opt/pai/apps", "etc/lampos/decisions.key", "etc/pai/decisions.key",
       "var/lib/private"])
SETTINGS_ROOTS = ("etc/lampOS", "etc/lampos", "etc/pai")
TASKS = ("var/lib/lampos-tasks/", "var/lib/pai-tasks/")
TASKS_PASS = (".harness/runtime", ".harness/cli/data")
# lamp-voice serve writes one folder per start, sessions/${INVOCATION_ID},
# holding `metadata` and its logs (deploy/product/lamp-voice.service).
SESSIONS = ("var/lib/lampOS/voice/sessions/", "var/lib/pai/voice/sessions/")
# The image's own event journal: timer, shutdown and fault hooks (private_stores.rs).
JOURNALS = ("var/lib/lamp-journal", "var/lib/pai-journal")
NEW_STATE = ("var/lib/pai-", "var/lib/pai/")
LEGACY_STATE = ("var/lib/lampos-", "var/lib/lampOS/")
# `serve --targets-from-machines` in both builds' Tasks unit writes these two
# at the Tasks root: targets from the person's Harness machines and the mark
# naming its own digest, so a hand-written file is never touched (runtime.rs).
TARGETS = ("targets.json", "targets.json.from-machines")
TIMER_STAMPS = "var/lib/systemd/timers/stamp-pai-"
EMPTY = hashlib.sha256(b"").hexdigest()


def require(ok):
    if not ok:
        raise ValueError("invalid offline evidence")


def under(name, root):
    return name == root or name.startswith(root + "/")


def save(path, data):
    # Never replace evidence or follow an output link.
    with os.fdopen(os.open(path, os.O_CREAT | os.O_EXCL | os.O_WRONLY | os.O_NOFOLLOW, 0o600),
                   "w") as out:
        json.dump(data, out, sort_keys=True, separators=(",", ":"))
        out.flush()
        os.fsync(out.fileno())


def load_private(path):
    meta = path.lstat()
    require(stat.S_ISREG(meta.st_mode) and not meta.st_mode & 0o077)
    return json.loads(path.read_bytes())


def mute_record(root, rel):
    """The fields of one mute record, or None when absent. Never follows a link."""
    path = root / rel
    try:
        meta = path.lstat()
    except FileNotFoundError:
        return None
    require(stat.S_ISREG(meta.st_mode) and meta.st_size <= 4096)
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    with os.fdopen(fd, "rb") as stream:
        obj = json.loads(stream.read(4097))
    require(isinstance(obj, dict) and set(obj) <= FIELDS and FIELDS - {"reason"} <= set(obj))
    require(obj["version"] == 1 and isinstance(obj["muted"], bool))
    require(isinstance(obj["clock_id"], str) and obj["clock_id"])
    require(isinstance(obj["through_us"], int) and not isinstance(obj["through_us"], bool))
    reason = obj.get("reason")
    require(reason is None or isinstance(reason, str))
    require(obj["muted"] or reason is None)
    return dict(muted=obj["muted"], reason=reason, through_us=obj["through_us"],
                clock=hashlib.sha256(obj["clock_id"].encode()).hexdigest())


def read_only(root):
    return root != Path("/") and bool(os.statvfs(root).f_flag & os.ST_RDONLY)


def capture_mute(root, out):
    root = root.resolve(strict=True)
    require(read_only(root))
    require(not out.resolve().is_relative_to(root))
    records = {label: mute_record(root, rel) for label, rel in MUTE.items()}
    save(out, dict(version=1, records=records))
    return dict(ok=True, present=sorted(k for k, v in records.items() if v is not None))


def delta(old, new):
    changes = {name: "added" for name in new.keys() - old.keys()}
    changes.update({name: "removed" for name in old.keys() - new.keys()})
    changes.update({name: "changed" for name in old.keys() & new.keys() if old[name] != new[name]})
    return changes


def verified(parent, report):
    require(parent.get("version") == 1 and report["after"].get("version") == 1)
    after = report["after"]
    require(parent["baseline"] == after["baseline"] in (21233, 21434))
    require(report["changes"] == delta(parent["entries"], after["entries"]))
    tables = sorted(name for name in parent["tables"].keys() | after["tables"].keys()
                    if parent["tables"].get(name) != after["tables"].get(name))
    require(report["differing_tables"] == tables)
    return after


def check_mute(parent, cut):
    old, new = parent["records"]["legacy"], cut["records"]["legacy"]
    out = Counter()
    if old is None and new is None:
        out["both_absent"] += 1
    elif old is None:
        # Voice writes a fresh unmuted record at start when none exists.
        out["created_unmuted" if not new["muted"] and new["reason"] is None
            else "created_muted"] += 1
    elif new is None:
        out["removed"] += 1
    else:
        out["flag_equal" if old["muted"] == new["muted"] else "flag_changed"] += 1
        out["reason_equal" if old["reason"] == new["reason"] else "reason_changed"] += 1
        out["clock_rebased"] += old["clock"] != new["clock"]
        out["watermark_moved"] += old["through_us"] != new["through_us"]
    blocked = any(out[k] for k in ("created_muted", "removed", "flag_changed", "reason_changed"))
    # The renamed record left behind after recovery is an addition, checked in 4.
    out["renamed_present"] += cut["records"]["renamed"] is not None
    return dict(counts=dict(sorted(out.items())), clear=not blocked)


def check_updater(parent, after, changes, expected):
    out = Counter()
    blocked = False
    for name in sorted(changes):
        if not name.startswith(UPDATER_DIR):
            continue
        kind = changes[name]
        if name == UPDATER_PREV:
            entry, original = after["entries"].get(name), parent["entries"].get(UPDATER)
            ok = (kind == "added" and entry is not None and original is not None
                  and stat.S_ISREG(entry["mode"]) and entry["content"] == original["content"])
            out["prev_is_parent_bytes" if ok else "prev_other"] += 1
            blocked |= not ok
            continue
        entry = after["entries"].get(name)
        ok = (name == UPDATER and kind in ("changed", "added") and entry is not None
              and entry["mode"] == stat.S_IFREG | 0o755 and entry["uid"] == 0
              and entry["gid"] == 0 and entry["content"] == expected)
        out["signed_match" if ok else "other_change"] += 1
        blocked |= not ok
    return dict(counts=dict(sorted(out.items())), clear=not blocked)


def check_memory(report):
    tables = set(report["differing_tables"])
    other = tables - INDEX_TABLES
    return dict(counts=dict(index_tables=len(tables & INDEX_TABLES), other_tables=len(other)),
                other=sorted(other), clear=not other)


def through_link(root, rel):
    """Whether any folder on the way to rel, or rel itself, is a link."""
    parts = Path(rel).parts
    return any((root.joinpath(*parts[:i])).is_symlink() for i in range(1, len(parts) + 1))


# Train 7.2 (#11523): each moved store's old name is left as a link to its
# new one, removed on a return. (old, new) for every store.
POINTERS = dict(
    [(f"var/lib/lampos-{n}", f"var/lib/pai-{n}") for n in STATE]
    + [(f"var/lib/lampOS/{n}", f"var/lib/pai/{n}") for n in DATA]
    + [(f"etc/lampOS/{n}", f"etc/pai/{n}") for n in ETC]
    + [("opt/lampOS/apps", "opt/pai/apps"), ("etc/lampos/decisions.key", "etc/pai/decisions.key")])


def move_pointer(name, entry):
    """A link at a store's old name to that store's new name, or at an app's
    old private store to its new one."""
    if not entry or not stat.S_ISLNK(entry.get("mode", 0)):
        return False
    to = entry.get("resolves")
    if name.startswith("var/lib/private/lampapp-"):
        return to == "var/lib/private/paiapp-" + name[len("var/lib/private/lampapp-"):]
    return POINTERS.get(name) is not None and to == POINTERS[name]


def new_build_counter(name):
    """The new build's own numbers-only counters, carried with their store:
    Voice's day tally (voice/src/day_tally.rs) and pai-skills' run totals
    (skills/src/usage.rs). Nothing of the person's; 21233 reads neither."""
    return name in COUNTERS


COUNTERS = frozenset(
    [f"var/lib/{s}/voice/day-tally{leaf}" for s in ("lampOS", "pai")
     for leaf in ("", "/.tally.lock", "/tally.json")]
    + [f"var/lib/{s}-skills-state/runs.json" for s in ("lampos", "pai")])


def classify(name, seq):
    """(class, verdict) for an added path; verdict is pass, block or review."""
    if new_build_counter(name):
        return "new_build_counters", "pass"
    if name in MUTE.values() or under(name, "var/lib/pai/voice/mute"):
        return "mute_record", "block" if name == MUTE["renamed"] else "pass"
    if any(name == db + suffix for db in MEMORY for suffix in ("", "-wal", "-shm", "-journal")):
        return "memory_database", "pass"
    if under(name, "var/log") or under(name, "var/cache") or "/.cache/" in name + "/":
        return "logs_or_caches", "pass"
    if any(under(name, root) for root in JOURNALS):
        return "lamp_journal", "pass"
    if under(name, "tmp") or under(name, "var/tmp"):
        return "temporary", "pass"
    if name == "var/lib/apt/daily_lock" or name.startswith("var/backups/apt.extended_states."):
        return "debian_apt_daily", "pass"  # the image's apt-daily timer
    for root in TASKS:
        if name.startswith(root):
            rel = name[len(root):]
            if any(under(rel, path) for path in TASKS_PASS):
                return "tasks_runtime_or_cli", "pass"
            if under(rel, ".harness"):
                # Harness's own client folder: its id, records and target lists.
                return "harness_client_state", "pass"
            if rel in TARGETS:
                return "tasks_targets_from_machines", "pass"
            if rel == "harnesses" or under(rel, "harnesses/pai-tasks"):
                return "new_build_tasks_workspace", "pass"
            return "tasks_other", "block"
    if any(under(name, store) for store in STORES):
        return "people_or_settings", "block"
    if any(under(name, root) for root in SETTINGS_ROOTS):
        return "settings_other", "block"
    if name.startswith(TIMER_STAMPS) and name.endswith(".timer"):
        return "new_build_timer_stamp", "review"  # passes only empty, see boot_written
    if under(name, "var/lib/lampos-update") or under(name, "var/lib/pai-update"):
        return "update_state", "pass"
    if under(name, "opt/pai") or under(name, "usr/local/lib/pai"):
        return "new_build_programs", "pass"
    if name == "etc/systemd/system/lamp-update-writer.service":
        return "updater_writer_unit", "pass"  # writer_unit.rs UNIT: the updater's one-shot
    if under(name, "etc/systemd/system/.lampos-units-" + seq):
        return "sequence_archive", "pass"
    archive = "etc/systemd/system/.lampos-units-" + seq + ".reversed-"
    if name.startswith(archive) and name[len(archive):].split("/")[0].isdigit():
        return "reversed_unit_archive", "pass"  # graph.rs archive_reversed, on return
    if name.startswith(UPDATER_DIR):
        return "legacy_updater_chain", "pass"  # verified by check 2
    if under(name, "etc/systemd/system"):
        unit = name[len("etc/systemd/system/"):]
        leaf = unit.rsplit("/", 1)[-1]
        if leaf.startswith(("lamp-", "lamp.", "lampos-", "lampos.")) or "/lamp" in "/" + unit:
            return "legacy_units", "block"
        if leaf.startswith(("pai-", "pai.")):
            return "new_build_units", "review"
        return "other_units", "review"
    if under(name, "usr/local/bin") or under(name, "usr/local/lib/lampos") or under(name, "opt/lampOS"):
        return "legacy_binaries", "block"
    return "unclassified", "review"


def session_shape(name):
    """The folder of a per-start Voice session (either layout) and the depth
    of `name` in it: the folder, its metadata folder or one metadata file;
    None for any other shape."""
    for root in SESSIONS:
        if name.startswith(root):
            parts = name[len(root):].split("/")
            if parts[0] and (len(parts) == 1 or (parts[1] == "metadata" and len(parts) <= 3)):
                return root + parts[0], len(parts)
    return None


def sessions_every_boot(parent, ordinary):
    """Whether the ordinary boot of `parent` wrote a Voice session of its own."""
    return any(session_shape(n) and session_shape(n)[1] == 1
               for n in ordinary["entries"].keys() - parent["entries"].keys())


def boot_written(name, parent, ordinary, after, every_boot=None):
    """A class for additions every boot makes, judged against the ordinary
    boot of the same parent (or `every_boot`, already judged), or None."""
    entries = after["entries"]
    shape = session_shape(name)
    if shape:
        folder, depth = shape
        mode = entries[name]["mode"]
        fresh = folder not in parent["entries"]
        kind_ok = stat.S_ISREG(mode) if depth == 3 else stat.S_ISDIR(mode)
        if every_boot is None:
            every_boot = sessions_every_boot(parent, ordinary)
        if fresh and kind_ok and every_boot:
            return "voice_start_session"
    entry = entries[name]
    if name.startswith(NEW_STATE) and stat.S_ISDIR(entry["mode"]):
        inside = name + "/"
        if not any(n.startswith(inside) and not stat.S_ISDIR(e["mode"])
                   for n, e in entries.items()):
            return "empty_new_state_folder"
    if name.startswith(LEGACY_STATE) and stat.S_ISDIR(entry["mode"]):
        # A store folder the return made back, with nothing in it at all.
        inside = name + "/"
        if name not in parent["entries"] and not any(n.startswith(inside) for n in entries):
            return "empty_store_folder"
    if (name.startswith(TIMER_STAMPS) and name.endswith(".timer")
            and stat.S_ISREG(entry["mode"]) and entry["content"] == EMPTY):
        return "new_build_timer_stamp"
    return None


def check_additions(parent, ordinary, after, seq, every_boot=None):
    added = sorted(after["entries"].keys() - ordinary["entries"].keys())
    out, verdicts, private = Counter(), Counter(), []
    sessions = set()
    for name in added:
        label, verdict = classify(name, seq)
        if move_pointer(name, after["entries"].get(name)):
            label, verdict = "move_pointer", "pass"
        if verdict != "pass":
            boot = boot_written(name, parent, ordinary, after, every_boot)
            if boot:
                label, verdict = boot, "pass"
                if boot == "voice_start_session":
                    sessions.add(session_shape(name)[0])
        out[label] += 1
        verdicts[verdict] += 1
        if verdict != "pass":
            private.append([label, verdict, name])
    return dict(counts=dict(sorted(out.items())), verdicts=dict(sorted(verdicts.items())),
                total=len(added), voice_starts=len(sessions),
                clear=not verdicts["block"] and not verdicts["review"]), private


def other_differences(ordinary, after, seq):
    """Changed and removed paths against the ordinary boot. Outside the four
    checks, so they never decide the result, but they are never hidden."""
    old, new = ordinary["entries"], after["entries"]
    out = Counter()
    private = []
    for name, kind in sorted(delta(old, new).items()):
        if kind == "added":
            continue
        label, verdict = classify(name, seq)
        out[f"{kind}:{verdict}"] += 1
        if verdict != "pass":
            private.append([label, kind, name])
    return dict(sorted(out.items())), private


def check(seq, label, parent_path, ordinary_path, cut_path, parent_mute, cut_mute, updater,
          private_out):
    require(len(updater) == 64 and set(updater) <= set("0123456789abcdef"))
    require(seq.isdigit())
    parent = load_private(parent_path)
    ordinary = verified(parent, load_private(ordinary_path))
    report = load_private(cut_path)
    after = verified(parent, report)
    mutes = [load_private(p) for p in (parent_mute, cut_mute)]
    require(all(m.get("version") == 1 and set(m["records"]) == set(MUTE) for m in mutes))
    result = dict(
        label=label, sequence=int(seq), baseline=after["baseline"],
        mute=check_mute(*mutes),
        updater=check_updater(parent, after, report["changes"], updater),
        memory=check_memory(report))
    result["additions"], private = check_additions(parent, ordinary, after, seq)
    result["additions_vs_parent"] = sum(v == "added" for v in report["changes"].values())
    result["other_differences_vs_ordinary"], others = other_differences(ordinary, after, seq)
    blockers = [k for k in ("mute", "updater", "memory", "additions") if not result[k]["clear"]]
    result["blockers"] = blockers
    result["ok"] = not blockers
    save(private_out, dict(label=label, additions=private, other_differences=others,
                           memory=result["memory"]["other"]))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    m = sub.add_parser("mute")
    m.add_argument("root", type=Path)
    m.add_argument("out", type=Path)
    c = sub.add_parser("check")
    c.add_argument("sequence")
    c.add_argument("label")
    c.add_argument("parent", type=Path, help="guest_inventory.py capture of the parent")
    c.add_argument("ordinary", type=Path, help="report of the ordinary-boot control")
    c.add_argument("cut", type=Path, help="report of the recovered cut before retry")
    c.add_argument("--parent-mute", type=Path, required=True)
    c.add_argument("--cut-mute", type=Path, required=True)
    c.add_argument("--updater-sha256", required=True,
                   help="digest of the updater executable in the verified signed payload")
    c.add_argument("--private", type=Path, required=True, help="new 0600 file for named paths")
    args = parser.parse_args()
    try:
        if args.command == "mute":
            result = capture_mute(args.root, args.out)
        else:
            result = check(args.sequence, args.label, args.parent, args.ordinary, args.cut,
                           args.parent_mute, args.cut_mute, args.updater_sha256, args.private)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, RecursionError):
        print(json.dumps(dict(ok=False, error="evidence unavailable or invalid")))
        return 2
    print(json.dumps(result, sort_keys=True))
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
