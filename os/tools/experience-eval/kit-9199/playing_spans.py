"""Other lamps' PLAYING spans beside a run (the PM's c7640257004: every leg this weekend is read against what else was
sounding in the room). Reads #8309's "PLAYING on <lamp> HH:MM" posts from the run's day, keeps only the lamp's name, the
span's start and end, and the post's id (never the rest of its text), and tells for each block of the run how many
minutes of it another lamp was playing.

    python3 playing_spans.py OUT_DIR [--lamp lamp-dbda] [--comments FILE]

OUT_DIR/log.txt gives the run's day (its folder's mtime) and blocks ("HH:MM:SS block A1: run.py ..."). The posts come from
`gh api` unless --comments names a saved JSON list (tests). Writes OUT_DIR/playing.txt; a fetch that fails writes why
and the run stands.
"""
import argparse
import datetime
import json
import os
import re
import subprocess
import sys

REPO = "autonomous-ai/physical-ai"
ISSUE = 8309
TZ = datetime.timezone(datetime.timedelta(hours=7))   # every post's times are GMT+7
PLAYING = re.compile(r"PLAYING on (lamp-[0-9a-z]+)\s+(\d{1,2}):(\d{2})")
MINUTES = re.compile(r"~\s*(\d{1,3})\s*min")
UNTIL = re.compile(r"(?:until about|until|[Hh]ard end)\s+(\d{1,2}):(\d{2})")
DEFAULT_MIN = 60   # a span with no end said is taken as an hour, and marked so
BLOCK = re.compile(r"^(\d{2}):(\d{2}):(\d{2}) block ([AB]\d+): run\.py")
LINE = re.compile(r"^(\d{2}):(\d{2}):(\d{2}) ")


def at(day, h, m, s=0):
    t = datetime.datetime.combine(day, datetime.time(int(h) % 24, int(m), int(s)), TZ)
    return t


def posted(c, day):
    """The post's own time in GMT+7 (its created_at), or noon of `day` when it has none (tests)."""
    t = c.get("created_at")
    if not t:
        return at(day, 12, 0)
    return datetime.datetime.strptime(t, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.timezone.utc).astimezone(TZ)


def spans(comments, day):
    """(lamp, start, end, said_end, comment id) for each PLAYING post. Its HH:MM is the one nearest the post's own
    time (so a 23:50 post saying 00:05 is the next day's); an end before its start is the day after the start."""
    out = []
    for c in comments:
        body = c.get("body") or ""
        m = PLAYING.search(body)
        if not m:
            continue
        when = posted(c, day)
        start = min((at(when.date() + datetime.timedelta(days=d), m[2], m[3]) for d in (-1, 0, 1)),
                    key=lambda t: abs((t - when).total_seconds()))
        u, n = UNTIL.search(body), MINUTES.search(body)
        # A post that says both how long it plays ("~N min") and a cap ("Hard end HH:MM", "until HH:MM") plays for
        # its stated length: the cap is when it must stop, not when it does, and taking it overstates the span
        # (Core Loop's note after GOAL-RUN 1, #9697 c7643424278).
        if n:
            end, said = start + datetime.timedelta(minutes=int(n[1])), True
            if u:
                # The hard end still caps it (Reviewer 3's P3): a span is never taken past when it must stop.
                cap = at(start.date(), u[1], u[2])
                if cap <= start:
                    cap += datetime.timedelta(days=1)
                end = min(end, cap)
        elif u:
            # The end is on the span's own day (Reviewer 3's P2 on #9784: the run's day made an evening post's
            # "until 21:00" the next day's 21:00, a 25 h span over the whole next morning).
            end, said = at(start.date(), u[1], u[2]), True
            if end <= start:
                end += datetime.timedelta(days=1)
        else:
            end, said = start + datetime.timedelta(minutes=DEFAULT_MIN), False
        out.append((m[1], start, end, said, c.get("id")))
    return out


def blocks(log_lines, day):
    """(name, start, end) of each block: from its start line to the next block's start, or the log's last line. `day`
    is the last line's day; a clock that goes back between lines has crossed midnight."""
    times, wraps, prev = [], 0, None
    for line in log_lines:
        t = LINE.match(line)
        if t:
            sec = int(t[1]) * 3600 + int(t[2]) * 60 + int(t[3])
            if prev is not None and sec < prev:
                wraps += 1
            prev = sec
            times.append((line, wraps, t))
    first = day - datetime.timedelta(days=wraps)
    starts, last = [], None
    for line, w, t in times:
        last = at(first + datetime.timedelta(days=w), t[1], t[2], t[3])
        b = BLOCK.match(line)
        if b:
            starts.append((b[4], last))
    out = []
    for k, (name, start) in enumerate(starts):
        end = starts[k + 1][1] if k + 1 < len(starts) else last
        out.append((name, start, max(end or start, start)))
    return out


def overlap_min(a0, a1, b0, b1):
    return max(0.0, (min(a1, b1) - max(a0, b0)).total_seconds() / 60)


def report(comments, log_lines, day, lamp):
    ss = [s for s in spans(comments, day) if s[0] != lamp]
    bs = blocks(log_lines, day)
    lines = []
    if bs:
        run0, run1 = bs[0][1], bs[-1][2]
        near = [s for s in ss if s[2] > run0 and s[1] < run1]
    else:
        near = []
    lines.append(f"playing: {len(near)} other-lamp PLAYING span(s) from #{ISSUE} over the run ({lamp} itself left out)")
    def when(t):   # the date too, when it is not the run's day, so a wrong span shows
        return f"{t:%H:%M}" if t.date() == day else f"{t:%m-%d %H:%M}"
    for name, start, end, said, cid in near:
        lines.append(f"span {name} {when(start)}-{when(end)}{'' if said else ' (no end said: taken as 60 min)'} c{cid}")
    for name, b0, b1 in bs:
        mins = sum(overlap_min(b0, b1, s[1], s[2]) for s in near)
        lamps = sorted({s[0] for s in near if overlap_min(b0, b1, s[1], s[2]) > 0})
        lines.append(f"block {name} {b0:%H:%M:%S}-{b1:%H:%M:%S}: another lamp playing {mins:.1f} min"
                     f"{' (' + ', '.join(lamps) + ')' if lamps else ''}")
    return lines


def fetch(day):
    since = (datetime.datetime.combine(day, datetime.time(0, 0), TZ) - datetime.timedelta(hours=12)).astimezone(
        datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    out = subprocess.run(["gh", "api", "--paginate", f"repos/{REPO}/issues/{ISSUE}/comments?since={since}&per_page=100",
                          "--jq", ".[] | {id, created_at, body}"], capture_output=True, text=True, timeout=60)
    if out.returncode:
        raise RuntimeError(f"gh api rc {out.returncode}")
    return [json.loads(line) for line in out.stdout.splitlines() if line.strip()]


def main(argv=None):
    p = argparse.ArgumentParser()
    p.add_argument("out")
    p.add_argument("--lamp", default="lamp-dbda")
    p.add_argument("--comments")
    a = p.parse_args(argv)
    log = os.path.join(a.out, "log.txt")
    day = datetime.datetime.fromtimestamp(os.path.getmtime(log), TZ).date()
    with open(log) as f:
        log_lines = f.read().splitlines()
    try:
        if a.comments:
            with open(a.comments) as f:
                comments = json.load(f)
        else:
            comments = fetch(day)
        lines = report(comments, log_lines, day, a.lamp)
    except Exception as e:   # the run stands: say why there are no spans
        lines = [f"playing: not read ({type(e).__name__}: {e})"]
    with open(os.path.join(a.out, "playing.txt"), "w") as f:
        f.write("\n".join(lines) + "\n")
    print(lines[0])
    return 0


if __name__ == "__main__":
    sys.exit(main())
