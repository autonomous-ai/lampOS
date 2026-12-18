"""The migration's full path on a powered-down guest, stage by stage (#11258
ALL-NIGHT item 3): parent (after any step-up) → migrate → return → migrate again.

`capture ROOT OUT` inventories a guest root mounted read-only in either layout
and from any starting build, into a private 0600 file: the same entries as
`guest_inventory.py`, the memory tables, the updater's installed sequence and
the fields of both mute records.

`compare` takes six captures: the parent, an ordinary boot of that parent, the
first migration, the return, and the second migration. It prints counts only;
named paths go to a private 0600 file.

- verify (first migration against the parent): every entry of a private store
  of the rename is present under its new name, unchanged; the memory tables
  differ in the search index at most; the mute flag and reason are kept.
- return (against the parent, with the ordinary boot as control): the four
  checks of `guest_four_checks.py`.
- again (second migration against the first): no store entry lost or changed,
  the same mute flag and reason, the same memory tables but for the index, the
  same activation links and programs, and every addition classified.

Store entries that changed are `review`, never cleared by counts: a store the
product writes at every boot has to be named and reconciled privately.
"""
import argparse
import copy
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import stat

import guest_four_checks as g
import guest_inventory as inv

LEGACY, RENAMED = "legacy", "renamed"
MEMORY = {LEGACY: g.MEMORY[0], RENAMED: g.MEMORY[1]}
STATE = "var/lib/lampos-update/state.json"  # the updater never moves
LINK_DIRS = (".wants/", ".requires/", ".upholds/")
# setting_paths.rs: the only files whose path fields the migration rewrites.
SETTINGS = {LEGACY: "etc/lampOS", RENAMED: "etc/pai"}
SETTING_FILES = ("voice/provider.json", "voice/second.json", "robot.toml")
VOICE_FIELDS = ("credential_file", "instruction_file", "llm_credential_file",
                "stt_credential_file", "deepgram_credential_file", "tts_credential_file",
                "search_credential_file")
ROOTS = (("/etc/lampOS/", "/etc/pai/"), ("/var/lib/lampOS/", "/var/lib/pai/"),
         ("/var/lib/lampos-", "/var/lib/pai-"), ("/opt/lampOS/", "/opt/pai/"),
         ("/run/lampos-", "/run/pai-"))
SKILLS = "var/lib/pai/skills/"  # product_skills.rs FOLDER


def pairs():
    """(legacy, renamed) store roots, longest first, from private_stores.rs."""
    out = [(f"var/lib/lampos-{n}", f"var/lib/pai-{n}") for n in g.STATE]
    out += [(f"var/lib/lampOS/{n}", f"var/lib/pai/{n}") for n in g.DATA]
    out += [(f"etc/lampOS/{n}", f"etc/pai/{n}") for n in g.ETC]
    out += [("opt/lampOS/apps", "opt/pai/apps"), ("etc/lampos/decisions.key", "etc/pai/decisions.key")]
    return sorted(out, key=lambda p: -len(p[0]))


PAIRS = pairs()


def renamed(name):
    for old, new in PAIRS:
        if g.under(name, old):
            return new + name[len(old):]
    return None


# Every other legacy settings or state path, which the store list does not
# name: the migration must still carry it, or say why not (#11258 Controls).
OUTSIDE = (("etc/lampOS/", "etc/pai/"), ("var/lib/lampOS/", "var/lib/pai/"),
           ("var/lib/lampos-", "var/lib/pai-"))
# The updater reads its key and environment at the old names (main.rs,
# manifest.rs UPDATE_ENV) and keeps its state there.
NEVER_MOVED = ("var/lib/lampos-update", "etc/lampOS/update", "etc/lampOS/update.env")
# host/parents.rs: the empty product parents the migration creates, by mode.
FIXED_PARENTS = {"var/lib/pai": 0o755, "var/lib/pai-setup": 0o700, "etc/pai": 0o755,
                 "etc/pai/body": 0o755, "etc/pai/policy": 0o755, "etc/pai/setup": 0o755,
                 "etc/pai/skills": 0o755}


def outside_target(name):
    if renamed(name) is not None or any(g.under(name, n) for n in NEVER_MOVED):
        return None
    for old, new in OUTSIDE:
        if name.startswith(old):
            return new + name[len(old):]
    return None


def in_new_store(name):
    return any(g.under(name, new) for _, new in PAIRS)


TRANSLATE_MOST = 256 * 1024


def translated(data):
    """The bytes with every legacy root rewritten as setting_paths.rs maps
    it, or None when no legacy root occurs."""
    out = data
    for old, new in ROOTS:
        out = out.replace(old.encode(), new.encode())
    return None if out == data else out


def resolve(name, text):
    """Where a link points, lexically, relative to the root."""
    base = "" if text.startswith("/") else os.path.dirname(name)
    return os.path.normpath(os.path.join(base, text.lstrip("/"))).lstrip("/")


def entries_of(root):
    entries, links, counts = {}, {}, Counter()
    device = root.stat().st_dev

    def visit(path):
        meta = path.lstat()
        inv.require(meta.st_dev == device)
        name = str(path.relative_to(root))
        entry = dict(mode=meta.st_mode, uid=meta.st_uid, gid=meta.st_gid,
                     attrs=inv.attributes(path))
        entries[name] = entry
        if stat.S_ISDIR(meta.st_mode):
            for child in sorted(path.iterdir()):
                visit(child)
            return
        if meta.st_nlink > 1:
            key = (meta.st_dev, meta.st_ino)
            counts[key] += 1
            first = links.setdefault(key, name)
            entry.update(first=first, links=meta.st_nlink)
            if first != name:
                entry["content"] = entries[first]["content"]
                return
        if stat.S_ISLNK(meta.st_mode):
            text = os.readlink(path)
            entry["content"] = inv.hashed(os.fsencode(text))
            entry["resolves"] = resolve(name, text)
        elif stat.S_ISREG(meta.st_mode):
            digest = hashlib.sha256()
            small = meta.st_size <= TRANSLATE_MOST
            body = []
            with path.open("rb") as stream:
                for block in iter(lambda: stream.read(1024 * 1024), b""):
                    digest.update(block)
                    if small:
                        body.append(block)
            entry["content"] = digest.hexdigest()
            if small:
                moved = translated(b"".join(body))
                if moved is not None:
                    entry["translated"] = hashlib.sha256(moved).hexdigest()
        else:
            entry["content"] = meta.st_rdev

    visit(root)
    inv.require(all(counts[key] == entries[first]["links"] for key, first in links.items()))
    entries.pop(".", None)
    return entries


def mapped(path):
    for old, new in ROOTS:
        if isinstance(path, str) and path.startswith(old):
            return new + path[len(old):]
    return path


def canonical(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, default=str).encode()).hexdigest()


def settings_digests(root, layout):
    """Per settings file: the digest of what it says, and for a legacy file the
    digest of what setting_paths.rs's forward translation would make it say.
    Parsed, so the digests compare values, not bytes."""
    import tomllib
    out = {}
    for rel in SETTING_FILES:
        path = root / SETTINGS[layout] / rel
        if not path.is_file() or path.is_symlink():
            continue
        text = path.read_bytes().decode()
        if rel == "robot.toml":
            value = tomllib.loads(text)
            forward = copy.deepcopy(value)
            for table, key in (("expression", "catalogue"), ("controls", "pins")):
                if isinstance(forward.get(table), dict) and key in forward[table]:
                    forward[table][key] = mapped(forward[table][key])
        else:
            value = json.loads(text, parse_float=str, parse_int=str)
            forward = dict(value)
            for key in VOICE_FIELDS:
                if key in forward:
                    forward[key] = mapped(forward[key])
        out[rel] = dict(says=canonical(value), forward=canonical(forward))
    return out


def capture(root, out):
    root = root.resolve(strict=True)
    g.require(g.read_only(root))
    g.require(not out.resolve().is_relative_to(root))
    # Train 7.2 leaves each moved store's old name as a link to its new one
    # (#11523): a database reached through that link is the same file.
    present = [k for k, rel in MEMORY.items()
               if (root / rel).is_file() and not g.through_link(root, rel)]
    g.require(len(present) == 1)
    layout = present[0]
    sequence = json.loads((root / STATE).read_bytes())["installed"]["sequence"]
    g.require(isinstance(sequence, int))
    data = dict(version=2, layout=layout, sequence=sequence, entries=entries_of(root),
                tables=inv.database(root / MEMORY[layout]),
                mute={k: g.mute_record(root, rel) for k, rel in g.MUTE.items()},
                settings=settings_digests(root, layout))
    g.save(out, data)
    return dict(ok=True, layout=layout, sequence=sequence, entries=len(data["entries"]))


def same(a, b):
    keys = ("mode", "uid", "gid", "attrs", "content")
    return all(a.get(k) == b.get(k) for k in keys)


def checked_elsewhere(name):
    """The mute records and the memory database are compared field by field
    and table by table, never by bytes."""
    if name in g.MUTE.values():
        return True
    return any(name == db + suffix for db in g.MEMORY for suffix in ("", "-wal", "-shm", "-journal"))


def tables_beyond_index(a, b):
    differ = {k for k in a["tables"].keys() | b["tables"].keys()
              if a["tables"].get(k) != b["tables"].get(k)}
    return sorted(differ - g.INDEX_TABLES), len(differ & g.INDEX_TABLES)


def mute_kept(old, new):
    if old is None or new is None:
        return dict(present=[old is not None, new is not None], clear=old is None and new is None)
    flag, reason = old["muted"] == new["muted"], old["reason"] == new["reason"]
    return dict(flag_equal=flag, reason_equal=reason, clear=flag and reason)


def boot_changes(parent, ordinary):
    """Names an ordinary boot of the parent changes or removes: what the
    running build writes, so a booted stage may differ there too."""
    old, new = parent["entries"], ordinary["entries"]
    return {n for n, e in old.items() if n not in new or not same(e, new[n])}


def why_changed(name, entry, there, parent, first, bundle, every_boot):
    """The reason a store entry may differ after a migration, or None."""
    if name in every_boot:
        return "changes_on_ordinary_boot"
    meta = all(entry.get(k) == there.get(k) for k in ("mode", "uid", "gid", "attrs"))
    rel = name[len(SETTINGS[LEGACY]) + 1:] if name.startswith(SETTINGS[LEGACY] + "/") else None
    if rel in SETTING_FILES and meta:
        before = parent.get("settings", {}).get(rel)
        after = first.get("settings", {}).get(rel)
        if before and after and before["forward"] == after["says"] != before["says"]:
            return "settings_paths_translated"
    target = renamed(name)
    if bundle and target in bundle and there.get("content") == bundle[target]:
        return "product_skill_from_build"
    if meta and stat.S_ISLNK(entry["mode"]) and stat.S_ISLNK(there["mode"]):
        old = entry.get("resolves")
        new = renamed(old) or outside_target(old) or old if old else None
        if old and there.get("resolves") == new:
            return "link_respelled_same_target"
    if meta and entry.get("translated") and entry["translated"] == there.get("content"):
        return "paths_translated"
    if meta and name == "var/lib/lampos-tasks/harness-hold.env":
        return "tasks_rewrites_hold_file"  # tasks/hold.rs: pai-tasks writes it at start (#7906)
    return None


def verify(parent, ordinary, first, bundle, private, mute_from=None):
    out, why = Counter(), Counter()
    every_boot = boot_changes(parent, ordinary)
    for name, entry in sorted(parent["entries"].items()):
        target = renamed(name)
        if target is None or checked_elsewhere(name):
            continue
        there = first["entries"].get(target)
        if there is None:
            reason = "changes_on_ordinary_boot" if name in every_boot else None
            out["missing" if reason is None else "explained"] += 1
            private.append(["verify", "missing", reason, name])
            if reason:
                why[reason] += 1
        elif same(entry, there):
            out["preserved"] += 1
        else:
            reason = why_changed(name, entry, there, parent, first, bundle, every_boot)
            out["changed" if reason is None else "explained"] += 1
            why[reason or "unexplained"] += 1
            private.append(["verify", "changed", reason, name])
    outside = Counter()
    for name, entry in sorted(parent["entries"].items()):
        target = outside_target(name)
        if target is None or checked_elsewhere(name):
            continue
        there = first["entries"].get(target)
        if there is not None and same(entry, there):
            outside["carried"] += 1
        elif name in every_boot:
            outside["changes_on_ordinary_boot"] += 1
        elif there is None:
            outside["not_carried"] += 1
            private.append(["verify-outside", "not_carried", None, name])
        elif stat.S_ISDIR(entry["mode"]) and same(dict(entry, content=None),
                                                  dict(there, content=None)):
            outside["carried"] += 1
        elif (stat.S_ISDIR(there["mode"]) and target in FIXED_PARENTS
              and stat.S_IMODE(there["mode"]) == FIXED_PARENTS[target]
              and (entry["uid"], entry["gid"]) == (there["uid"], there["gid"])):
            outside["fixed_parent_mode"] += 1
        else:
            reason = why_changed(name, entry, there, parent, first, bundle, every_boot)
            outside["changed" if reason is None else "explained"] += 1
            private.append(["verify-outside", "changed", reason, name])
    other, index = tables_beyond_index(parent, first)
    mute = mute_kept((mute_from or parent)["mute"]["legacy"], first["mute"]["renamed"])
    return dict(counts=dict(sorted(out.items())), explained=dict(sorted(why.items())),
                outside_stores=dict(sorted(outside.items())),
                memory=dict(index_tables=index, other=other),
                mute=mute, clear=not out["missing"] and not out["changed"] and not other
                and mute["clear"] and not outside["not_carried"] and not outside["changed"])


def returned_checks(parent, ordinary, back, updater, seq, private, mute_from=None):
    mute = g.check_mute(dict(records=(mute_from or parent)["mute"]), dict(records=back["mute"]))
    upd = g.check_updater(parent, back, g.delta(parent["entries"], back["entries"]), updater)
    other, index = tables_beyond_index(parent, back)
    memory = dict(counts=dict(index_tables=index, other_tables=len(other)), other=other,
                  clear=not other)
    additions, named = g.check_additions(parent, ordinary, back, seq)
    private += [["return"] + row for row in named]
    others, named = g.other_differences(ordinary, back, seq)
    private += [["return-other"] + row for row in named]
    parts = dict(mute=mute, updater=upd, memory=memory, additions=additions)
    return dict(parts, other_differences_vs_ordinary=others,
                blockers=[k for k, v in parts.items() if not v["clear"]],
                clear=all(v["clear"] for v in parts.values()))


def activation(entries):
    return {(n, e["content"]) for n, e in entries.items()
            if n.startswith("etc/systemd/system/") and any(d in n for d in LINK_DIRS)
            and stat.S_ISLNK(e["mode"])}


def again(first, second, every_boot, boot_written, seq, private):
    stores = Counter()
    for name, entry in sorted(first["entries"].items()):
        if not in_new_store(name) or checked_elsewhere(name):
            continue
        there = second["entries"].get(name)
        if same(entry, there or {}) and there is not None:
            stores["kept"] += 1
            continue
        kind = "missing" if there is None else "changed"
        explained = name in boot_written
        if not explained and g.new_build_counter(name):
            stores["new_build_counters"] += 1
            continue
        if not explained and g.classify(name, seq) == ("tasks_runtime_or_cli", "pass"):
            stores["tasks_runtime_or_cli"] += 1
            continue
        stores["changes_on_ordinary_boot" if explained else kind] += 1
        private.append(["again", kind, "changes_on_ordinary_boot" if explained else None, name])
    links_a, links_b = activation(first["entries"]), activation(second["entries"])
    programs = Counter()
    seal = f"opt/pai/.programs-{seq}/identity"
    for name in sorted(first["entries"].keys() | second["entries"].keys()):
        if g.under(name, "opt/pai") and not g.under(name, "opt/pai/apps"):
            a, b = first["entries"].get(name), second["entries"].get(name)
            if a is None or b is None or not same(a, b):
                if name == seal and a is not None and b is not None:
                    programs["identity_seal_rewritten"] += 1  # inode numbers, programs.rs
                    continue
                programs["added" if a is None else "removed" if b is None else "changed"] += 1
                private.append(["again", "program", name])
    other, index = tables_beyond_index(first, second)
    mute = mute_kept(first["mute"]["renamed"], second["mute"]["renamed"])
    additions, named = g.check_additions(first, first, second, seq, every_boot)
    private += [["again"] + row for row in named]
    link_counts = dict(first=len(links_a), second=len(links_b), only_first=len(links_a - links_b),
                       only_second=len(links_b - links_a))
    clear = (not stores["missing"] and not stores["changed"] and mute["clear"] and not other
             and links_a == links_b and additions["clear"]
             and not (programs.keys() - {"identity_seal_rewritten"}))
    return dict(stores=dict(sorted(stores.items())), mute=mute,
                memory=dict(index_tables=index, other=other), activation_links=link_counts,
                programs=dict(sorted(programs.items())), additions=additions, clear=clear)


def load_bundle(path):
    """The signed build's product skills (lamp-product-skills): renamed path to
    the sha256 of the text the build installs there."""
    if path is None:
        return {}
    data = json.loads(path.read_bytes())
    g.require(data.get("format") == "lampos-skills/1")
    out = {}
    for f in data["files"]:
        g.require(".." not in f["path"].split("/") and not f["path"].startswith("/"))
        out[SKILLS + f["path"]] = hashlib.sha256(f["text"].encode()).hexdigest()
    return out


def compare(seq, parent_p, ordinary_p, first_p, back_p, second_p, updater, private_out,
            bundle_p=None):
    require_digest = len(updater) == 64 and set(updater) <= set("0123456789abcdef")
    g.require(require_digest and seq.isdigit())
    caps = [g.load_private(p) for p in (parent_p, ordinary_p, first_p, back_p, second_p)]
    g.require(all(c.get("version") == 2 for c in caps))
    parent, ordinary, first, back, second = caps
    g.require(parent["layout"] == ordinary["layout"] == back["layout"] == LEGACY)
    g.require(first["layout"] == second["layout"] == RENAMED)
    g.require(parent["sequence"] == ordinary["sequence"] == back["sequence"])
    g.require(first["sequence"] == second["sequence"] == int(seq))
    private = []
    bundle = load_bundle(bundle_p)
    # A boot ends a mute from an earlier boot (#9036). When the ordinary boot
    # of the parent already ended it, stages captured across boots can only
    # be held to that; the one-boot kept-rule run proves the mute itself.
    old, boot = parent["mute"]["legacy"], ordinary["mute"]["legacy"]
    mute_from = ordinary if old and boot and old["muted"] != boot["muted"] else None
    result = dict(start=parent["sequence"], sequence=int(seq),
                  skills_bundle_files=len(bundle),
                  mute_reference="ordinary_boot" if mute_from else "parent",
                  verify=verify(parent, ordinary, first, bundle, private, mute_from),
                  returned=returned_checks(parent, ordinary, back, updater, seq, private,
                                           mute_from),
                  again=again(first, second, g.sessions_every_boot(parent, ordinary),
                              {renamed(n) for n in boot_changes(parent, ordinary)} - {None},
                              seq, private))
    result["blockers"] = [k for k in ("verify", "returned", "again") if not result[k]["clear"]]
    result["ok"] = not result["blockers"]
    g.save(private_out, dict(rows=private))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    c = sub.add_parser("capture")
    c.add_argument("root", type=Path)
    c.add_argument("out", type=Path)
    m = sub.add_parser("compare")
    m.add_argument("sequence")
    for name in ("parent", "ordinary", "first", "returned", "second"):
        m.add_argument(name, type=Path)
    m.add_argument("--updater-sha256", required=True)
    m.add_argument("--private", type=Path, required=True)
    m.add_argument("--skills-bundle", type=Path,
                   help="the signed build's lamp-product-skills file")
    args = parser.parse_args()
    try:
        if args.command == "capture":
            result = capture(args.root, args.out)
        else:
            result = compare(args.sequence, args.parent, args.ordinary, args.first,
                             args.returned, args.second, args.updater_sha256, args.private,
                             args.skills_bundle)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, RecursionError,
            sqlite3.Error):
        print(json.dumps(dict(ok=False, error="evidence unavailable or invalid")))
        return 2
    print(json.dumps(result, sort_keys=True))
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
