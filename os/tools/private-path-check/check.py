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

    check.py --brain [--repo DIR]

The goal "brain data over bus topics" (#10724): checks brain-paths.tsv beside this script, one row per path of data
between the lamp and its brain, against the code (every anchor still there; a bus row has its `const TOPIC` on a code line in an impl and a publisher_declared anchor of that type; an out row cites its ruling; no duplicate row), and
prints bus n / all rows not ruled out, overall and per engine.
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
    return set(re.findall(r"/[\w./@%+-]+[.]sock\b", result.stdout))


def socket_problems(current, previous):
    if len(current) <= len(previous):
        return []
    return [f"product service sockets rose from {len(previous)} to {len(current)}. "
            f"New paths: {', '.join(sorted(current - previous))}"]


BRAIN = HERE / "brain-paths.tsv"
BRAIN_RULINGS = HERE / "brain-rulings.tsv"
STATES = ("bus", "not", "out")
DIRECTIONS = ("in", "out", "both")


def brain_rows(text):
    """brain-paths.tsv's rows as dicts, anchors as [(file, string)]; a bad line raises ValueError."""
    rows = []
    for number, line in enumerate(text.splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        fields = line.split("\t")
        if len(fields) != 6 or fields[4] not in STATES or fields[2] not in DIRECTIONS or not all(fields):
            raise ValueError(f"brain-paths.tsv line {number}: want engine, path, direction {DIRECTIONS}, transport, "
                             f"state {STATES}, anchors: {line!r}")
        anchors = [tuple(a.split(":", 1)) for a in fields[5].split(" && ")]
        if not all(len(a) == 2 and all(a) for a in anchors):
            raise ValueError(f"brain-paths.tsv line {number}: an anchor is file:string: {fields[5]!r}")
        rows.append(dict(engine=fields[0], path=fields[1], direction=fields[2], transport=fields[3],
                         state=fields[4], anchors=anchors))
    return rows


def brain_problems(rows, read, rulings=None):
    """Stale anchors; a bus row needs `const TOPIC: &str = "<topic>"` on a code line in an impl X and a
    publisher_declared(X::TOPIC anchor; no duplicate row; an out row cites a listed ruling. read(file) gives the
    text or None; rulings is the set of comment ids brain-rulings.tsv lists (None: the file's)."""
    rulings = brain_rulings() if rulings is None else rulings
    why = []
    seen = set()
    for row in rows:
        name = f"{row['engine']} / {row['path']}"
        key = (row["engine"], row["path"], row["direction"])
        if key in seen:
            why.append(f"{name}: a second row for the same engine, path and direction")
        seen.add(key)
        for file, string in row["anchors"]:
            text = read(file)
            if text is None:
                why.append(f"{name}: {file} not found")
            elif string not in text:
                why.append(f"{name}: {string!r} no longer in {file}: update the row")
        if row["state"] == "bus":
            quoted = f'"{row["transport"]}"'
            topic = re.compile(r"\bconst\s+TOPIC\s*:\s*&(?:'static\s+)?str\s*=\s*" + re.escape(quoted))
            topics = [(f, n) for f, s in row["anchors"] if quoted in s and not skipped("/" + f)
                      for n in [topic_line(read(f), s, topic)] if n is not None]
            if not topics:
                why.append(f"{name}: state bus, but no anchor has `const TOPIC: &str = {quoted}` on a code line "
                           f"(not a test file)")
                continue
            owner = owner_type(read(topics[0][0]), *topics[0][1])
            publisher = re.compile(rf"publisher_declared\(\s*(?:\w+::)*{owner}::TOPIC\b") if owner else None
            if owner is None:
                why.append(f"{name}: {quoted} is not in an impl block, so its publisher cannot be tied to it")
            elif not any("publisher_declared" in s and publisher.search(code_window(read(f), s))
                         for f, s in row["anchors"]):
                why.append(f"{name}: state bus, but no publisher_declared anchor names {owner}::TOPIC")
        if row["state"] == "out":
            cited = RULED.search(row["path"] + " " + row["transport"])
            if not cited or cited.group(1) not in rulings:
                why.append(f"{name}: state out needs 'ruled c<id>' with an id listed in brain-rulings.tsv")
    return why


def brain_rulings():
    """The comment ids brain-rulings.tsv lists: id<TAB>issue<TAB>what it ruled."""
    return {line.split("\t")[0] for line in BRAIN_RULINGS.read_text(encoding="utf-8").splitlines()
            if line.strip() and not line.startswith("#")}


TEST_CFG = re.compile(r"#\[cfg\((?:test|(?:all|any)\([^\]]*(?<!not\()\btest\b[^\]]*)\)\]\s*(?:#\[[^\]]*\]\s*)*"
                      r"(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*")


def code_only(text):
    """text with comments and test mods blanked, newlines kept: // to the line's end (not after ':'), /* ... */
    across lines, and each #[cfg(test)] / #[cfg(all(test, ..))] mod to its `;` or closing brace."""
    text, out, i, block = text or "", [], 0, False
    while i < len(text):
        if block:
            end = text.find("*/", i)
            stop = len(text) if end < 0 else end + 2
            out.append("".join(c for c in text[i:stop] if c == "\n"))
            block, i = end < 0, stop
        elif text.startswith("/*", i):
            block, i = True, i + 2
        elif text.startswith("//", i) and (i == 0 or text[i - 1] != ":"):
            end = text.find("\n", i)
            i = len(text) if end < 0 else end
        else:
            out.append(text[i])
            i += 1
    code = "".join(out)
    for found in reversed(list(TEST_CFG.finditer(code))):
        stop = found.end() + 1 if code[found.end():found.end() + 1] == ";" else closing(code, found.end())
        code = code[:found.start()] + re.sub(r"[^\n]", "", code[found.start():stop]) + code[stop:]
    return code


def no_strings(code):
    """code with the insides of "..." and '.' literals blanked to spaces, the same length.
    ponytail: raw strings r#"..."# are not handled."""
    blank = lambda m: m.group(0)[0] + re.sub(r"[^\n]", " ", m.group(0)[1:-1]) + m.group(0)[-1]
    return re.sub(r"'(?:\\.|[^'\\\n])'", blank, re.sub(r'"(?:\\.|[^"\\])*"', blank, code))


def closing(code, start):
    """The index just past the brace that closes the first { at or after start (braces in literals ignored);
    len(code) when it never closes."""
    plain, depth = no_strings(code), 0
    for end in range(plain.find("{", start) if "{" in plain[start:] else len(code), len(code)):
        depth += (plain[end] == "{") - (plain[end] == "}")
        if depth == 0:
            return end + 1
    return len(code)


def topic_line(text, string, topic):
    """(line number, column) of topic in the first line holding string whose code matches it, or None.
    ponytail: a string literal holding // or /* ends the code early."""
    raw, code = (text or "").splitlines(), code_only(text).splitlines()
    return next(((n, found.start()) for n, line in enumerate(raw) if string in line and n < len(code)
                 for found in [topic.search(code[n])] if found), None)


def code_window(text, string):
    """The code of the line holding string and the two after it."""
    raw, code = (text or "").splitlines(), code_only(text).splitlines()
    for n, line in enumerate(raw):
        if string in line and n < len(code):
            return "\n".join(code[n:n + 3])
    return ""


def owner_type(text, line, column=0):
    """The type of the innermost `impl X {` / `impl<T> Tr for X<T> where .. {` block holding that line and column
    of text, or None."""
    code = code_only(text)
    plain = no_strings(code)
    at = sum(len(l) + 1 for l in code.split("\n")[:line]) + column
    best = None
    for found in re.finditer(r"^[ \t]*(?:unsafe[ \t]+)?impl\b", plain, re.M):   # a block starts its line
        start = plain.find("{", found.end())
        if start < 0 or start > at:
            continue
        if closing(code, start) > at and (best is None or start > best[0]):
            best = (start, plain[found.end():start])
    if best is None:
        return None
    head = re.sub(r"\bwhere\b.*", "", best[1].replace("->", "  "), flags=re.S).strip()
    if head.startswith("<"):                       # the impl's own generics, balanced
        depth = 0
        for n, c in enumerate(head):
            depth += (c == "<") - (c == ">")
            if depth == 0:
                head = head[n + 1:]
                break
    head = head.split(" for ")[-1] if " for " in f" {head} " else head
    found = re.match(r"[&\s]*(?:dyn\s+)?([A-Za-z_][\w:]*)", head)
    return found.group(1).split("::")[-1] if found else None


def brain_number(rows):
    """The goal's lines: bus / counted (rows not ruled out), overall, then per engine."""
    def share(part):
        counted = [r for r in part if r["state"] != "out"]
        bus = sum(r["state"] == "bus" for r in counted)
        return f"{bus}/{len(counted)}" + (f" ({100 * bus / len(counted):.0f}%)" if counted else "")
    out = sum(r["state"] == "out" for r in rows)
    lines = [f"brain over bus topics: bus {share(rows)}; {len(rows)} rows, {out} out (ruled out of the count)"]
    for engine in dict.fromkeys(r["engine"] for r in rows):
        lines.append(f"  {engine}: {share([r for r in rows if r['engine'] == engine])}")
    return lines


def brain(repo):
    def read(file):
        try:
            return (pathlib.Path(repo) / file).read_text(encoding="utf-8")
        except FileNotFoundError:
            return None
    try:
        rows = brain_rows(BRAIN.read_text(encoding="utf-8"))
        why = brain_problems(rows, read)
    except (OSError, ValueError) as error:
        print(f"private-path-check: {error}", file=sys.stderr)
        return 2
    print("\n".join(brain_number(rows)))
    for line in why:
        print(f"  {line}")
    return 1 if why else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--repo", default=str(HERE.parents[2]), help="the repository's root (default: this one)")
    parser.add_argument("--base", help="the base ref whose paths.tsv this one may only shrink from")
    parser.add_argument("--brain", action="store_true", help="score brain-paths.tsv instead (#10724)")
    args = parser.parse_args()
    if args.brain:
        return brain(args.repo)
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
