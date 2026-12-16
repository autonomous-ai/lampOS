#!/usr/bin/env python3
"""Offline checks of lampos-reuse.py's decision (#6556): a fake GitHub API."""
import copy
import importlib.util
from pathlib import Path

spec = importlib.util.spec_from_file_location("reuse", Path(__file__).with_name("lampos-reuse.py"))
reuse = importlib.util.module_from_spec(spec)
spec.loader.exec_module(reuse)

REPO = "autonomous-ai/lampOS"
PUSH, HEAD, TESTED, BASE = "a" * 40, "b" * 40, "c" * 40, "d" * 40
TREE = "e" * 40
KEY = "lampos-arm64-u2204-" + "1" * 64 + "-" + "2" * 40


def world():
    run = {"id": 7, "run_attempt": 1, "head_sha": HEAD, "head_branch": "first/train-900", "event": "pull_request",
           "path": reuse.WORKFLOW, "repository": {"full_name": REPO}, "status": "completed", "conclusion": "success"}
    job = lambda name: {"name": name, "conclusion": "success"}  # noqa: E731
    return {
        f"commits/{PUSH}/pulls": [{"number": 900, "merged_at": "2026-11-12T00:00:00Z", "merge_commit_sha": PUSH,
                                   "base": {"ref": reuse.BRANCH},
                                   "head": {"sha": HEAD, "ref": "first/train-900", "repo": {"full_name": REPO}}}],
        f"actions/workflows/lampos-arm64.yml/runs?event=pull_request&head_sha={HEAD}&per_page=30": {"workflow_runs": [run]},
        "actions/runs/7/attempts/1/jobs?per_page=100": {"jobs": [job(reuse.BUILD), job(reuse.RELEASE)] + [job(f"{reuse.ARM64}{i}/3)") for i in (1, 2, 3)]},
        "actions/runs/7/artifacts?per_page=100": {"artifacts": [
            {"name": f"lampos-arm64-{HEAD}", "expired": False},
            {"name": f"lampos-arm64-tested-{TESTED}", "expired": False},
            {"name": "lampos-arm64-tests", "expired": False},
            {"name": f"lampos-arm64-cache-key-build-{KEY}", "expired": False},
            {"name": "lampos-arm64-cache-key-release-none", "expired": False}]},
        f"actions/caches?key={KEY}&per_page=100": {"actions_caches": [
            {"key": KEY, "ref": f"refs/heads/{reuse.BRANCH}"},
            {"key": KEY + "0", "ref": "refs/pull/900/merge"}]},  # another key: a prefix match
        f"git/commits/{TESTED}": {"tree": {"sha": TREE}, "parents": [{"sha": BASE}, {"sha": HEAD}]},
        f"git/commits/{PUSH}": {"tree": {"sha": TREE}, "parents": [{"sha": BASE}, {"sha": HEAD}]},
        # No merge group ran on the push: the train path decides.
        f"actions/workflows/lampos-arm64.yml/runs?event=merge_group&head_sha={PUSH}&per_page=30": {"workflow_runs": []},
    }


def queued():
    """lamp-voice's merge queue pushed its group's own commit PUSH, whose ARM64 run 8 built and tested it."""
    w = world()
    job = lambda name: {"name": name, "conclusion": "success"}  # noqa: E731
    w[f"actions/workflows/lampos-arm64.yml/runs?event=merge_group&head_sha={PUSH}&per_page=30"] = {"workflow_runs": [
        {"id": 8, "run_attempt": 1, "head_sha": PUSH, "head_branch": f"gh-readonly-queue/{reuse.BRANCH}/pr-901-{BASE}",
         "event": "merge_group", "path": reuse.WORKFLOW, "repository": {"full_name": REPO},
         "status": "completed", "conclusion": "success"}]}
    w["actions/runs/8/attempts/1/jobs?per_page=100"] = {"jobs": [job(reuse.BUILD), job(reuse.RELEASE)] + [
        job(f"{reuse.ARM64}{i}/3)") for i in (1, 2, 3)]}
    w["actions/runs/8/artifacts?per_page=100"] = {"artifacts": [
        {"name": f"lampos-arm64-{PUSH}", "expired": False},
        {"name": f"lampos-arm64-tested-{PUSH}", "expired": False},
        {"name": f"lampos-arm64-cache-key-build-{KEY}", "expired": False},
        {"name": "lampos-arm64-cache-key-release-none", "expired": False}]}
    return w


def decide(w):
    return reuse.decide(lambda path: copy.deepcopy(w[path]), PUSH, REPO)


def refused(w, words):
    try:
        decide(w)
    except reuse.Refused as refusal:
        assert words in str(refusal), (words, str(refusal))
        return
    raise AssertionError(f"reused, expected a refusal: {words}")


# Same tree: reuse the run's binaries artifact.
run_id, artifact, _ = decide(world())
assert (run_id, artifact) == (7, f"lampos-arm64-{HEAD}")

# lamp-voice moved under the train: a different tree builds here.
w = world()
w[f"git/commits/{PUSH}"]["tree"]["sha"] = "f" * 40
refused(w, f"{reuse.BRANCH} moved under the train")

# A builder's pull request, not a train's.
w = world()
w[f"commits/{PUSH}/pulls"][0]["head"]["ref"] = "seventh/x"
refused(w, "is not a train's")

# A push that isn't any pull request's merge.
w = world()
w[f"commits/{PUSH}/pulls"] = []
refused(w, "no single pull request")

# A test runner failed, or the run failed or isn't done: not green.
for change in ("job", "run", "shards", "missing", "skipped", "build", "release"):
    w = world()
    jobs = w["actions/runs/7/attempts/1/jobs?per_page=100"]["jobs"]
    if change == "job":
        jobs[2]["conclusion"] = "failure"
    elif change == "run":
        w[f"actions/workflows/lampos-arm64.yml/runs?event=pull_request&head_sha={HEAD}&per_page=30"]["workflow_runs"][0]["conclusion"] = "failure"
    elif change == "shards":
        del jobs[1:]
    elif change == "missing":
        del jobs[2]
    elif change == "skipped":
        jobs[3]["conclusion"] = "skipped"
    elif change == "release":
        del jobs[1]
    else:
        del jobs[0]
    refused(w, "no ARM64 run")

# The binaries artifact expired (kept 7 days), or the tested commit isn't named.
w = world()
w["actions/runs/7/artifacts?per_page=100"]["artifacts"][0]["expired"] = True
refused(w, "absent or expired")
w = world()
del w["actions/runs/7/artifacts?per_page=100"]["artifacts"][1]
refused(w, "no single tested merge commit")

# The named tested commit is not a merge of the pull request's head.
w = world()
w[f"git/commits/{TESTED}"]["parents"] = [{"sha": BASE}]
refused(w, "is not a merge of")

# The cache the build restored: lamp-voice's alone, or none (cold), or nothing reused.
w = world()
w[f"actions/caches?key={KEY}&per_page=100"]["actions_caches"].append({"key": KEY, "ref": "refs/pull/900/merge"})
refused(w, f"not {reuse.BRANCH}'s alone")
w = world()
w[f"actions/caches?key={KEY}&per_page=100"]["actions_caches"] = []
refused(w, f"not {reuse.BRANCH}'s alone")
w = world()
w["actions/runs/7/artifacts?per_page=100"]["artifacts"][3]["name"] = "lampos-arm64-cache-key-build-none"
assert decide(w)[0] == 7
w = world()
del w["actions/runs/7/artifacts?per_page=100"]["artifacts"][3]
refused(w, "no single restored cache")

# The release job's own key, too: one the pull request's scope holds is refused.
w = world()
other = KEY[:-40] + "3" * 40
w["actions/runs/7/artifacts?per_page=100"]["artifacts"][4]["name"] = f"lampos-arm64-cache-key-release-{other}"
w[f"actions/caches?key={other}&per_page=100"] = {"actions_caches": [{"key": other, "ref": "refs/pull/900/merge"}]}
refused(w, "release restored")

# The pull request's head from a fork; a run on another branch or by another event.
w = world()
w[f"commits/{PUSH}/pulls"][0]["head"]["repo"] = {"full_name": "someone/lampOS"}
refused(w, "head is not in")
for field, value in (("head_branch", "first/train-901"), ("event", "push")):
    w = world()
    w[f"actions/workflows/lampos-arm64.yml/runs?event=pull_request&head_sha={HEAD}&per_page=30"]["workflow_runs"][0][field] = value
    refused(w, "no ARM64 run")

# lamp-voice's merge queue: the group's own commit, built and tested by its run, is published from that run.
run_id, artifact, _ = decide(queued())
assert (run_id, artifact) == (8, f"lampos-arm64-{PUSH}")

# A group whose run failed, or lost a test runner, or named another commit as tested, or lost its artifact, or
# restored a cache not lamp-voice's: refused, never the train path.
w = queued()
w[f"actions/workflows/lampos-arm64.yml/runs?event=merge_group&head_sha={PUSH}&per_page=30"]["workflow_runs"][0]["conclusion"] = "failure"
refused(w, "merge group")
w = queued()
w["actions/runs/8/attempts/1/jobs?per_page=100"]["jobs"].pop()
refused(w, "merge group")
w = queued()
w["actions/runs/8/artifacts?per_page=100"]["artifacts"][1]["name"] = f"lampos-arm64-tested-{TESTED}"
refused(w, "as tested")
w = queued()
w["actions/runs/8/artifacts?per_page=100"]["artifacts"][0]["expired"] = True
refused(w, "absent or expired")
w = queued()
w[f"actions/caches?key={KEY}&per_page=100"] = {"actions_caches": [{"key": KEY, "ref": f"refs/heads/gh-readonly-queue/{reuse.BRANCH}/pr-901"}]}
refused(w, f"not {reuse.BRANCH}'s alone")

# A run on another branch (not the queue's) is no merge group's: the train path decides.
w = queued()
w[f"actions/workflows/lampos-arm64.yml/runs?event=merge_group&head_sha={PUSH}&per_page=30"]["workflow_runs"][0]["head_branch"] = "pipeline/x"
assert decide(w)[0] == 7

print("lampos-reuse: every decision as expected")
