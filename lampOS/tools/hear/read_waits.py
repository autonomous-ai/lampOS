#!/usr/bin/env python3
"""How many lines waited for a second read, and how long (#9697, the PM's
ask for #10175's decision write-up).

Reads lamp-voice journal text and joins, per request:
- the words rule's line for the line's start (`name words: call|no call
  path=… score=… … segment=… … after_ms=…`, not `path=late`, not shadow);
- its second read's timing line from `hear/read-timing` (#10279):
  `name words second read: back class=… words=… at N ms`, or
  `… late past 3000 ms, then … at N ms`, or `… ended unanswered at N ms`.

A line waited for its read when the rule asked one (`segment=` other than
`none`) and the line was not decided without it: its path is a second-read
path (`segment*`, `unread`), or no call with a read in hand. How long:
the read's own ms (capped at the 3000 ms wait; a late one waited 3000).
That is an upper bound on the answer's delay: the read is sent once its
segment's sound is whole, while the line goes on, so the line's own wait
past its words is shorter by however much of the read ran during the line
and the words' own lag. A read with no timing line counts the whole wait.

Output, one tab-separated row per request with a rule line:
  file  request  path  score  segment  read_ms  waited  wait_ms
and per file to stderr: lines, waited, and wait_ms p50/p90/max.
The counts helper keeps only the calls' requests (step credit) to say
"of the 129 calls". Codes and numbers only; no word is in either line.

Usage: read_waits.py JOURNAL...
"""
import re
import sys

RULED = re.compile(
    r"request (?P<request>\d+): name words: (?:call|no call) path=(?P<path>[a-z_]+) "
    r"score=(?P<score>[0-9.]+) line=[a-z_]+ line_words=\d+ segment=(?P<segment>[a-z_]+) "
)
TIMED = re.compile(
    r"request (?P<request>\d+): name words second read: (?P<how>.*?) at (?P<ms>\d+) ms"
)
WAIT_MS = 3000
READ_PATHS = ("segment", "unread")


def rows_of(lines):
    rules, reads = {}, {}
    for text in lines:
        timed = TIMED.search(text)
        if timed:
            reads.setdefault(int(timed["request"]), (timed["how"], int(timed["ms"])))
            continue
        ruled = RULED.search(text)
        if not ruled or " shadow " in text or ruled["path"] == "late":
            continue
        rules.setdefault(int(ruled["request"]), ruled)
    rows = []
    for request, ruled in sorted(rules.items()):
        path, segment = ruled["path"], ruled["segment"]
        how, ms = reads.get(request, (None, None))
        asked = segment != "none"
        by_read = path.startswith(READ_PATHS) or (asked and path == "no_path")
        waited = asked and by_read
        if not waited:
            wait = 0
        elif ms is None or segment == "late" or (how and how.startswith("late past")):
            wait = WAIT_MS
        else:
            wait = min(ms, WAIT_MS)
        rows.append(
            (request, path, ruled["score"], segment, "" if ms is None else ms, int(waited), wait)
        )
    return rows


def quantile(values, q):
    if not values:
        return 0
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, int(q * len(ordered)))]


def main(argv):
    if not argv:
        sys.exit(__doc__)
    out = sys.stdout
    out.write("file\trequest\tpath\tscore\tsegment\tread_ms\twaited\twait_ms\n")
    for name in argv:
        with open(name, encoding="utf-8", errors="replace") as journal:
            rows = rows_of(journal)
        for row in rows:
            out.write(name + "\t" + "\t".join(str(field) for field in row) + "\n")
        waits = [row[6] for row in rows if row[5]]
        sys.stderr.write(
            f"{name}: {len(rows)} lines, {len(waits)} waited; wait_ms p50 {quantile(waits, 0.5)} "
            f"p90 {quantile(waits, 0.9)} max {max(waits, default=0)}\n"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
