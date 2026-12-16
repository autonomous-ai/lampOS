"""Retire only pull_request runs for a closed PR. Never cancel branch pushes."""
import json
import os
from pathlib import Path
import subprocess
from urllib.parse import urlencode


def api(path, *args):
    return subprocess.check_output(["gh", "api", f"repos/{os.environ['GITHUB_REPOSITORY']}/{path}", *args])


def pages(path, **query):
    data = api(path + "?" + urlencode(dict(query, per_page=100)), "--paginate", "--slurp")
    return json.loads(data)


def belongs(run, pr, shared):
    head = pr["head"]
    if (run["event"] != "pull_request" or run["status"] not in ("queued", "in_progress", "waiting", "pending", "requested")
            or run["head_branch"] != head["ref"] or head["ref"].startswith("first/train-")
            or (run["head_repository"] or {}).get("id") != head["repo"]["id"]
            or not pr["created_at"] <= run["created_at"] <= pr["closed_at"]):
        return False
    # GitHub often drops the PR link at merge. In that case require the
    # exact final revision and no open PR sharing this source branch.
    numbers = {p["number"] for p in run["pull_requests"]}
    if numbers:
        return numbers == {pr["number"]}
    return not shared and run["head_sha"] == head["sha"]


def retire(pr):
    number = pr["number"]
    head = pr["head"]
    if not head["repo"] or not pr["closed_at"]:
        return
    source = head["repo"]["owner"]["login"] + ":" + head["ref"]
    shared = any(pages("pulls", state="open", head=source))
    runs = pages("actions/runs", event="pull_request", branch=head["ref"])
    for page in runs:
        for run in page["workflow_runs"]:
            if not belongs(run, pr, shared):
                continue
            current = json.loads(api(f"pulls/{number}"))
            if current["state"] != "closed" or current["closed_at"] != pr["closed_at"]:
                return
            path = f"actions/runs/{run['id']}"
            try:
                api(path + "/cancel", "-X", "POST")
                print(f"Requested cancellation of {run['id']} for closed PR {number}")
            except subprocess.CalledProcessError:
                if json.loads(api(path))["status"] != "completed":
                    raise


if __name__ == "__main__":
    retire(json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())["pull_request"])
