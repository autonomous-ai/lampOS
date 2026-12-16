#!/usr/bin/env python3
"""Fail-full affected-workspace-package planner for the ARM64 PR test archive.

Run at the repository root. Compare the PR merge's first parent with the merge,
or use --diff A B. Only validated plans reach GITHUB_OUTPUT. --filter validates
the transported plan (PICKED_MODE/ARGS/FILTER/MEMBERS), printing all() on damage.
Metadata membership is established by the planner, never inferred from names.
"""
import html
import json
import os
from pathlib import Path
import re
import subprocess
import sys

ALWAYS = {"lamp-cloud", "lamp-voice-eval", "lamp-update"}
SHARED_CRATES = {"msgs", "bus", "ipc"}
READ_DOCS = {
    "lampOS/docs/attention.md",
    "lampOS/docs/brain-build.md",
    "lampOS/docs/control.md",
    "lampOS/docs/endpoint-detection.md",
    "lampOS/docs/endpoint-pilot.md",
    "lampOS/docs/install.md",
    "lampOS/docs/memory.md",
    "lampOS/docs/msgs.md",
    "lampOS/docs/rules.md",
    "lampOS/docs/setup.md",
    "lampOS/docs/skill-format.md",
    "lampOS/docs/skills.md",
    "lampOS/docs/switches.md",
    "lampOS/docs/updates.md",
}
NAME = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_-]*", re.ASCII)
SHA = re.compile(r"(?:[0-9a-f]{40}|[0-9a-f]{64})")


class UnsafePlan(ValueError):
    pass


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True).stdout


def revision(ref):
    value = git("rev-parse", "--verify", "--end-of-options", ref + "^{commit}").decode().strip()
    if not SHA.fullmatch(value):
        raise UnsafePlan("invalid-revision")
    return value


def parse_diff(data):
    """Retain status and both rename/copy paths; never split on whitespace."""
    if not data or not data.endswith(b"\0"):
        raise UnsafePlan("empty-diff" if not data else "malformed-diff")
    fields = data[:-1].split(b"\0")
    records = []
    while fields:
        status = fields.pop(0).decode("ascii", errors="strict")
        if not re.fullmatch(r"[AMDTUXB]|[RC](?:100|[0-9]{1,2})", status):
            raise UnsafePlan("unknown-status")
        count = 2 if status[0] in "RC" else 1
        if len(fields) < count:
            raise UnsafePlan("malformed-diff")
        paths = []
        for _ in range(count):
            path = os.fsdecode(fields.pop(0))
            if not path or path.startswith("/") or any(p in ("", ".", "..") for p in path.split("/")):
                raise UnsafePlan("malformed-diff")
            paths.append(path)
        records.append((status, tuple(paths)))
    return sorted(records)


def whole_reason(path):
    if not path.startswith("lampOS/"):
        return "cross-tree"
    if path == "lampOS/Cargo.lock" or path.endswith("/Cargo.toml"):
        return "manifest-or-lock"
    parts = path.split("/")
    if len(parts) > 3 and parts[1] == "crates":
        return "shared-crate" if parts[2] in SHARED_CRATES else None
    if path in READ_DOCS:
        return "read-document"
    if len(parts) > 2 and parts[1] in ("docs", "builders") and path.endswith(".md"):
        return None
    return "shared-input"


def workspace(meta):
    """Use membership IDs, not all packages; dependency.name is pre-rename."""
    root = Path("lampOS").resolve()
    packages = meta["packages"]
    members = meta["workspace_members"]
    if not isinstance(packages, list) or not isinstance(members, list) or not members:
        raise UnsafePlan("invalid-metadata")
    ids = {p["id"]: p for p in packages}
    if len(ids) != len(packages) or len(set(members)) != len(members):
        raise UnsafePlan("invalid-metadata")
    by_dir, deps = {}, {}
    for mid in members:
        p = ids[mid]
        name = p["name"]
        if not isinstance(name, str) or not NAME.fullmatch(name) or name in deps:
            raise UnsafePlan("invalid-metadata")
        manifest = Path(p["manifest_path"])
        if not manifest.is_absolute() or manifest.name != "Cargo.toml":
            raise UnsafePlan("invalid-metadata")
        directory = manifest.resolve().parent.relative_to(root).as_posix()
        if directory in by_dir:
            raise UnsafePlan("invalid-metadata")
        by_dir[directory] = name
        if not isinstance(p["dependencies"], list):
            raise UnsafePlan("invalid-metadata")
        ds = set()
        for d in p["dependencies"]:
            if (not isinstance(d["name"], str) or not NAME.fullmatch(d["name"])
                    or d.get("kind") not in (None, "normal", "dev", "build")):
                raise UnsafePlan("invalid-metadata")
            ds.add(d["name"])
        deps[name] = ds
    if not ALWAYS <= deps.keys():
        raise UnsafePlan("missing-mandatory")
    return by_dir, {n: ds & deps.keys() for n, ds in deps.items()}


def selected(names, members):
    names = sorted(names)
    return dict(mode="selected", args=" ".join("-p " + n for n in names),
                filter=" | ".join("package(=" + n + ")" for n in names),
                members=" ".join(sorted(members)))


def full():
    return dict(mode="full", args="--workspace", filter="all()", members="")


def validate(plan):
    """Transport guard: strict canonical equality, mandatory and member checks."""
    if set(plan) != {"mode", "args", "filter", "members"}:
        return full()
    if plan == full():
        return plan
    if plan["mode"] != "selected":
        return full()
    try:
        members = plan["members"].split(" ")
        words = plan["args"].split(" ")
        names = words[1::2]
        if (not members or any(not NAME.fullmatch(n) for n in members)
                or members != sorted(set(members))
                or names != sorted(set(names))
                or len(words) % 2 or words[::2] != ["-p"] * len(names)
                or not ALWAYS <= set(names) <= set(members)
                or plan != selected(names, members)):
            return full()
        return plan
    except (TypeError, AttributeError):
        return full()


def changes(argv, evidence):
    if argv:
        if len(argv) != 3 or argv[0] != "--diff":
            raise UnsafePlan("invalid-arguments")
        evidence["base"] = revision(argv[1])
        evidence["head"] = revision(argv[2])
    else:
        evidence["head"] = revision("HEAD")
        parents = git("rev-list", "--parents", "-n", "1", evidence["head"]).decode().split()
        if len(parents) != 3 or parents[0] != evidence["head"]:
            raise UnsafePlan("missing-merge-parent")
        evidence["base"] = revision(parents[1])
    records = parse_diff(git("diff", "--no-ext-diff", "--no-textconv", "--name-status",
                             "-z", evidence["base"], evidence["head"], "--"))
    evidence["changes"] = records
    return records


def quick_tests(argv):
    """x86 checks only direct owners. ARM64 keeps the full fallback and reverse users."""
    paths = {path for _, pair in changes(argv, {}) for path in pair}
    if any(path.startswith("lampOS/") for path in paths):
        raw = subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"],
            cwd="lampOS", text=True)
        by_dir, _ = workspace(json.loads(raw))
        owners = sorted(name for directory, name in by_dir.items()
                        if any(path.startswith(f"lampOS/{directory}/") for path in paths))
        # The serial voice suite can exhaust the hosted x86 job (#10894).
        # Link its tests here and run them on ARM64. Other owners still run.
        if "lamp-voice" in owners:
            owners.remove("lamp-voice")
            yield "lampOS", ["-p", "lamp-voice", "--no-run"]
        if owners:
            yield "lampOS", [arg for name in owners for arg in ("-p", name)]
    if any(path.startswith(".github/tools/lampos-promote/") for path in paths):
        yield ".", ["--manifest-path", ".github/tools/lampos-promote/Cargo.toml"]


def plan(argv, evidence):
    try:
        records = changes(argv, evidence)
    except UnsafePlan as error:
        evidence["reason"] = str(error)
        return full()
    except (OSError, subprocess.SubprocessError, UnicodeError):
        evidence["reason"] = "git-error"
        return full()
    reasons = set()
    for status, paths in records:
        if status not in ("A", "M"):
            reasons.add("deleted-or-moved" if status[0] in "DRC" else "unknown-status")
        for path in paths:
            reason = whole_reason(path)
            if reason:
                reasons.add(reason)
    if reasons:
        evidence["reason"] = ",".join(sorted(reasons))
        return full()
    try:
        raw = subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"],
            cwd="lampOS", check=True, capture_output=True, text=True).stdout
    except (OSError, subprocess.SubprocessError):
        evidence["reason"] = "cargo-error"
        return full()
    try:
        by_dir, deps = workspace(json.loads(raw))
    except UnsafePlan as error:
        evidence["reason"] = str(error)
        return full()
    except (ValueError, KeyError, TypeError, AttributeError):
        evidence["reason"] = "invalid-metadata"
        return full()
    changed = set()
    for _, paths in records:
        for path in paths:
            if path.startswith("lampOS/crates/"):
                owners = [name for directory, name in by_dir.items()
                          if path.startswith("lampOS/" + directory + "/")]
                if len(owners) != 1:
                    evidence["reason"] = "unknown-owner"
                    return full()
                changed.add(owners[0])
    users = {}
    for name, ds in deps.items():
        for d in ds:
            users.setdefault(d, set()).add(name)
    tested, todo = set(changed), list(changed)
    while todo:
        for user in users.get(todo.pop(), ()):
            if user not in tested:
                tested.add(user)
                todo.append(user)
    tested |= ALWAYS
    result = selected(tested, deps)
    if validate(result) != result:
        evidence["reason"] = "invalid-plan"
        return full()
    evidence["reason"] = "affected-and-mandatory"
    evidence["packages"] = sorted(tested)
    return result


def main(argv):
    if argv[:1] == ["--quick"]:
        targets = list(quick_tests(argv[1:]))
        if not targets:
            print("No changed package. Shared inputs are tested on ARM64.")
        if any(cwd == "lampOS" for cwd, _ in targets):
            # Clean once so mixed changes share the same dependency build.
            subprocess.run(["cargo", "clean", "--profile", "dev"], cwd="lampOS", check=True)
        for cwd, args in targets:
            command = ["cargo", "test", "--locked", *args]
            if "--no-run" not in args:
                command += ["--", "--test-threads=1"]
            print(cwd, *command, flush=True)
            subprocess.run(command, cwd=cwd, check=True)
        return
    if argv == ["--filter"]:
        result = validate({key: os.environ.get("PICKED_" + key.upper(), "")
                           for key in full()})
        print(result["filter"])
        return
    evidence = dict(base="unavailable", head="unavailable", changes=[], packages=[])
    result = plan(argv, evidence)
    # JSON escapes controls/newlines; HTML escaping prevents Markdown/HTML injection.
    diagnostic = json.dumps(evidence, sort_keys=True, ensure_ascii=True)
    print(result["args"])
    print(diagnostic, file=sys.stderr)
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a") as stream:
            stream.write("<pre>" + html.escape(diagnostic) + "</pre>\n")
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a") as stream:
            stream.write("".join(key + "=" + value + "\n" for key, value in result.items()))


if __name__ == "__main__":
    main(sys.argv[1:])
