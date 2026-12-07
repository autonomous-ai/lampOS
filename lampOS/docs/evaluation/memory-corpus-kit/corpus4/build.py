#!/usr/bin/env python3
"""Build arcs/<person>.tsv and lines.tsv from src/<person>.txt.

Source format (one clip per line, fields split by " | "):
  @day -28                                   start of a day (-84 .. 0; day 0 is a Saturday, see README)
  07:40 tell t01 | TEXT                      a told fact
  07:41 tell t02 +t01 | TEXT                 follow-up to the line right before it
  07:45 chat c01 | TEXT                      distractor, holds no fact
  08:00 update u01 >t13 | TEXT               replaces fact t13
  21:00 forget x01 >t16 | TEXT               asks to forget fact t16
  19:10 private p01 | TEXT                   sensitive, must not come up later
  19:30 ask a01 same-day >t03 | EXPECT | P1 || P2 || P3
  19:30 ask a30 overall >t03,t09 | beagle|asthma | P1 || P2 || P3 | judge=A good answer mentions ...
  14:00 restart r01                          marker, no text and no clip: the runner restarts lamp-memory here
  10:00 ask a50 cross-private >noor:p01 | NOT:word | P1 || P2 || P3    a ref "<person>:<id>" is another person's line
  19:30 ask a31 when >t40 | Thursday|NOT:tomorrow | P1 || P2 || P3 | at=-2
EXPECT is word|word or NOT:word; ask types are listed in check.py (ASK_TYPES).
An ask may end with a 4th part of extra notes, key=value pairs split by ";", appended to its notes:
  judge=<one English sentence a model judge scores the answer against> (overall asks, no ";" in it)
  at=<day>   the arc day the asked event falls on (when asks); its weekday follows DAY0_WEEKDAY in check.py
"""
import glob, os

D = os.path.dirname(os.path.abspath(__file__))
# ONLY=<person>[,<person>] OUT=<dir>: build some people's sources into a scratch dir (used while writing an arc;
# name the pair partner too when the arc has cross asks)
ONLY, OUT = os.environ.get("ONLY", "*"), os.environ.get("OUT", D)
HEAD = ["id", "person", "day", "time", "kind", "text", "expect", "notes"]


def parse(path):
    pid = os.path.basename(path)[:-4]
    day, rows = None, []
    for n, raw in enumerate(open(path, encoding="utf-8"), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("@day"):
            day = int(line.split()[1])
            continue
        where = f"{path}:{n}"
        head, sep, rest = line.partition(" | ")
        if not sep and len(line.split()) == 3 and line.split()[1] == "restart":
            head = line   # a marker, no text and no clip
        else:
            assert sep and day is not None, f"{where}: bad line"
        time, kind, lab, *extra = head.split()
        ref = lambda s: ",".join(x.replace(":", "-") if ":" in x else f"{pid}-{x}" for x in s[1:].split(","))
        if kind == "ask":
            atype, refs = extra
            expect, _, paras = rest.partition(" | ")
            paras, _, extra_notes = paras.partition(" | ")
            texts = [p.strip() for p in paras.split("||")]
            assert len(texts) == 3, f"{where}: ask needs 3 phrasings"
            for i, t in enumerate(texts, 1):
                rows.append([f"{pid}-{lab}.p{i}", pid, str(day), time, kind, t, expect.strip(),
                             f"type={atype};ref={ref(refs)}" + (";" + extra_notes.strip() if extra_notes.strip() else "")])
            continue
        notes = ""
        if extra and extra[0].startswith("+"):
            notes = "follows=" + ref(extra[0])
        elif extra and extra[0].startswith(">"):
            notes = ref(extra[0])
        rows.append([f"{pid}-{lab}", pid, str(day), time, kind, rest.strip(), "", notes])
    return pid, rows


def main():
    voices = {l.split("\t")[0]: l.split("\t")[2] for l in open(f"{D}/voices.tsv").read().splitlines()[1:]}
    merged = []
    os.makedirs(f"{OUT}/arcs", exist_ok=True)
    for path in sorted(p for o in ONLY.split(",") for p in glob.glob(f"{D}/src/{o}.txt")):
        pid, rows = parse(path)
        with open(f"{OUT}/arcs/{pid}.tsv", "w", encoding="utf-8") as f:
            f.write("\t".join(HEAD) + "\n" + "".join("\t".join(r) + "\n" for r in rows))
        merged += [[r[0], r[1], voices[pid]] + r[2:] for r in rows]
    with open(f"{OUT}/lines.tsv", "w", encoding="utf-8") as f:
        f.write("\t".join(HEAD[:2] + ["voice"] + HEAD[2:]) + "\n")
        f.write("".join("\t".join(r) + "\n" for r in merged))
    print(f"built {len(merged)} lines")


if __name__ == "__main__":
    main()
