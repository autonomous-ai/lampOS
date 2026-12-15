#!/usr/bin/env python3
"""lampOS's required checks, as one result for lamp-voice's merge queue (#9674; the owner, 11 Dec).

    lampos-required.py --pr N --sha HEAD          a pull request into lamp-voice
    lampos-required.py --merge-group --sha SHA    a merge group's commit

The ruleset requires this one result (and the review gate's status) instead of each workflow's jobs: those
workflows skip pull requests their path filters leave out, and a required check that never reports would
hold such a pull request forever. For each watched workflow:
- a pull request whose changed files its `pull_request: paths:` filter takes (GitHub's rule: the last
  pattern a file matches decides, a `!` pattern taking it out) waits for that workflow's run on the head
  and passes only if it succeeded; one the filter leaves out passes without it;
- a merge group always waits for each one's run on the group's commit (merge_group has no path filter).
A run that hasn't started within START_WAIT, or isn't done within DONE_WAIT, fails. Exit 0 or 1; 2 on an
error.
"""
import argparse
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

REPO = os.environ.get("GITHUB_REPOSITORY", "autonomous-ai/lampOS")
WATCHED = (".github/workflows/lampos-arm64.yml", ".github/workflows/lampos-clippy.yml")
START_WAIT = 15 * 60
DONE_WAIT = 150 * 60
POLL = 30


def api(path):
    out = subprocess.run(["gh", "api", path], capture_output=True, text=True)
    if out.returncode:
        raise RuntimeError(f"gh api {path}: {out.stderr.strip()}")
    return json.loads(out.stdout)


def pr_paths(workflow_text):
    """The `pull_request:` trigger's `paths:` patterns, in order ([] if it has none: every file)."""
    lines = workflow_text.split("\n")
    start = next((i for i, l in enumerate(lines) if re.match(r"^  pull_request:\s*$", l)), None)
    if start is None:
        return None  # no pull_request trigger
    patterns = []
    for line in lines[start + 1:]:
        if re.match(r"^  \S", line) or re.match(r"^\S", line):
            break  # the next trigger, or the end of `on:`
        inline = re.match(r"^\s+paths:\s*\[(.*)\]\s*$", line)
        if inline:
            return [p.strip().strip("'\"") for p in inline.group(1).split(",") if p.strip()]
        item = re.match(r"^\s+-\s*['\"]?([^'\"#]+?)['\"]?\s*(#.*)?$", line)
        if item and patterns is not None and in_paths(lines, start, line):
            patterns.append(item.group(1))
    return patterns


def in_paths(lines, start, line):
    """Whether this list item sits under `paths:` (not `branches:` or `types:`)."""
    at = lines.index(line, start)
    for back in range(at - 1, start, -1):
        key = re.match(r"^\s+(\w[\w-]*):", lines[back])
        if key:
            return key.group(1) == "paths"
    return False


def glob(pattern):
    """GitHub's filter glob as a regex: `**` any path, `*` any name part, `?` one character."""
    out, i = "", 0
    while i < len(pattern):
        if pattern.startswith("**", i):
            out += ".*"
            i += 2
            if pattern.startswith("/", i):
                out, i = out + "(?:/|)", i + 1
        elif pattern[i] == "*":
            out, i = out + "[^/]*", i + 1
        elif pattern[i] == "?":
            out, i = out + "[^/]", i + 1
        else:
            out, i = out + re.escape(pattern[i]), i + 1
    return re.compile(out + r"\Z")


def taken(patterns, files):
    """Whether a path filter takes any of the files: the last matching pattern decides each file."""
    if not patterns:
        return True
    compiled = [(p.startswith("!"), glob(p.lstrip("!"))) for p in patterns]
    for name in files:
        decided = False
        for negated, regex in compiled:
            if regex.match(name):
                decided = not negated
        if decided:
            return True
    return False


def changed(number):
    files, page = [], 1
    while True:
        batch = api(f"repos/{REPO}/pulls/{number}/files?per_page=100&page={page}")
        files += [f["filename"] for f in batch]
        if len(batch) < 100:
            return files
        page += 1


def wait_for(workflow, sha, event):
    """The workflow's run on `sha` for `event`, once done: (ok, why)."""
    name = Path(workflow).name
    began = time.monotonic()
    while True:
        runs = api(f"repos/{REPO}/actions/workflows/{name}/runs?head_sha={sha}&event={event}&per_page=10")
        runs = sorted(runs.get("workflow_runs", []), key=lambda r: r["run_number"])
        if runs:
            run = runs[-1]
            if run["status"] == "completed":
                ok = run["conclusion"] == "success"
                return ok, f"{name} {run['conclusion']} ({run['html_url']})"
            if time.monotonic() - began > DONE_WAIT:
                return False, f"{name} not done within {DONE_WAIT // 60} min ({run['html_url']})"
        elif time.monotonic() - began > START_WAIT:
            return False, f"{name} has no {event} run on {sha[:10]} after {START_WAIT // 60} min"
        time.sleep(POLL)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--pr", type=int)
    parser.add_argument("--merge-group", action="store_true")
    parser.add_argument("--sha", required=True)
    parser.add_argument("--root", default=".", help="where the watched workflows are read")
    args = parser.parse_args()
    if not (args.pr or args.merge_group):
        parser.error("--pr or --merge-group")
    try:
        files = None if args.merge_group else changed(args.pr)
        event = "merge_group" if args.merge_group else "pull_request"
        bad = 0
        for workflow in WATCHED:
            if files is not None:
                patterns = pr_paths((Path(args.root) / workflow).read_text())
                if patterns is None or not taken(patterns, files):
                    print(f"{Path(workflow).name}: not run for this pull request's files: passes without it")
                    continue
            ok, why = wait_for(workflow, args.sha, event)
            print(("PASS " if ok else "FAIL ") + why, flush=True)
            bad += not ok
    except RuntimeError as error:
        print(f"required checks: {error}", file=sys.stderr)
        return 2
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
