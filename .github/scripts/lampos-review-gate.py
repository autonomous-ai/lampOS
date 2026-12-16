#!/usr/bin/env python3
"""lampOS's review gate for lamp-voice's merge queue (#9674; the owner, 11 Dec).

    lampos-review-gate.py --pr N [--status-head | --status-sha SHA] [--also-trains]
    lampos-review-gate.py --merge-group-ref REF --status-sha SHA

A pull request passes when:
- it is open and not a draft;
- it is text only (Markdown or team/goals/ skipped by both build filters), or has a READ-OK
  by a reader other than its author at its head, or at an earlier head with the same patch
  (each commit's own +/- lines identical: a plain rebase keeps a read, joining.md);
- every HOLD on it is lifted: by a later READ-OK from the HOLD's own writer, or by the PM's recorded lift: a
  comment carrying the PM's marker whose first line is "PM-LIFT c<id>" alone, naming the HOLD's comment (a
  later "PM-HOLD-STANDS c<id>" takes it back). No sentence lifts anything. Another reader's READ-OK never lifts someone else's HOLD (joining.md:
  "A HOLD still blocks until its writer lifts it"). A writer's later HOLD takes the place of their earlier
  one, so their newest verdict is where they stand;
- it breaks no README rule (the owner, 10 Dec): README.md and sdk/README.md not longer, the
  guide's "## Part 1" sections not longer, and no line adding ROS to any of them.
  README.md's "### How your robot works" section, from that heading to the next one of its level or above, is
  left out of its length (the product owner, 16 Dec 2026: the front page carries the full diagrams there);
  sdk/README.md is still counted whole. A Part 1 section starts at "## Part 1" in the tutorials' index and at
  "### Part 1" on the start page, and ends the same way.

A train pull request (head branch first/train-*) passes when the train itself has no standing HOLD and
every member its body lists ("#N `sha`") passes the same two rules at that sha.

A verdict is a comment by the team (author_association OWNER, MEMBER or COLLABORATOR: anyone else's is
passed over) whose first line starts "READ-OK" or "HOLD" (or "Pipeline: **READ-OK"), naming a commit (its
first 10 hex or more); a verdict on a later line is no verdict. A HOLD naming no commit still holds. Every
agent posts as one GitHub account, so the reader is told apart from the author by the account first and,
where that is the same, by the harness marker (`assignee:dee/<name>`) in the comment and in the pull
request's body: a READ-OK carrying the pull request's own marker is the author's and doesn't count. A
verdict's writer is its marker; with none, its account and the one role it signs in its first two lines, a role in a
signature's place only (at a line's start or after "(", ", " or ". ", and followed by the line's end, ",", ")",
"." or ";"; anywhere else it is a mention), or "bare" for a bare "HOLD <sha>" /
"READ-OK <sha>" line; a comment signing none or two roles has a writer that can't be told apart, and its HOLD
is lifted only by the PM.

With --status-sha it sets the commit status "lampOS review gate" on that commit, with --status-head on the
pull request's own head (GITHUB_TOKEN with statuses: write); without either, it only prints. With
--also-trains, every open train pull request whose body lists this one is gated again and its status set, so a
HOLD on a member turns its train red. Exit 0 when it passes, 1 when it doesn't, 2 on an error.
"""
import argparse
import json
import os
import re
import runpy
import subprocess
import sys
from pathlib import Path

BASE_BRANCH = "main" if os.environ.get("LAMPOS_BASE_BRANCH") == "main" else "lamp-voice"
REPO = os.environ.get("GITHUB_REPOSITORY", "autonomous-ai/lampOS")
CONTEXT = "lampOS review gate"
README_FILES = ("README.md", "sdk/README.md")  # not os/README.md (the PM, 10 Dec 20:53)
# The heading sdk/root_readme.py puts the diagrams under, a section of "## Build with the PhysicalAI SDK"
# since the front page's new order (the product owner, 16 Dec 2026): one name and one level, there and here.
DIAGRAMS = "### How your robot works"  # README.md's section left out of its length (the product owner, 16 Dec 2026)
PART_ONE = ("sdk/README.md", "sdk/guide/tutorials/README.md")
ROS = re.compile(r"\bROS\b")
VERDICT = re.compile(r"^(?:\s*Pipeline:\s*)?\**\s*(READ-OK|HOLD)\b[^\n]*?\b([0-9a-f]{10,40})\b", re.M)
BARE_HOLD = re.compile(r"\s*(?:Pipeline:\s*)?\**\s*HOLD\b")
MARKER = re.compile(r"assignee:(dee/[a-z0-9._-]+)")
MEMBER = re.compile(r"#(\d{3,6})\s+`([0-9a-f]{7,40})`")
# The PM's recorded lift of one HOLD, named by its comment id, and its retraction (the PM, #10318 c7643515656):
# a token alone on the comment's first line, in a comment carrying the PM's marker. Any sentence is talk.
PM_LIFT = re.compile(r"\s*\**\s*PM-LIFT\s+c(\d{6,})\s*\**\s*$")
PM_STANDS = re.compile(r"\s*\**\s*PM-HOLD-STANDS\s+c(\d{6,})\s*\**\s*$")
PM_MARKER = "dee/lampos-pm"
# Where a comment has no marker, its writer is its account and the role it signs in its first two lines:
# several roles post from one account (the Reviewer-lead, #10318 P1-1). Longer names first.
ROLE = re.compile(r"\b(Reviewer[- ]lead|Reviewer #?\d+|Builder #?\d+|First builder|Second builder|"
                  r"memory (?:owner|builder)|vision builder|voice builder|laptop (?:team|lead)|hardware lead|"
                  r"hw-first|First|Second|Third|Fourth|Fifth|Sixth|Seventh|Eighth|Ninth|Tenth|Hear|Quiet|"
                  r"Core Loop|Pipeline|Tests|Lead|PM)\b")
# A role is signed only where a signature stands (the Reviewer-lead's P3-1 on #10318): at a line's start or after
# "(", ", " or ". ", and followed by the line's end, ",", ")", "." or ";", or by " (" or a dash before more words
# ("Builder 4 (the stop paths)", "Reviewer 1 — a delta read"). Anywhere else it is a mention.
SIGNED_BEFORE = re.compile(r"(?:^|\(|, |\. )\s*\**\s*$")
SIGNED_AFTER = re.compile(r"\**\s*(?:$|[,).;]|\(|[\u2014\u2013-]\s)")
# A bare verdict: the first line is the verdict and its commit alone.
BARE = re.compile(r"^\s*\**\s*(?:READ-OK|HOLD)\**\s+`?[0-9a-f]{10,40}`?\**\s*$")
# A role renamed keeps its verdicts: 'Tests' (dee/tests-etc) is Pipeline (dee/pipeline) since 11 Dec.
RENAMED = {"dee/tests-etc": "dee/pipeline"}
# Past these a patch is not compared, and a read at another head does not carry (each costs API calls).
MOST_COMMITS = 40
MOST_FILES = 300
MOST_CARRIED = 3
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


def writer_of(note, body):
    """Who wrote a verdict: its marker (a renamed role's under its new name); else its account and the role it
    signs in its first two lines, or "bare" for a bare verdict; else (account, None), a writer that can't be
    told apart from others on its account."""
    tag = marker(body)
    if tag:
        return RENAMED.get(tag, tag)
    lines = [line for line in body.split("\n") if line.strip()][:2]
    signed = set()
    for line in lines:
        for role in ROLE.finditer(line):
            # Only a role in a signature's place: "Reviewer 3, 08:27", "(memory owner)", a line of its own.
            if not (SIGNED_BEFORE.search(line[:role.start()]) and SIGNED_AFTER.match(line[role.end():])):
                continue
            signed.add(re.sub(r"\s+", " ", role.group(1).replace("#", "").replace("-", " ")).lower())
    if len(signed) == 1:
        return (note["user"]["login"], signed.pop())
    if not signed and lines and BARE.match(lines[0]):
        return (note["user"]["login"], "bare")
    return (note["user"]["login"], None)   # none, or two roles named: not told apart, so lifted only by the PM


def pm_lift(body):
    """("LIFT" or "STANDS", the comment id) for a PM's recorded lift or its retraction, or None. Only the token
    alone on the first line of a comment that carries the PM's marker; nothing else lifts."""
    if marker(body) != PM_MARKER:
        return None
    first_line = next((line for line in body.split("\n") if line.strip()), "")
    for kind, form in (("LIFT", PM_LIFT), ("STANDS", PM_STANDS)):
        found = form.fullmatch(first_line)
        if found:
            return kind, int(found.group(1))
    return None


def verdicts(pr, notes):
    """Each verdict as (time, kind, sha or '', counts, writer, comment id, first): counts is False for a READ-OK
    that is the author's; writer as writer_of(); first is whether the verdict is the comment's first line, as
    only such a READ-OK lifts a HOLD. The PM's recorded lifts come as (time, "LIFT", '', True, writer, the lifted
    HOLD's comment id, True)."""
    author, own = pr["user"]["login"], marker(pr.get("body"))
    found = []
    for note in notes:
        if note.get("author_association") not in TEAM:
            continue
        body = note.get("body") or ""
        writer = writer_of(note, body)
        lifted = pm_lift(body)
        if lifted is not None:
            found.append((note["created_at"], lifted[0], "", True, writer, lifted[1], True))
            continue
        first_line = next((line for line in body.split("\n") if line.strip()), "")
        hit = VERDICT.match(first_line)
        if hit:
            kind, sha = hit.groups()
        elif BARE_HOLD.match(first_line):
            kind, sha = "HOLD", ""
        else:
            continue   # a verdict below the first line is no verdict (the Reviewer-lead, #10318)
        # Another account is another reader. On the shared account, a comment carrying the pull
        # request's own marker is its author's; one with another marker, or none, is counted as a reader.
        authors = note["user"]["login"] == author and own is not None and marker(body) == own
        first = True   # only a first line is a verdict now
        found.append((note["created_at"], kind, sha, not authors, writer, note.get("id"), first))
    return sorted(found, key=lambda v: (v[0], v[1], v[2]))


def standing_holds(found):
    """The HOLDs not lifted (#9674 c7640975805, point 4). A writer's newest verdict is where they stand: their
    later READ-OK, at any commit, lifts their HOLD, and their later HOLD (a HOLD said again at a new head)
    takes its place; either must be its comment's first line, not a line quoted further down. A writer that
    can't be told apart on its account (no marker, no role signed, not bare) is lifted only by the PM. The PM's
    recorded lift lifts the one HOLD it names by its comment."""
    # A lift stands until a later retraction of the same HOLD (`PM-HOLD-STANDS c<id>`).
    lifts = {v[5] for v in found if v[1] == "LIFT"
             and not any(w[1] == "STANDS" and w[5] == v[5] and w[0] > v[0] for w in found)}

    def known(writer):
        return not (isinstance(writer, tuple) and writer[1] is None)

    return [hold for hold in found if hold[1] == "HOLD" and hold[5] not in lifts
            and not (known(hold[4]) and any(v[1] in ("READ-OK", "HOLD") and v[6] and v[4] == hold[4]
                                            and v[0] > hold[0] for v in found))]


def patch_of(sha, cache):
    """The patch of the commits `sha` adds to lamp-voice, as each commit's files and own +/- lines, or None when
    it can't be told whole (too many commits or files, or a file GitHub gives no patch for)."""
    if sha in cache:
        return cache[sha]
    result = None
    compare = api(f"repos/{REPO}/compare/{BASE_BRANCH}...{sha}")
    commits = compare.get("commits") or []
    if commits and len(commits) == compare.get("total_commits") and len(commits) <= MOST_COMMITS:
        result = []
        for commit in commits:
            files = api(f"repos/{REPO}/commits/{commit['sha']}").get("files") or []
            if len(files) >= MOST_FILES:
                result = None
                break
            own = []
            for changed in files:
                if "patch" not in changed:
                    if changed.get("changes", 0) or changed.get("status") not in ("renamed",):
                        result = None
                        break
                    own.append((changed["filename"], changed.get("previous_filename"), ()))
                    continue
                lines = tuple(line for line in changed["patch"].split("\n")
                              if line[:1] in "+-" and not line.startswith(("+++", "---")))
                own.append((changed["filename"], changed.get("previous_filename"), lines))
            if result is None:
                break
            result.append(tuple(sorted(own, key=lambda f: (f[0], f[1] or ""))))
    cache[sha] = tuple(result) if result is not None else None
    return cache[sha]


def same_patch(read, head, cache=None):
    """Whether the commit read at, `read`, adds the same patch as `head` (joining.md: a plain rebase keeps a
    read). False when either can't be told whole."""
    cache = {} if cache is None else cache
    try:
        full = api(f"repos/{REPO}/commits/{read}")["sha"]   # a READ-OK names 10 hex or more
    except RuntimeError as error:
        if "No commit found" in str(error):   # a sha mistyped, or of another repository: nothing to carry
            return False
        raise
    if head.startswith(full) or full.startswith(head):
        return True
    one = patch_of(full, cache)
    return one is not None and one == patch_of(head, cache)


def read_ok_at(found, head, same=None):
    """Why a head is not READ-OK'd by a non-author with every HOLD lifted, or None if it is. With `same`, a
    READ-OK at an earlier head counts when same(read_sha, head) says it adds the same patch."""
    oks = [v for v in found if v[1] == "READ-OK" and v[3] and v[2] and head.startswith(v[2][:10])]
    carried = None
    if not oks and same is not None:
        # The newest reads first, each commit once, at most MOST_CARRIED of them.
        tried = set()
        for v in sorted((v for v in found if v[1] == "READ-OK" and v[3] and v[2]), key=lambda v: v[0], reverse=True):
            if v[2][:10] in tried:
                continue
            if len(tried) >= MOST_CARRIED:
                break
            tried.add(v[2][:10])
            if same(v[2], head):
                carried = v
                break
    if not oks and carried is None:
        own = [v for v in found if v[1] == "READ-OK" and v[2] and head.startswith(v[2][:10])]
        return "the only READ-OK at the head is the author's" if own else f"no READ-OK at the head {head[:10]}"
    holds = standing_holds(found)
    if holds:
        hold = holds[-1]
        named = f" (c{hold[5]})" if hold[5] else ""
        return (f"a HOLD{named} at {hold[0]} stands: only its writer's READ-OK or the PM's recorded lift "
                "lifts it")
    return None


def level(line):
    """A Markdown heading's level, 1 for "# " to 6 for "###### ", and 0 for any other line."""
    marks = len(line) - len(line.lstrip("#"))
    return marks if 0 < marks < 7 and line[marks:marks + 1] == " " else 0


def part_one(text):
    """Lines of the first Part 1 section: from its heading ("## Part 1" in the tutorials' index, "### Part 1" on the
    start page) to the next heading of its level or above."""
    if text is None:
        return None
    part, n = 0, 0
    for line in text.split("\n"):
        here = level(line)
        if part and 0 < here <= part:
            break
        if not part and here in (2, 3) and line[here:].startswith(" Part 1"):
            part = here
        n += bool(part)
    return n or None


def readme_lines(path, text):
    """Lines outside README.md's DIAGRAMS section, which ends at the next heading of its level or above (the product owner, 16 Dec 2026: the front page carries the full diagrams in that section)."""
    n, inside = text.count("\n"), False
    if path == "README.md":
        for line in text.split("\n")[:-1]:   # the lines that end in a newline, the ones counted above
            if 0 < level(line) <= level(DIAGRAMS):
                inside = line.rstrip() == DIAGRAMS
            n -= inside
    return n


def text_only(files, count):
    """Use the required check's own filters. A truncated compare or a code rename needs a read."""
    if not files or len(files) != count:
        return False
    paths = [f["filename"] for f in files] + [f["previous_filename"] for f in files if "previous_filename" in f]
    # Narrower build filters must not waive existing SDK and OS reads.
    if any(path.startswith("sdk/") or path == "os/README.md" or
           path.startswith("os/tools/virtual-lamp/robot/") for path in paths):
        return False
    if not all(path.endswith(".md") or path.startswith("team/goals/") for path in paths):
        return False
    scripts = Path(__file__).resolve().parent
    # A document embedded by a crate still needs a reader even without a build.
    if runpy.run_path(str(scripts / "lampos-pr-crates.py"))["READ_DOCS"].intersection(paths):
        return False
    checks = runpy.run_path(str(scripts / "lampos-required.py"))
    for workflow in checks["WATCHED"]:
        patterns = checks["pr_paths"]((scripts.parents[1] / workflow).read_text())
        if not patterns or checks["taken"](patterns, paths):
            return False
    return True


def readme_flags(base, head, compare=None):
    """Why base...head breaks the README rule ([] if it doesn't), from the compare API alone."""
    if compare is None:
        compare = api(f"repos/{REPO}/compare/{base}...{head}")
    since = compare["merge_base_commit"]["sha"]
    changed = {f["filename"]: f for f in compare.get("files", [])}
    flags = []
    for path in sorted(set(README_FILES) | set(PART_ONE)):
        if path not in changed:
            continue
        previous = changed[path].get("previous_filename", path)
        before = api(f"repos/{REPO}/contents/{previous}?ref={since}", raw=True)
        after = api(f"repos/{REPO}/contents/{path}?ref={head}", raw=True)
        if after is None:
            continue
        if path in README_FILES and before is not None:
            a, b = readme_lines(path, before), readme_lines(path, after)
            if b > a:
                flags.append(f"{path} longer ({a} -> {b} lines)")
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
    cache = {}
    train = is_train(pr)
    base = pr["base"]["sha"]
    compare = api(f"repos/{REPO}/compare/{base}...{head}")
    text = not train and text_only(compare.get("files", []), pr.get("changed_files"))
    if train:
        holds = standing_holds(found)
        if holds:
            why.append(f"the train #{number} has a standing HOLD ({holds[-1][0]})")
        members = MEMBER.findall(pr.get("body") or "")
        if not members:
            why.append("the train's body lists no member (#N `sha`)")
        for member, sha in members:
            member_pr = api(f"repos/{REPO}/pulls/{member}")
            not_ok = read_ok_at(verdicts(member_pr, comments(member)), member_pr["head"]["sha"]
                                if member_pr["head"]["sha"].startswith(sha) else sha,
                                same=lambda read, at: same_patch(read, at, cache))
            if not_ok:
                why.append(f"member #{member} {sha[:10]}: {not_ok}")
    elif text:
        if holds := standing_holds(found):
            why.append(f"a HOLD at {holds[-1][0]} stands")
    else:
        not_ok = read_ok_at(found, head, same=lambda read, at: same_patch(read, at, cache))
        if not_ok:
            why.append(not_ok)
    why += readme_flags(base, head, compare)
    if why:
        return False, "; ".join(why), head
    if text:
        return True, "Text only: ARM64 and clippy skip every path, no standing HOLD, no READ-OK needed", head
    if train:
        listed = ", ".join(f"#{m}" for m, _ in MEMBER.findall(pr.get("body") or ""))
        return True, f"train: no HOLD on it; {listed} each READ-OK'd at its sha (or the same patch) by a non-author", head
    return True, f"READ-OK at {head[:10]} (or a read with its same patch) by a reader other than the author, every HOLD lifted", head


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
    out = subprocess.run(["gh", "pr", "list", "-R", REPO, "--state", "open", "--base", BASE_BRANCH, "--json",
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
