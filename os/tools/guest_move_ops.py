"""Match a stopped synthetic guest's updater calls against its v2 journal."""
from dataclasses import dataclass
import os
import json
from pathlib import Path

import guest_cuts as cuts
import guest_migration as entry
from guest_migration import require

HERMES = Path("/var/lib/lampos-hermes")
DATA = entry.RECORDS / cuts.DATA
STAGED = DATA.with_name("." + DATA.name + ".lamp-update")
DECISIONS = {"forward": ("moving", "verified", "pinned", "accounts", "committed"),
             "back": ("restoring", "withdrawing", "reversed", "retired")}


@dataclass(frozen=True)
class Op:
    name: str
    call: str
    paths: tuple


def path(value):
    p = Path(value)
    require(p.parts[:2] in (("var", "lib"), ("etc", "systemd"), ("etc", "lampOS"),
                            ("etc", "lampos"), ("etc", "pai"), ("opt", "lampOS"), ("opt", "pai"))
            and ".." not in p.parts and str(p) == value, "unexpected store")
    return Path("/") / p


def links(data, back):
    for i, link in enumerate(data["moves"]["links"]["entries"]):
        raw = bytes(link["path"])
        part = Path(os.fsdecode(raw))
        require(part.parts and not part.is_absolute() and ".." not in part.parts
                and os.fsencode(part) == raw, "invalid link")
        dst = HERMES / part
        tmp = dst.with_name(".pai-link-" + entry.sha(raw))
        original, relative = (os.fsdecode(bytes(link[k])) for k in ("original", "relative"))
        require(original.startswith(str(HERMES) + "/") and not os.path.isabs(relative)
                and os.path.normpath(dst.parent / relative) == original, "foreign link")
        prefix = f"link-{i}-"
        yield Op(prefix + "create", "symlinkat", (original if back else relative, tmp))
        yield Op(prefix + "stage-sync", "fsync", (dst.parent,))
        yield Op(prefix + "replace", "renameat", (tmp, dst))
        yield Op(prefix + "sync", "fsync", (dst.parent,))


def operations(data, back):
    items = data["items"]
    names = [item["old"] for item in items]
    require({"var/lib/lampos-memory", "var/lib/lampos-eyes"} <= set(names)
            and len(set(names)) == len(items), "missing or repeated store")
    require(not data["moves"]["links"]["entries"] or str(HERMES)[1:] in names,
            "links without Hermes")
    for i in (reversed(range(len(items))) if back else range(len(items))):
        old, new = (path(items[i][key]) for key in ("old", "new"))
        src, dst = (new, old) if back else (old, new)
        if old == HERMES and not back:
            yield from links(data, back)
        yield Op(f"store-{i}-rename", "renameat2", (src, dst))
        yield Op(f"store-{i}-destination-sync", "fsync", (dst.parent,))
        yield Op(f"store-{i}-source-sync", "fsync", (src.parent,))
        if old == HERMES and back:
            yield from links(data, back)


def shape(data):
    layout = [[item["old"], item["new"]] for item in data["items"]]
    links = data["moves"]["links"]["entries"]
    return entry.sha(json.dumps([layout, links], sort_keys=True, separators=(",", ":")).encode())


def rows(direction, data):
    names = list(DECISIONS[direction])
    names.extend(op.name for op in operations(data, direction == "back"))
    return [f"{direction}-{name}-{edge}" for name in names for edge in ("before", "after")]


def locations(root, items, moved, back):
    for i, item in enumerate(items):
        current = "new" if (i in moved) != back else "old"
        for key in ("old", "new"):
            p = root / path(item[key]).relative_to("/")
            if key == current:
                info = p.lstat()
                require([info.st_dev, info.st_ino] == item["original"], "substituted root")
            else:
                require(not os.path.lexists(p), "two public names")


class Observer:
    def __init__(self, direction, target, identity, root=Path("/")):
        self.back = direction == "back"
        self.direction, self.target, self.identity = direction, target, identity
        self.decisions = list(DECISIONS[direction])
        self.queue, self.items, self.moved = [], [], set()
        self.root, self.active, self.pair = root, None, None
        self.shape = None

    def begin(self, call, paths, fds):
        require(self.active is None, "unpaired entry")
        if call in ("renameat", "renameat2") and paths[1] == DATA:
            require(paths[0] == STAGED and self.decisions and not self.queue, "unexpected journal")
            data = entry.read(self.root / STAGED.relative_to("/"))
            name = cuts.classify(cuts.DATA, data, *self.identity, self.back)
            require(name == self.decisions.pop(0), "wrong decision")
            if name in ("moving", "restoring", "withdrawing"):
                require(self.shape in (None, shape(data)), "changed store order")
                self.shape = shape(data)
            if name == "restoring":
                self.items = data["items"]
            if name in ("moving", "withdrawing"):
                self.items = data["items"]
                self.queue = list(operations(data, self.back))
            self.active = Op(name, call, paths)
        elif self.queue:
            op = self.queue[0]
            if call == "fsync" and op.call != "fsync":
                # Journal publication and alias reconciliation also sync parents.
                return False
            require((call, paths) == (op.call, op.paths), "unexpected store operation")
            if call == "renameat2":
                self.pair = fds
            elif call == "symlinkat":
                self.pair = fds
            elif call == "fsync":
                index = 1 if op.name.endswith("-destination-sync") else 0
                require(fds == (self.pair[index],), "wrong parent descriptor")
            elif call == "renameat":
                require(fds == self.pair * 2, "wrong link directory")
            self.active = self.queue.pop(0)
        return self.hit("before")

    def end(self, result):
        if not self.active:
            return False
        require(result == 0, "failed operation")
        op = self.active
        if op.name in DECISIONS[self.direction]:
            data = entry.read(self.root / DATA.relative_to("/"))
            require(cuts.classify(cuts.DATA, data, *self.identity, self.back) == op.name,
                    "unpublished journal")
        elif op.call == "renameat2":
            self.moved.add(int(op.name.split("-")[1]))
        hit = self.hit("after")
        self.active = None
        return hit

    def hit(self, edge):
        if not self.active or self.target != f"{self.direction}-{self.active.name}-{edge}":
            return False
        locations(self.root, self.items, self.moved, self.back)
        return True
