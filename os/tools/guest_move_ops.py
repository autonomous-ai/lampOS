"""Match a stopped synthetic guest's updater calls against its v2 journal."""
from dataclasses import dataclass
import os
import json
from pathlib import Path

import guest_cuts as cuts
import guest_move_catalog as catalog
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
    proof = [layout, links]
    # Preserve the original 63-pair plan digest for 21648. Bind the new
    # catalog even if the image journal did not exist on the seed disk.
    fixed = catalog.fixed()
    if catalog.JOURNAL not in fixed:
        proof.append(sorted(fixed.items()))
    return entry.sha(json.dumps(proof, sort_keys=True, separators=(",", ":")).encode())


def slots(seq, parents):
    for i in range(len(parents)):
        yield Op(f"parent-{i}-slot-sync", "fsync", (Path(f"/var/lib/.pai-rename-{seq}/parent-{i}"),))


def parent_ops(seq, parents):
    for i, name in enumerate(parents):
        src = Path(f"/var/lib/.pai-rename-{seq}/parent-{i}")
        dst = path(name)
        yield Op(f"parent-{i}-rename", "renameat2", (src, dst))
        yield Op(f"parent-{i}-destination-sync", "fsync", (dst.parent,))
        yield Op(f"parent-{i}-source-sync", "fsync", (src.parent,))


def rows(direction, data, parents=()):
    names = list(DECISIONS[direction])
    if direction == "back" and parents:
        names.extend(op.name for op in slots(data["sequence"], parents))
        names.append("parents-pinned")
        names.extend(op.name for op in parent_ops(data["sequence"], parents))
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
        self.shape = self.plan = None
        self.parents = []
        self.parent_pins = {}
        self.staged = {}

    def begin(self, call, paths, fds):
        require(self.active is None, "unpaired entry")
        if call in ("renameat", "renameat2") and paths[1] == DATA:
            require(paths[0] == STAGED and self.decisions and not self.queue, "unexpected journal")
            data = entry.read(self.root / STAGED.relative_to("/"))
            name = cuts.classify(cuts.DATA, data, *self.identity, self.back)
            if name in ("restoring", "parents-pinned"):
                pins = data.get("legacy_parents", {})
                if name == "parents-pinned":
                    require(sorted(pins) == self.parents and pins == self.staged,
                            "missing parent pins")
                    self.parent_pins = pins
                    self.queue = list(parent_ops(data["sequence"], self.parents))
                else:
                    self.parents = catalog.missing(self.root, data["items"])
                    require(sorted(pins) == self.parents and all(v == [0, 0] for v in pins.values()),
                            "wrong parent plan")
                    if self.parents:
                        self.decisions.insert(1, "parents-pinned")
                        self.queue = list(slots(data["sequence"], self.parents))
            require(name == self.decisions.pop(0), "wrong decision")
            if name != "retired":
                catalog.validate(self.root, data)
                self.plan = data
                require(self.shape in (None, shape(data)), "drifting store layout")
            if name in ("moving", "restoring", "withdrawing"):
                self.shape = shape(data)
            if name == "restoring":
                self.items = data["items"]
            if name in ("moving", "withdrawing"):
                self.items = data["items"]
                self.queue = list(operations(data, self.back))
            self.active = Op(name, call, paths)
        elif self.queue:
            op = self.queue[0]
            if self.back and call == "symlinkat" and paths[1].parent == Path("/var/lib"):
                # A returning DynamicUser alias is independent of Hermes link edits.
                store = "var/lib/private/" + paths[1].name
                require(paths[1].name.startswith("lampapp-")
                        and self.plan["moves"]["aliases"].get(store) == paths[0]
                        and any(self.items[i]["old"] == store for i in self.moved),
                        "unplanned app alias")
                return False
            slot = op.name.endswith("-slot-sync")
            if slot and call == "fsync" and paths in ((entry.RECORDS,), (Path("/var/lib"),)):
                return False
            if call == "fsync" and op.call != "fsync":
                # Journal publication and alias reconciliation also sync parents.
                return False
            require((call, paths) == (op.call, op.paths), "unexpected store operation")
            if call == "renameat2":
                self.pair = fds
            elif call == "symlinkat":
                self.pair = fds
            elif call == "fsync" and not slot:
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
        if op.name in DECISIONS[self.direction] or op.name == "parents-pinned":
            data = entry.read(self.root / DATA.relative_to("/"))
            require((op.name == "retired" or self.plan == data)
                    and cuts.classify(cuts.DATA, data, *self.identity, self.back) == op.name,
                    "unpublished journal")
        elif op.name.endswith("-slot-sync"):
            parent = self.parents[int(op.name.split("-")[1])]
            info = (self.root / op.paths[0].relative_to("/")).lstat()
            self.staged[parent] = [info.st_dev, info.st_ino]
        elif op.call == "renameat2" and op.name.startswith("parent-"):
            dst = op.paths[1].relative_to("/")
            info = (self.root / dst).lstat()
            require([info.st_dev, info.st_ino] == self.parent_pins[str(dst)], "wrong parent")
        elif op.call == "renameat2":
            self.moved.add(int(op.name.split("-")[1]))
        hit = self.hit("after")
        self.active = None
        return hit

    def hit(self, edge):
        if not self.active or self.target != f"{self.direction}-{self.active.name}-{edge}":
            return False
        if self.plan is not None:
            catalog.validate(self.root, self.plan)
        locations(self.root, self.items, self.moved, self.back)
        return True
