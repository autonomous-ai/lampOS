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


def in_new_store(name):
    return any(g.under(name, new) for _, new in PAIRS)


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
            entry["content"] = inv.hashed(os.fsencode(os.readlink(path)))
        elif stat.S_ISREG(meta.st_mode):
            digest = hashlib.sha256()
            with path.open("rb") as stream:
                for block in iter(lambda: stream.read(1024 * 1024), b""):
                    digest.update(block)
            entry["content"] = digest.hexdigest()
        else:
            entry["content"] = meta.st_rdev

    visit(root)
    inv.require(all(counts[key] == entries[first]["links"] for key, first in links.items()))
    entries.pop(".", None)
    return entries


def capture(root, out):
    root = root.resolve(strict=True)
    g.require(g.read_only(root))
    g.require(not out.resolve().is_relative_to(root))
    present = [k for k, rel in MEMORY.items() if (root / rel).is_file()]
    g.require(len(present) == 1)
    layout = present[0]
    sequence = json.loads((root / STATE).read_bytes())["installed"]["sequence"]
    g.require(isinstance(sequence, int))
    data = dict(version=2, layout=layout, sequence=sequence, entries=entries_of(root),
                tables=inv.database(root / MEMORY[layout]),
                mute={k: g.mute_record(root, rel) for k, rel in g.MUTE.items()})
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


def verify(parent, first, private):
    out = Counter()
    for name, entry in sorted(parent["entries"].items()):
        target = renamed(name)
        if target is None or checked_elsewhere(name):
            continue
        there = first["entries"].get(target)
        if there is None:
            out["missing"] += 1
            private.append(["verify", "missing", name])
        elif same(entry, there):
            out["preserved"] += 1
        else:
            out["changed"] += 1
            private.append(["verify", "changed", name])
    other, index = tables_beyond_index(parent, first)
    mute = mute_kept(parent["mute"]["legacy"], first["mute"]["renamed"])
    return dict(counts=dict(sorted(out.items())), memory=dict(index_tables=index, other=other),
                mute=mute, clear=not out["missing"] and not out["changed"] and not other
                and mute["clear"])


def returned_checks(parent, ordinary, back, updater, seq, private):
    mute = g.check_mute(dict(records=parent["mute"]), dict(records=back["mute"]))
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


def again(first, second, every_boot, seq, private):
    stores = Counter()
    for name, entry in sorted(first["entries"].items()):
        if not in_new_store(name) or checked_elsewhere(name):
            continue
        there = second["entries"].get(name)
        if there is None:
            stores["missing"] += 1
            private.append(["again", "missing", name])
        elif same(entry, there):
            stores["kept"] += 1
        else:
            stores["changed"] += 1
            private.append(["again", "changed", name])
    links_a, links_b = activation(first["entries"]), activation(second["entries"])
    programs = Counter()
    for name in sorted(first["entries"].keys() | second["entries"].keys()):
        if g.under(name, "opt/pai") and not g.under(name, "opt/pai/apps"):
            a, b = first["entries"].get(name), second["entries"].get(name)
            if a is None or b is None or not same(a, b):
                programs["added" if a is None else "removed" if b is None else "changed"] += 1
                private.append(["again", "program", name])
    other, index = tables_beyond_index(first, second)
    mute = mute_kept(first["mute"]["renamed"], second["mute"]["renamed"])
    additions, named = g.check_additions(first, first, second, seq, every_boot)
    private += [["again"] + row for row in named]
    link_counts = dict(first=len(links_a), second=len(links_b), only_first=len(links_a - links_b),
                       only_second=len(links_b - links_a))
    clear = (not stores["missing"] and not stores["changed"] and mute["clear"] and not other
             and links_a == links_b and not programs and additions["clear"])
    return dict(stores=dict(sorted(stores.items())), mute=mute,
                memory=dict(index_tables=index, other=other), activation_links=link_counts,
                programs=dict(sorted(programs.items())), additions=additions, clear=clear)


def compare(seq, parent_p, ordinary_p, first_p, back_p, second_p, updater, private_out):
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
    result = dict(start=parent["sequence"], sequence=int(seq),
                  verify=verify(parent, first, private),
                  returned=returned_checks(parent, ordinary, back, updater, seq, private),
                  again=again(first, second, g.sessions_every_boot(parent, ordinary), seq, private))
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
    args = parser.parse_args()
    try:
        if args.command == "capture":
            result = capture(args.root, args.out)
        else:
            result = compare(args.sequence, args.parent, args.ordinary, args.first,
                             args.returned, args.second, args.updater_sha256, args.private)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, RecursionError,
            sqlite3.Error):
        print(json.dumps(dict(ok=False, error="evidence unavailable or invalid")))
        return 2
    print(json.dumps(result, sort_keys=True))
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
