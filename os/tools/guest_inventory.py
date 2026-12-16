"""Compare powered-down synthetic guest root filesystems. Never print private paths."""
import argparse
from collections import Counter
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import stat
import struct
import tempfile

MEMORY = "var/lib/lampos-memory/memory-days.sqlite3"
STATE = "var/lib/lampos-update/state.json"


def require(ok):
    if not ok:
        raise ValueError("invalid offline evidence")


def hashed(data):
    return hashlib.sha256(data).hexdigest()


def table(rows):
    # Preserve types, multiplicities and arbitrary BLOBs without keeping row text.
    hashes = []
    for row in rows:
        h = hashlib.sha256()
        for value in row:
            if value is None:
                data = b"N"
            elif isinstance(value, bytes):
                data = b"B" + value
            elif isinstance(value, float):
                data = b"F" + struct.pack(">d", value)
            elif isinstance(value, int):
                data = b"I" + str(value).encode()
            else:
                data = b"T" + value.encode()
            h.update(len(data).to_bytes(8, "big"))
            h.update(data)
        hashes.append(h.digest())
    return [len(hashes), hashed(b"".join(sorted(hashes)))]


def database(source):
    # SQLite may replay a WAL, recreate shared memory or write for the FTS
    # integrity command. Give it a private disposable copy, never the mount.
    with tempfile.TemporaryDirectory() as folder:
        db = Path(folder) / "copy.db"
        for suffix in ("", "-wal", "-journal"):
            part = source.with_name(source.name + suffix)
            try:
                mode = part.lstat().st_mode
            except FileNotFoundError:
                if suffix:
                    continue
                raise
            require(stat.S_ISREG(mode))
            shutil.copyfile(part, db.with_name(db.name + suffix))
        with closing(sqlite3.connect(db)) as con:
            con.execute("PRAGMA trusted_schema=OFF")
            require(con.execute("PRAGMA integrity_check").fetchall() == [("ok",)])
            require(con.execute("PRAGMA foreign_key_check").fetchone() is None)
            info = con.execute("PRAGMA main.table_list").fetchall()
            require(any(name == "search" and kind == "virtual"
                        for _, name, kind, *_ in info))
            con.execute("INSERT INTO search(search,rank) VALUES('integrity-check',1)")
            result = {"schema": table(con.execute(
                "SELECT type,name,tbl_name,sql FROM sqlite_schema"))}
            for _, name, kind, _, without_rowid, _ in info:
                if name == "sqlite_schema":
                    continue
                quoted = '"' + name.replace('"', '""') + '"'
                columns = "*" if without_rowid else "rowid,*"
                result["table:" + name] = table(con.execute(
                    f"SELECT {columns} FROM {quoted}"))
            return result


def attributes(path):
    return {key: hashed(os.getxattr(path, key, follow_symlinks=False))
            for key in os.listxattr(path, follow_symlinks=False)}


def inventory(root):
    entries = {}
    links = {}
    counts = Counter()
    device = root.stat().st_dev

    def visit(path):
        meta = path.lstat()
        require(meta.st_dev == device)
        name = str(path.relative_to(root))
        entry = dict(mode=meta.st_mode, uid=meta.st_uid, gid=meta.st_gid,
                     attrs=attributes(path))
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
            entry["content"] = hashed(os.fsencode(os.readlink(path)))
        elif stat.S_ISREG(meta.st_mode):
            h = hashlib.sha256()
            with path.open("rb") as stream:
                for block in iter(lambda: stream.read(1024 * 1024), b""):
                    h.update(block)
            entry["content"] = h.hexdigest()
        else:
            # Mode distinguishes sockets, FIFOs and device nodes. Never open them.
            entry["content"] = meta.st_rdev

    visit(root)
    require(all(counts[key] == entries[first]["links"] for key, first in links.items()))
    for name in (STATE, MEMORY, "etc/hostname"):
        require(stat.S_ISREG(entries[name]["mode"]))
    require((root / "etc/hostname").read_bytes().strip() == b"lamp-f3a7")
    baseline = json.loads((root / STATE).read_bytes())["installed"]["sequence"]
    require(baseline in (21233, 21434))
    return dict(version=1, baseline=baseline, entries=entries, tables=database(root / MEMORY))


def compare(before, after):
    require(before["version"] == after["version"] == 1)
    old, new = before["entries"], after["entries"]
    changes = {name: "added" for name in new.keys() - old.keys()}
    changes.update({name: "removed" for name in old.keys() - new.keys()})
    changes.update({name: "changed" for name in old.keys() & new.keys()
                    if old[name] != new[name]})
    a, b = before["tables"], after["tables"]
    tables = sorted(name for name in a.keys() | b.keys() if a.get(name) != b.get(name))
    return changes, tables


def save(path, data):
    # Never replace a baseline or follow an output link.
    with os.fdopen(os.open(path, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), "w") as out:
        json.dump(data, out, sort_keys=True, separators=(",", ":"))
        out.flush()
        os.fsync(out.fileno())


def run(command, root, receipt, report=None):
    root = root.resolve(strict=True)
    require(hasattr(os, "listxattr") and hasattr(os, "getxattr"))
    require(root != Path("/") and os.statvfs(root).f_flag & os.ST_RDONLY)
    for output in (receipt, report):
        if output is not None:
            require(not output.resolve().is_relative_to(root))
    require(command in ("capture", "compare"))
    current = inventory(root)
    summary = dict(baseline=current["baseline"], entries=len(current["entries"]),
                   tables=len(current["tables"]) - 1, integrity=True)
    if command == "capture":
        save(receipt, current)
        return dict(summary, ok=True)
    meta = receipt.lstat()
    require(stat.S_ISREG(meta.st_mode) and not meta.st_mode & 0o077)
    before = json.loads(receipt.read_bytes())
    changes, tables = compare(before, current)
    if report is not None:
        save(report, dict(changes=changes, differing_tables=tables, after=current))
    # The main SQLite file may have a different page layout after boot.
    # Keep raw drift in the report, even when all typed table rows match.
    old, new = before["entries"][MEMORY], current["entries"][MEMORY]
    matched = (before["baseline"] == current["baseline"] and not tables
               and changes.keys() <= {MEMORY} and dict(old, content=new["content"]) == new)
    return dict(summary, ok=matched, differences=dict(Counter(changes.values())),
                baseline_match=before["baseline"] == current["baseline"],
                entries_changed=len(changes),
                memory_bytes_changed=before["entries"][MEMORY]["content"] !=
                current["entries"][MEMORY]["content"], differing_tables=len(tables),
                search_data_only=tables == ["table:search_data"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["capture", "compare"])
    parser.add_argument("root", type=Path)
    parser.add_argument("receipt", type=Path)
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    try:
        result = run(**vars(args))
    except (OSError, ValueError, KeyError, TypeError, sqlite3.Error, RecursionError):
        print(json.dumps(dict(ok=False, error="inventory unavailable or invalid")))
        return 2
    print(json.dumps(result, sort_keys=True))
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
