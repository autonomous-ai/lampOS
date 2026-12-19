"""Only rerun a deferred ARM64 PR run. Never execute PR code with actions:write."""
import json
import os
from pathlib import Path
import re
import subprocess

REPO = os.environ.get("GITHUB_REPOSITORY", "autonomous-ai/lampOS")
ARM = "lampos-arm64.yml"
QUEUES = (11258, 10592)  # Current first, then requests from before the move.


def api(path):
    return json.loads(subprocess.check_output(["gh", "api", f"repos/{REPO}/{path}"]))


def matches(note, sha):
    if note["author_association"] not in ("OWNER", "MEMBER", "COLLABORATOR"):
        return False
    match = re.match(r"READ ASK +([a-f0-9]{10,40})\b", note.get("body") or "")
    return bool(match and sha.startswith(match[1]))


def requested_on(number, sha, since=""):
    page = 1
    while True:
        notes = api(f"issues/{number}/comments?per_page=100&page={page}{since}")
        if any(matches(note, sha) for note in notes):
            return True
        if len(notes) < 100:
            return False
        page += 1


def asked(number, sha):
    if requested_on(number, sha):
        return True
    # Queue asks use the same first-line marker. Ignore comments older than the PR.
    created = api(f"pulls/{number}")["created_at"]
    return any(requested_on(queue, sha, f"&since={created}") for queue in QUEUES)


def start(number, data):
    pr = api(f"pulls/{number}")
    sha = pr["head"]["sha"]
    # A rerun keeps its original draft payload. Ready-for-review gets a fresh run.
    if pr.get("draft"):
        return
    if pr["state"] != "open" or pr["base"]["ref"] not in ("lamp-voice", "main") or pr["head"]["ref"].startswith("first/train-"):
        return
    if "comment" in data and not matches(data["comment"], sha):
        return
    runs = api(f"actions/workflows/{ARM}/runs?head_sha={sha}&event=pull_request&per_page=10")
    run = max(runs["workflow_runs"], key=lambda r: r["run_number"], default=None)
    if not run or run["conclusion"] != "success" or run["run_attempt"] != 1:
        return
    if run["head_sha"] != sha:
        return
    if run["head_branch"] != pr["head"]["ref"] or run["head_repository"]["id"] != pr["head"]["repo"]["id"]:
        return
    jobs = api(f"actions/runs/{run['id']}/jobs?per_page=100")["jobs"]
    if not any(j["name"] == "lampOS — build and test on Linux ARM64 (build)" and
               j["conclusion"] == "skipped" for j in jobs):
        return
    if not asked(number, sha):
        return
    # The PR can close, become a draft or change head while we page through comments.
    live = api(f"pulls/{number}")
    if live["state"] == "open" and not live.get("draft") and live["head"]["sha"] == sha:
        subprocess.run(["gh", "api", "-X", "POST", f"repos/{REPO}/actions/runs/{run['id']}/rerun"], check=True)


def main(event, data):
    if event == "pull_request":
        if asked(data["number"], data["pull_request"]["head"]["sha"]):
            with open(os.environ["GITHUB_OUTPUT"], "a") as out:
                print("ready=yes", file=out)
    elif event == "issue_comment":
        number = data["issue"]["number"]
        if number not in QUEUES:
            start(number, data)
            return
        match = re.match(r"READ ASK +([0-9a-f]{10,40})\b", data["comment"].get("body") or "")
        if match and matches(data["comment"], match[1]):
            for pr in api(f"commits/{match[1]}/pulls"):
                if pr["head"]["sha"].startswith(match[1]):
                    start(pr["number"], data)
    else:
        run = data["workflow_run"]
        if run["path"] == ".github/workflows/" + ARM and run["run_attempt"] == 1:
            for pr in run["pull_requests"] or api(f"commits/{run['head_sha']}/pulls"):
                if pr["head"]["sha"] == run["head_sha"]:
                    start(pr["number"], data)


if __name__ == "__main__":
    main(os.environ["GITHUB_EVENT_NAME"], json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text()))
