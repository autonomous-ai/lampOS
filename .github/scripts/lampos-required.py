#!/usr/bin/env python3
"""lampOS's required checks, as one result for lamp-voice's merge queue (#9674; the owner, 11 Dec).

The ruleset requires this one result (and the review gate's status) instead of each workflow's jobs: those
workflows skip pull requests their path filters leave out, and a required check that never reports would
hold such a pull request forever. For each watched workflow:
- a pull request whose changed files its `pull_request: paths:` filter takes (GitHub's rule: the last
  pattern a file matches decides, a `!` pattern taking it out) waits for that workflow's run on the head
  and passes only if it succeeded; one the filter leaves out passes without it;
- a merge group always waits for each one's run on the group's commit (merge_group has no path filter).
Missing and unfinished runs stay pending. Each delivery reads fresh results once.
"""
import json
import os
import re
import subprocess
from pathlib import Path

REPO = os.environ.get("GITHUB_REPOSITORY", "autonomous-ai/lampOS")
WATCHED = (".github/workflows/lampos-arm64.yml", ".github/workflows/lampos-clippy.yml")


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


def target(event, data):
    if event == "merge_group":
        return data["merge_group"]["head_sha"], None, False
    if event == "pull_request":
        sha = data["pull_request"]["head"]["sha"]
        numbers = [data["number"]]
    else:
        run = data["workflow_run"]
        if run["path"] not in WATCHED:
            return
        sha = run["head_sha"]
        if run["event"] == "merge_group":
            return sha, None, False
        if run["event"] != "pull_request":
            return
        prs = run["pull_requests"] or api(f"repos/{REPO}/commits/{sha}/pulls")
        numbers = [pr["number"] for pr in prs if pr["base"]["ref"] in ("lamp-voice", "main")]
    for number in numbers:
        pr = api(f"repos/{REPO}/pulls/{number}")
        if pr["state"] == "open" and pr["base"]["ref"] in ("lamp-voice", "main") and pr["head"]["sha"] == sha:
            return sha, number, pr.get("draft", False)


def result(workflow, sha, event):
    name = Path(workflow).name
    rows = api(f"repos/{REPO}/actions/workflows/{name}/runs?head_sha={sha}&event={event}&per_page=10")
    run = max(rows["workflow_runs"], key=lambda r: r["run_number"], default=None)
    if not run or run["status"] != "completed":
        return "pending"
    if run["conclusion"] != "success":
        return "failure"
    if event == "pull_request":
        # A successful workflow with skipped build jobs is not a tested head.
        jobs = api(f"repos/{REPO}/actions/runs/{run['id']}/jobs?per_page=100")["jobs"]
        built = {j["name"] for j in jobs if j["conclusion"] == "success"}
        if name == "lampos-clippy.yml":
            # A skipped draft run can be the latest result on this same SHA
            # while GitHub queues ready_for_review.
            return "success" if "lampOS — clippy, every crate and target (x86 Linux)" in built else "pending"
        prefix = "lampOS — build and test on Linux ARM64 "
        if not all(prefix + suffix in built for suffix in ("(build)", "(release)")) or not any(
                j.startswith(prefix + "(1/") for j in built):
            return "pending"
    return "success"


def evaluate(sha, number, draft=False):
    files = changed(number) if number else None
    results = {}
    for workflow in WATCHED:
        if files is not None:
            patterns = pr_paths(Path(workflow).read_text())
            if patterns is None or not taken(patterns, files):
                continue
            if draft:
                return "pending", "Builds deferred until ready for review"
        results[Path(workflow).stem] = result(workflow, sha, "pull_request" if number else "merge_group")
    state = next((s for s in ("failure", "pending") if s in results.values()), "success")
    return state, ", ".join(f"{k} {v}" for k, v in results.items()) or "Both path filters skipped"


if __name__ == "__main__":
    pair = target(os.environ["GITHUB_EVENT_NAME"], json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text()))
    if pair:
        sha, number, draft = pair
        state, detail = evaluate(sha, number, draft)
        print(sha, state, detail)
        subprocess.run(["gh", "api", "--silent", f"repos/{REPO}/statuses/{sha}",
                        "-f", "context=lampOS required checks", "-f", f"state={state}",
                        "-f", f"description={detail}", "-f",
                        f"target_url=https://github.com/{REPO}/actions/runs/{os.environ['GITHUB_RUN_ID']}"], check=True)
