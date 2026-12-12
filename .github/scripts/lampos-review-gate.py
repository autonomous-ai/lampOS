#!/usr/bin/env python3
"""lampOS's review gate for lamp-voice's merge queue (#9674; the owner, 11 Dec).

    lampos-review-gate.py --pr N [--status-head | --status-sha SHA] [--also-trains]
    lampos-review-gate.py --merge-group-ref REF --status-sha SHA

A pull request passes when:
- it is open and not a draft;
- its newest verdict at its head is a READ-OK by a reader other than its author, and no HOLD came after
  that READ-OK (a HOLD at any head stands until a later READ-OK at the head lifts it);
- it breaks no README rule (the owner, 10 Dec): README.md and lampOS/dev/README.md not longer, the
  guide's "## Part 1" sections not longer, and no line adding ROS to any of them.

A train pull request (head branch first/train-*) passes when the train itself has no standing HOLD and
every member its body lists ("#N `sha`") has a non-author READ-OK at that sha with no HOLD after it.

A verdict is a comment by the team (author_association OWNER, MEMBER or COLLABORATOR: anyone else's is
passed over) that starts "READ-OK" or "HOLD" (or "Pipeline: **READ-OK"), naming a commit (its
first 10 hex or more); a comment's first verdict is its verdict. A HOLD naming no commit still holds. Every
agent posts as one GitHub account, so the reader is told apart from the author by the account first and,
where that is the same, by the harness marker (`assignee:dee/<name>`) in the comment and in the pull
request's body: a READ-OK carrying the pull request's own marker is the author's and doesn't count.

With --status-sha it sets the commit status "lampOS review gate" on that commit, with --status-head on the
pull request's own head (GITHUB_TOKEN with statuses: write); without either, it only prints. With
--also-trains, every open train pull request whose body lists this one is gated again and its status set, so a
HOLD on a member turns its train red. Exit 0 when it passes, 1 when it doesn't, 2 on an error.
"""
import argparse
import json
import os
import re
import subprocess
import sys

REPO = os.environ.get("GITHUB_REPOSITORY", "autonomous-ai/lampOS")
CONTEXT = "lampOS review gate"
README_FILES = ("README.md", "lampOS/dev/README.md")  # not lampOS/README.md (the PM, 10 Dec 20:53)
PART_ONE = ("lampOS/dev/README.md", "lampOS/dev/tutorials/README.md")
ROS = re.compile(r"\bROS\b")
VERDICT = re.compile(r"^(?:\s*Pipeline:\s*)?\**\s*(READ-OK|HOLD)\b[^\n]*?\b([0-9a-f]{10,40})\b", re.M)
BARE_HOLD = re.compile(r"\s*(?:Pipeline:\s*)?\**\s*HOLD\b")
MARKER = re.compile(r"assignee:(dee/[a-z0-9._-]+)")
MEMBER = re.compile(r"#(\d{3,6})\s+`([0-9a-f]{7,40})`")
# Only the team's comments are verdicts: anyone else's READ-OK or HOLD on this public repository is passed over.
TEAM = frozenset({"OWNER", "MEMBER", "COLLABORATOR"})
QUEUE_REF = re.compile(r"gh-readonly-queue/[^/]+/pr-(\d+)-[0-9a-f]+$")


def api(path, raw=False):
    args = ["gh", "api", path]
    if raw:
        args[2:2] = ["-H", "Accept: application/vnd.github.raw"]
    out = subprocess.run(args, capture_output=True, text=True)
    if out.returncode:
        if raw and "404" in out.stderr:
            return None
        raise RuntimeError(f"gh api {path}: {out.stderr.strip()}")
    return out.stdout if raw else json.loads(out.stdout)


def comments(number):
    out = subprocess.run(["gh", "api", "--paginate", f"repos/{REPO}/issues/{number}/comments?per_page=100"],
                         capture_output=True, text=True)
    if out.returncode:
        raise RuntimeError(f"comments of #{number}: {out.stderr.strip()}")
    # --paginate prints one JSON array per page.
    found, decoder, text, at = [], json.JSONDecoder(), out.stdout, 0
    while at < len(text):
        while at < len(text) and text[at].isspace():
            at += 1
        if at >= len(text):
            break
        page, at = decoder.raw_decode(text, at)
        found += page
    return found


def marker(text):
    found = MARKER.search(text or "")
    return found.group(1) if found else None


def verdicts(pr, notes):
    """Each verdict as (time, kind, sha or '', counts): counts is False for a READ-OK that is the author's."""
    author, own = pr["user"]["login"], marker(pr.get("body"))
    found = []
    for note in notes:
        if note.get("author_association") not in TEAM:
            continue
        body = note.get("body") or ""
        hit = VERDICT.search(body)
        if hit:
            kind, sha = hit.groups()
        elif BARE_HOLD.match(body):
            kind, sha = "HOLD", ""
        else:
            continue
        # Another account is another reader. On the shared account, a comment carrying the pull
        # request's own marker is its author's; one with another marker, or none, is counted as a reader.
        authors = note["user"]["login"] == author and own is not None and marker(body) == own
        found.append((note["created_at"], kind, sha, not authors))
    return sorted(found)


def read_ok_at(found, head):
    """Why a head is not READ-OK'd by a non-author with no later HOLD, or None if it is."""
    oks = [v for v in found if v[1] == "READ-OK" and v[3] and v[2] and head.startswith(v[2][:10])]
    if not oks:
        own = [v for v in found if v[1] == "READ-OK" and v[2] and head.startswith(v[2][:10])]
        return "the only READ-OK at the head is the author's" if own else f"no READ-OK at the head {head[:10]}"
    holds = [v for v in found if v[1] == "HOLD" and v[0] > oks[-1][0]]
    if holds:
        return f"a HOLD at {holds[-1][0]} came after the last READ-OK at the head"
    return None


def part_one(text):
    if text is None:
        return None
    inside, n = False, 0
    for line in text.split("\n"):
        if line.startswith("## "):
            if inside:
                break
            inside = line.startswith("## Part 1")
        n += inside
    return n or None


def readme_flags(base, head):
    """Why base...head breaks the README rule ([] if it doesn't), from the compare API alone."""
    compare = api(f"repos/{REPO}/compare/{base}...{head}")
    since = compare["merge_base_commit"]["sha"]
    changed = {f["filename"]: f for f in compare.get("files", [])}
    flags = []
    for path in sorted(set(README_FILES) | set(PART_ONE)):
        if path not in changed:
            continue
        before = api(f"repos/{REPO}/contents/{path}?ref={since}", raw=True)
        after = api(f"repos/{REPO}/contents/{path}?ref={head}", raw=True)
        if after is None:
            continue
        if path in README_FILES and before is not None and after.count("\n") > before.count("\n"):
            flags.append(f"{path} longer ({before.count(chr(10))} -> {after.count(chr(10))} lines)")
        if path in PART_ONE:
            a, b = part_one(before), part_one(after)
            if a is not None and b is not None and b > a:
                flags.append(f"{path} Part 1 longer ({a} -> {b} lines)")
        added = [line for line in (changed[path].get("patch") or "").split("\n")
                 if line.startswith("+") and not line.startswith("+++")]
        if any(ROS.search(line) for line in added):
            flags.append(f"{path} adds ROS")
    return flags


def is_train(pr):
    """A train is a first/train-* branch of this repository: a fork's branch of that name is not one."""
    repo = (pr["head"].get("repo") or {}).get("full_name")
    return pr["head"]["ref"].startswith("first/train-") and repo == REPO


def gate(number):
    """(passes, why) for pull request `number` at its head."""
    pr = api(f"repos/{REPO}/pulls/{number}")
    head = pr["head"]["sha"]
    if pr["state"] != "open":
        return False, f"#{number} is {pr['state']}", head
    if pr.get("draft"):
        return False, f"#{number} is a draft", head
    found = verdicts(pr, comments(number))
    why = []
    train = is_train(pr)
    if train:
        if found and found[-1][1] == "HOLD":
            why.append(f"the train #{number} has a standing HOLD ({found[-1][0]})")
        members = MEMBER.findall(pr.get("body") or "")
        if not members:
            why.append("the train's body lists no member (#N `sha`)")
        for member, sha in members:
            member_pr = api(f"repos/{REPO}/pulls/{member}")
            not_ok = read_ok_at(verdicts(member_pr, comments(member)), member_pr["head"]["sha"]
                                if member_pr["head"]["sha"].startswith(sha) else sha)
            if not_ok:
                why.append(f"member #{member} {sha[:10]}: {not_ok}")
    else:
        not_ok = read_ok_at(found, head)
        if not_ok:
            why.append(not_ok)
    why += readme_flags(pr["base"]["sha"], head)
    if why:
        return False, "; ".join(why), head
    if train:
        listed = ", ".join(f"#{m}" for m, _ in MEMBER.findall(pr.get("body") or ""))
        return True, f"train: no HOLD on it; {listed} each READ-OK'd at its sha by a non-author", head
    return True, f"READ-OK at {head[:10]} by a reader other than the author, no HOLD after it", head


def snapshot(number):
    """What a judgment of #number rests on and can change under it: its head, draft state and last update (a new
    or edited comment, a push, an edit of its body all move updated_at)."""
    pr = api(f"repos/{REPO}/pulls/{number}")
    return pr["head"]["sha"], pr.get("draft"), pr.get("updated_at")


def settled(number, tries=3):
    """gate(number), judged again while the pull request changed during the judgment, so that a run that
    overlaps a newer one never posts what it saw before the newer change (the workflow has no concurrency
    group: a cancelled run shows as a failed check)."""
    for _ in range(tries):
        before = snapshot(number)
        result = gate(number)
        if snapshot(number) == before:
            return result
    return result


def trains_listing(number):
    """Open train pull requests (first/train-*) whose body lists #number."""
    out = subprocess.run(["gh", "pr", "list", "-R", REPO, "--state", "open", "--base", "lamp-voice", "--json",
                          "number,headRefName,body,isCrossRepository", "-L", "100"], capture_output=True, text=True)
    if out.returncode:
        raise RuntimeError(f"open pull requests: {out.stderr.strip()}")
    return [p["number"] for p in json.loads(out.stdout or "[]") if p["headRefName"].startswith("first/train-")
            and not p["isCrossRepository"]
            and any(int(m) == number for m, _ in MEMBER.findall(p.get("body") or ""))]


def set_status(sha, passes, why):
    description = (why if len(why) <= 140 else why[:137] + "...")
    run = os.environ.get("GITHUB_RUN_ID")
    target = f"{os.environ.get('GITHUB_SERVER_URL', 'https://github.com')}/{REPO}/actions/runs/{run}" if run else ""
    out = subprocess.run(["gh", "api", "-X", "POST", f"repos/{REPO}/statuses/{sha}",
                          "-f", f"state={'success' if passes else 'failure'}", "-f", f"context={CONTEXT}",
                          "-f", f"description={description}", "-f", f"target_url={target}"],
                         capture_output=True, text=True)
    if out.returncode:
        raise RuntimeError(f"status on {sha}: {out.stderr.strip()}")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--pr", type=int)
    parser.add_argument("--merge-group-ref", help="a merge group's head ref: the pull request it adds is checked")
    parser.add_argument("--status-sha", help="set the commit status on this commit (default: none, print only)")
    parser.add_argument("--status-head", action="store_true", help="set the commit status on the pull request's head")
    parser.add_argument("--also-trains", action="store_true", help="gate again every open train that lists it")
    args = parser.parse_args()
    number = args.pr
    if args.merge_group_ref:
        found = QUEUE_REF.search(args.merge_group_ref)
        if not found:
            print(f"review gate: {args.merge_group_ref} names no pull request", file=sys.stderr)
            return 2
        number = int(found.group(1))
    if not number:
        parser.error("--pr or --merge-group-ref")
    judged = None   # the commit whose status this run is about, once known
    try:
        if args.status_sha:
            judged = args.status_sha
        passes, why, head = settled(number)
        judged = judged or (head if args.status_head else None)
        print(f"#{number} {head[:10]}: {'PASS' if passes else 'FAIL'}: {why}")
        if args.status_sha or args.status_head:
            set_status(args.status_sha or head, passes, why)
        if args.also_trains:
            failed = False
            for train in trains_listing(number):
                # Each train on its own: one that can't be judged gets a failing status on its OWN head, the member's
                # status is left as just posted, and the other trains are still judged (Reviewer 1, #10286).
                try:
                    train_passes, train_why, train_head = settled(train)
                    print(f"  train #{train} {train_head[:10]}: {'PASS' if train_passes else 'FAIL'}: {train_why}")
                    if args.status_sha or args.status_head:
                        set_status(train_head, train_passes, train_why)
                except Exception as error:
                    failed = True
                    print(f"review gate: train #{train}: {type(error).__name__}: {error}", file=sys.stderr)
                    if args.status_sha or args.status_head:
                        try:
                            set_status(api(f"repos/{REPO}/pulls/{train}")["head"]["sha"], False,
                                       f"the gate could not judge ({type(error).__name__}); it fails until it can")
                        except Exception as again:
                            print(f"review gate: train #{train}'s failing status was not set either: {again}",
                                  file=sys.stderr)
            if failed:
                return 2
    except Exception as error:  # anything at all: never leave a commit's earlier status standing
        print(f"review gate: {type(error).__name__}: {error}", file=sys.stderr)
        if (args.status_sha or args.status_head) and judged is None and args.status_head:
            try:
                judged = api(f"repos/{REPO}/pulls/{number}")["head"]["sha"]
            except Exception:
                judged = None
        if judged and (args.status_sha or args.status_head):
            try:
                set_status(judged, False, f"the gate could not judge ({type(error).__name__}); it fails until it can")
            except Exception as again:
                print(f"review gate: the failing status was not set either: {again}", file=sys.stderr)
        return 2
    return 0 if passes else 1


if __name__ == "__main__":
    sys.exit(main())
