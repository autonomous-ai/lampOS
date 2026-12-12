#!/usr/bin/env python3
"""GOAL-RUN 2's calls by clip against GOAL-RUN 1's, each miss named by its
cause and each recovery by the path that took it (#9697, the reading set
in c7650112839 before the run).

Inputs, one set at a time:
- `--calls` the counts helper's table for this run's set, tab-separated
  with a header holding at least `clip`, `request` and `heard` (1 or 0);
- `--before` the same table for GOAL-RUN 1's play of the set (paired by
  `clip`; a clip played twice keeps its first row);
- the set's lamp-voice journal text (one or more files).

From the journal, per request (codes and numbers only; no word is in any
of these lines):
- the words rule's line, `name words: call|no call path=P score=S line=C
  line_words=W …` (not `path=late`, not shadow);
- a refused bare call kept (#10375), `name words: a bare call refused on
  its K word(s) at S…`;
- a kept bare call's question taken: `the question of a refused bare call,
  begun D ms after it` (#10375).

A miss's cause, first that fits:
- `no_rule_line`: the call's line has no rule line (no words, or no line);
- `no_steps`: lamp-name said a hearing and gave no step to rule on
  (`no call path=no_steps:`), the name model's side, not the words;
- `kept_bare_no_question`: kept as a bare call, and no bare-call question
  line names it (the newest keep before that line, begun within 15 s);
- `refused_words_<path>_<class>`: heard at 0.9 or more, refused (`no call`)
  with the rule's refusal (`no_path`, `ok_lamp`, `no_line`);
- `under_0.9_<path>_<class>`: the same under 0.9 (the model's reach, or
  CPU: read `overruns=` beside it);
- `called_not_answered`: the rule's line says `call`, and the run still counts no
  answer (a later stage held it: read its reasons line).
A recovery's path: the call's rule path (`line_high`, `segment…`,
`unread`, `line`, …), or `carried` when its question was taken as a kept
call's.

Output, tab-separated, one row per clip: clip, before, now, change
(`recovered`, `lost`, `heard`, `missed`), path, score, class, words,
cause; then to stderr the counts by change, by cause and by path.

Usage: miss_causes.py --calls NOW.tsv --before THEN.tsv JOURNAL...
"""
import argparse
import csv
import re
import sys
from collections import Counter

RULED = re.compile(
    r"request (?P<request>\d+): name words: (?P<call>call|no call) path=(?P<path>[a-z_]+) "
    r"score=(?P<score>[0-9.]+) line=(?P<line>[a-z_]+) line_words=(?P<words>\d+) "
)
NO_STEPS = re.compile(r"request (?P<request>\d+): name words: no call path=no_steps:")
KEPT = re.compile(r"request (?P<request>\d+): name words: a bare call refused on its \d+ word")
# Printed only when the call taken is the kept bare call (#10375,
# `HeardCalls::was_a_bare_call`, matched on its start), and only the newest
# kept call waits: so each is the question of the newest keep before it.
QUESTION = re.compile(
    r"request (?P<request>\d+): the question of a refused bare call, begun (?P<ms>\d+) ms"
)
HEARD_FROM = 0.9
# `worker::CALL_CARRIES_FOR`: a kept call's question begins within 15 s.
CARRIES_MS = 15_000


def journal_of(lines):
    """The rule's line per request (or `no_steps`), the kept bare calls,
    and each kept call paired with its question: a bare-call question line
    goes to the newest keep before it, begun within the carry's 15 s."""
    rules, kept, asked = {}, set(), {}
    for text in lines:
        if " shadow " in text:
            continue
        found = KEPT.search(text)
        if found:
            kept.add(int(found["request"]))
            continue
        found = QUESTION.search(text)
        if found:
            asked.setdefault(int(found["request"]), int(found["ms"]))
            continue
        found = NO_STEPS.search(text)
        if found:
            rules.setdefault(int(found["request"]), "no_steps")
            continue
        found = RULED.search(text)
        if found and found["path"] != "late":
            rules.setdefault(int(found["request"]), found)
    paired = {}
    for request, ms in sorted(asked.items()):
        before = [call for call in kept if call < request]
        if before and ms <= CARRIES_MS and max(before) not in paired:
            paired[max(before)] = request
    return rules, kept, paired


def table_of(path):
    rows = {}
    with open(path, newline="") as file:
        for row in csv.DictReader(file, delimiter="\t"):
            rows.setdefault(row["clip"], row)
    return rows


def cause_of(request, rules, kept, paired):
    ruled = rules.get(request)
    if ruled is None:
        return "no_rule_line"
    if ruled == "no_steps":
        return "no_steps"
    if request in kept and request not in paired:
        return "kept_bare_no_question"
    if ruled["call"] == "call":
        return "called_not_answered"
    band = "refused_words" if float(ruled["score"]) >= HEARD_FROM else "under_0.9"
    return f"{band}_{ruled['path']}_{ruled['line']}"


def path_of(request, rules, kept, paired):
    if request in paired:
        return "carried"
    ruled = rules.get(request)
    if ruled == "no_steps":
        return "no_steps"
    return ruled["path"] if ruled else ""


def rows_of(now, before, rules, kept, paired):
    rows = []
    for clip, row in sorted(now.items()):
        heard = row["heard"] == "1"
        then = before.get(clip)
        was = None if then is None else then["heard"] == "1"
        request = int(row["request"])
        ruled = rules.get(request)
        ruled = ruled if ruled != "no_steps" else None
        if heard:
            change = "heard" if was in (True, None) else "recovered"
        else:
            change = "lost" if was else "missed"
        rows.append(
            (
                clip,
                "" if was is None else int(was),
                int(heard),
                change,
                path_of(request, rules, kept, paired) if heard else "",
                ruled["score"] if ruled else "",
                ruled["line"] if ruled else "",
                ruled["words"] if ruled else "",
                "" if heard else cause_of(request, rules, kept, paired),
            )
        )
    return rows


def main(argv):
    parser = argparse.ArgumentParser()
    parser.add_argument("--calls", required=True)
    parser.add_argument("--before", required=True)
    parser.add_argument("journals", nargs="+")
    args = parser.parse_args(argv)
    lines = []
    for name in args.journals:
        with open(name, errors="replace") as file:
            lines.extend(file)
    rules, kept, paired = journal_of(lines)
    rows = rows_of(table_of(args.calls), table_of(args.before), rules, kept, paired)
    out = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
    out.writerow(("clip", "before", "now", "change", "path", "score", "class", "words", "cause"))
    out.writerows(rows)
    for title, index in (("change", 3), ("cause", 8), ("path", 4)):
        counts = Counter(row[index] for row in rows if row[index] != "")
        print(f"{title}: " + " ".join(f"{k}={v}" for k, v in sorted(counts.items())), file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
