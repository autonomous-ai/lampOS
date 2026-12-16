#!/usr/bin/env python3
"""Every private path between lamp programs, held to a list that may only shrink (#10152, "everything over topics").

    check.py [--base REF] [--repo DIR]

Scans the files git tracks under os/crates and os/deploy (a crate's tests/, benches/ and examples/ and its
tests.rs files left out) for every /run/pai-* path, and checks each against paths.tsv beside this script:
path<TAB>kind<TAB>why, where kind is

- move:  a path between two programs, to go onto the bus;
- moved: one that did, now gone from the code;
- keep:  one that stays, with its reason (a root helper's socket, the file a topic message points to);
- own:   one program's own (a folder, a file only it reads, an example name).

It fails when the code names a path the list doesn't have, when a moved one is named again, or when a listed one
(move, keep, own) is no longer named: mark it moved, or take it off if it was own. With --base REF (the pull
request's base) it also fails when the list gained an entry the base's list didn't have, or an entry changed kind
other than to moved: the list may only shrink. One exception, for the PM alone: a new keep or own entry whose why
cites the PM's ruling as `ruled c<comment id>`, where rulings.tsv beside this script lists that comment for that
path and that kind (a kept file moved to another place, as the PM ruled for camera.jpg), and, by the same ruling, a
move entry that becomes keep (a service the PM ruled stays a direct ask and answer, c7688637392). It prints the goal's number: moved / (move + moved), with keep beside.
Exit 0 when it passes, 1 when it doesn't, 2 on an error.

The installed names were renamed (#10966, the PM's c7765367041): /run/lampos-x and /run/pai-x are one entry,
read in either spelling in the code, in this list and in the base's, and counted once. The updater keeps its old
names for now, so the old spelling is still read: nothing leaves the check by being spelled the old way.
"""
import argparse
import pathlib
import re
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
LIST = HERE / "paths.tsv"
WORKSPACE = HERE.parents[1].name
RULINGS = HERE / "rulings.tsv"
OLD, NEW = "/run/lampos", "/run/pai"   # one family in two spellings (#10966)
PATH = re.compile(r"/run/(?:lampos|pai)(?![a-z0-9])[a-z0-9._/-]*")
KINDS = ("move", "moved", "keep", "own")
RULED = re.compile(r"\bruled (c[0-9]{6,})\b")


def canonical(path):
    """A path under its new name: either spelling is the one entry."""
    return NEW + path[len(OLD):] if path.startswith(OLD) else path


def rulings(text):
    """rulings.tsv's rows as {(comment, path, kind)}; a bad line raises ValueError."""
    found = set()
    for number, line in enumerate(text.splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 4 or not re.fullmatch(r"c[0-9]{6,}", fields[0]) or fields[2] not in ("keep", "own"):
            raise ValueError(f"rulings.tsv line {number}: want comment<TAB>path<TAB>keep|own<TAB>what: {line!r}")
        found.add((fields[0], canonical(fields[1]), fields[2]))
    return found
SCANNED = (".rs", ".service", ".socket", ".path", ".timer", ".conf", ".toml", ".sh", ".py", ".json")


def skipped(name):
    return "/tests/" in name or name.endswith(("_test.rs", "/tests.rs")) or "/benches/" in name or "/examples/" in name


def named(repo):
    """Every /run/pai-* path the sources and units name, in either spelling, with the files that name it."""
    out = subprocess.run(["git", "-C", repo, "ls-files", "os/crates", "os/deploy"],
                         capture_output=True, text=True, check=True).stdout.split()
    found = {}
    for name in out:
        if skipped(name) or not name.endswith(SCANNED):
            continue
        try:
            text = (pathlib.Path(repo) / name).read_text(encoding="utf-8")
        except (UnicodeDecodeError, FileNotFoundError):
            continue
        for hit in PATH.finditer(text):
            path = canonical(re.sub(r"[./-]+$", "", hit.group(0)))
            if path != NEW:
                found.setdefault(path, set()).add(name)
    return found


def parse(text):
    """paths.tsv's entries as {path: (kind, why)}; a bad line raises ValueError."""
    entries = {}
    for number, line in enumerate(text.splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 3 or fields[1] not in KINDS or not fields[2].strip():
            raise ValueError(f"paths.tsv line {number}: want path<TAB>kind<TAB>why, kind one of {KINDS}: {line!r}")
        path = canonical(fields[0])
        if path in entries:
            raise ValueError(f"paths.tsv line {number}: {fields[0]} listed twice")
        entries[path] = (fields[1], fields[2])
    return entries


def problems(found, entries, base=None, ruled=frozenset()):
    """What fails: the code against the list, and, with the base's list, the list against the base's."""
    why = []
    for path in sorted(found):
        if path not in entries:
            why.append(f"{path}: named by {', '.join(sorted(found[path]))}, not on the list. A new private path "
                       "between programs goes onto the bus instead; one program's own file is listed as own")
        elif entries[path][0] == "moved":
            why.append(f"{path}: listed as moved, but named again by {', '.join(sorted(found[path]))}")
    for path, (kind, _) in sorted(entries.items()):
        if kind != "moved" and path not in found:
            why.append(f"{path}: listed as {kind} but no longer named: mark it moved" +
                       (", or take it off" if kind == "own" else ""))
    if base is not None:
        for path, (kind, _) in sorted(entries.items()):
            if path not in base:
                # Only a keep or own entry the PM ruled on, by its comment: never a new path between programs.
                cited = RULED.search(entries[path][1])
                if kind in ("keep", "own") and cited and (cited.group(1), path, kind) in ruled:
                    continue
                why.append(f"{path}: a new entry ({kind}); the list may only shrink")
            elif kind != base[path][0] and kind != "moved":
                # The same exception: a move the PM ruled to stay (a service, #10152), by its comment.
                cited = RULED.search(entries[path][1])
                if (base[path][0] == "move" and kind == "keep" and cited
                        and (cited.group(1), path, kind) in ruled):
                    continue
                why.append(f"{path}: {base[path][0]} -> {kind}; an entry may only become moved")
    return why


def number(entries):
    kinds = [kind for kind, _ in entries.values()]
    moved, move, keep = kinds.count("moved"), kinds.count("move"), kinds.count("keep")
    total = move + moved
    share = f"{100 * moved / total:.0f}%" if total else "n/a"
    return f"moved {moved} of {total} ({share}); keep {keep}; own {kinds.count('own')}"


def workspace_at(repo, ref):
    """Compare the original inventory even across a workspace rename."""
    if not ref:
        return WORKSPACE
    folders = subprocess.check_output(
        ["git", "-C", repo, "ls-tree", "-d", "--name-only", ref], text=True).splitlines()
    return WORKSPACE if WORKSPACE in folders else "lampOS"


def product_sockets(repo, ref=None):
    """Count each path once, even in comments. Socket activation units are a separate inventory."""
    result = subprocess.run(
        ["git", "-C", repo, "grep", "-h", "-F", ".sock",
         *([ref] if ref else []), "--", f"{workspace_at(repo, ref)}/deploy/product/*.service"],
        text=True, capture_output=True)
    if result.returncode not in (0, 1):  # git grep exits 1 for no matches
        raise ValueError(result.stderr.strip())
    sockets = set(re.findall(r"/[\w./@%+-]+[.]sock\b", result.stdout))
    # Older app units bind the directory and rely on control's default.
    # Count that endpoint once, whether or not the unit also spells it out.
    default = subprocess.run(
        ["git", "-C", repo, "grep", "-h", "^pub const SOCKET:", *([ref] if ref else []),
         "--", f"{workspace_at(repo, ref)}/crates/control/src/app_socket.rs"],
        text=True, capture_output=True)
    if default.returncode not in (0, 1):
        raise ValueError(default.stderr.strip())
    sockets.update(re.findall(r'"(/[\w./@%+-]+[.]sock)"', default.stdout))
    return sockets


def socket_problems(current, previous):
    if len(current) <= len(previous):
        return []
    return [f"product service sockets rose from {len(previous)} to {len(current)}. "
            f"New paths: {', '.join(sorted(current - previous))}"]


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--repo", default=str(HERE.parents[2]), help="the repository's root (default: this one)")
    parser.add_argument("--base", help="the base ref whose paths.tsv this one may only shrink from")
    args = parser.parse_args()
    try:
        entries = parse(LIST.read_text(encoding="utf-8"))
        base = None
        if args.base:
            inventory = f"{workspace_at(args.repo, args.base)}/tools/private-path-check/paths.tsv"
            shown = subprocess.run(["git", "-C", args.repo, "show", f"{args.base}:{inventory}"],
                                   capture_output=True, text=True)
            base = parse(shown.stdout) if shown.returncode == 0 else None   # no list at the base yet: nothing to shrink
        ruled = rulings(RULINGS.read_text(encoding="utf-8")) if RULINGS.exists() else set()
        why = problems(named(args.repo), entries, base, ruled)
        current = product_sockets(args.repo)
        previous = product_sockets(args.repo, args.base or "HEAD")
        print(f"product service sockets: {len(current)} (base {len(previous)})")
        why.extend(socket_problems(current, previous))
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"private-path-check: {error}", file=sys.stderr)
        return 2
    print(f"private-path-check: {number(entries)}")
    for line in why:
        print(f"  {line}")
    return 1 if why else 0


if __name__ == "__main__":
    sys.exit(main())
