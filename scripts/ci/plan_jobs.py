#!/usr/bin/env python3
"""Observe V1 job ownership only; no output controls workflow execution."""
import html
import json
import os
from pathlib import PurePosixPath
import re
import subprocess
import sys

JOBS = ("go", "imager", "python", "web")
SHA = re.compile(r"(?:[0-9a-f]{40}|[0-9a-f]{64})")
BUILD_NAMES = {"Makefile", "Dockerfile", "go.mod", "go.sum", "Cargo.toml", "Cargo.lock",
               "package.json", "package-lock.json", "pnpm-lock.yaml", "yarn.lock",
               "pyproject.toml", "setup.py", "setup.cfg", "uv.lock", "poetry.lock",
               "build.sh", "build.py", "CMakeLists.txt", "meson.build"}
CONFIG_SUFFIXES = {".json", ".jsonc", ".json5", ".toml", ".yaml", ".yml", ".ini", ".cfg"}


class UnsafeDiff(ValueError):
    pass


def full(reason, base="unavailable", head="unavailable", changes=()):
    return dict(shadow=True, mode="full", jobs=list(JOBS), reasons=[reason],
                base=base, head=head, changes=list(changes))


def git(*args):
    return subprocess.run(["git", "--no-optional-locks", "-c", "core.fsmonitor=false", *args],
                          check=True, capture_output=True, timeout=15).stdout


def revision(ref):
    if not isinstance(ref, str) or not SHA.fullmatch(ref) or set(ref) == {"0"}:
        raise UnsafeDiff("missing-revision")
    resolved = git("rev-parse", "--verify", "--end-of-options", ref + "^{commit}").decode().strip()
    if not SHA.fullmatch(resolved):
        raise UnsafeDiff("invalid-revision")
    return resolved


def parse_diff(data):
    if not data:
        raise UnsafeDiff("empty-diff")
    if not data.endswith(b"\0"):
        raise UnsafeDiff("malformed-diff")
    fields, index, changes = data[:-1].split(b"\0"), 0, []
    while index < len(fields):
        status = fields[index].decode("ascii")
        index += 1
        if not re.fullmatch(r"[AMDTUXB]|[RC](?:100|[0-9]{1,2})", status):
            raise UnsafeDiff("unknown-status")
        count = 2 if status[0] in "RC" else 1
        if index + count > len(fields):
            raise UnsafeDiff("malformed-diff")
        paths = [os.fsdecode(p) for p in fields[index:index + count]]
        index += count
        if any(not p or p.startswith("/") or any(x in ("", ".", "..") for x in p.split("/")) for p in paths):
            raise UnsafeDiff("malformed-diff")
        changes.append((status, tuple(paths)))
    return sorted(changes)


def ownership(path):
    """Conservative directory contracts, including non-code embedded inputs."""
    name = PurePosixPath(path).name
    if "/" not in path:
        return set(JOBS), "root-input"
    # Configuration/data formats may feed generators or cross-language builds.
    # Unknown configuration is deliberately full, never inferred to be local.
    if (name in BUILD_NAMES or name.endswith(".lock") or name.startswith("requirements")
            or PurePosixPath(name).suffix.lower() in CONFIG_SUFFIXES
            or "config" in name.lower() or name.lower().endswith("rc")):
        return set(JOBS), "build-input"
    if path.startswith(".github/"):
        return set(JOBS), "workflow-input"
    if path.startswith(("scripts/ci/", "scripts/imager/")) and not path.startswith("scripts/imager/tests/"):
        return set(JOBS), "build-input"
    if path.startswith("system/web/"):
        jobs, reason = {"go", "web"}, "web-and-server"
    elif path.startswith(("system/", "runtimes/", "hal/")):
        # Runtime Go embeds shell, JS, Python and resource files; Python also
        # tests patches generated from Go. Never classify by extension alone.
        jobs, reason = {"go", "python"}, "runtime-and-python-contracts"
    elif path.startswith("scripts/imager/tests/"):
        jobs, reason = {"imager"}, "image-contracts"
    elif path.startswith(("robots/", "skills/", "config/", "docs/", "lampOS/")):
        return set(JOBS), "shared-input"
    else:
        return set(JOBS), "unknown-owner"
    # The existing Python gate compiles every tracked .py file, not only HAL.
    if path.endswith(".py"):
        jobs.add("python")
    return jobs, reason


def classify(changes, base, head):
    jobs, reasons, diagnostics = set(), set(), []
    for status, paths in changes:
        owners = set()
        if status not in ("A", "M"):
            reasons.add("deleted-or-moved" if status[0] in "DRC" else "unknown-status")
            jobs.update(JOBS)
        for path in paths:
            selected, reason = ownership(path)
            owners.update(selected)
            reasons.add(reason)
        jobs.update(owners)
        diagnostics.append(dict(status=status, paths=list(paths), owners=sorted(owners)))
    if not jobs:
        return full("empty-diff", base, head)
    return dict(shadow=True, mode="full" if jobs == set(JOBS) else "selected",
                jobs=sorted(jobs), reasons=sorted(reasons), base=base, head=head,
                changes=diagnostics)


def plan(event, base_ref, head_ref):
    base = head = "unavailable"
    try:
        if event not in ("pull_request", "push"):
            return full("unsupported-event")
        head = revision(head_ref)
        if event == "pull_request":
            parents = git("rev-list", "--parents", "-n", "1", head).decode().split()
            if len(parents) != 3 or parents[0] != head:
                return full("missing-merge-parent", base, head)
            base = revision(parents[1])
        else:
            base = revision(base_ref)
        changes = parse_diff(git("diff", "--no-ext-diff", "--no-textconv", "--name-status",
                                 "-z", base, head, "--"))
        return classify(changes, base, head)
    except UnsafeDiff as error:
        return full(str(error), base, head)
    except (OSError, subprocess.SubprocessError, UnicodeError):
        return full("git-error", base, head)
    except Exception:
        # Observation must fail full, even for an unexpected planner defect.
        return full("planner-error", base, head)


def main(argv):
    result = (plan(os.environ.get("EVENT_NAME"), os.environ.get("BASE_REVISION"),
                   os.environ.get("HEAD_REVISION")) if argv in ([], ["--summary"])
              else full("invalid-arguments"))
    encoded = json.dumps(result, sort_keys=True, ensure_ascii=True)
    print("<pre>" + html.escape(encoded) + "</pre>" if argv == ["--summary"] else encoded)


if __name__ == "__main__":
    main(sys.argv[1:])
