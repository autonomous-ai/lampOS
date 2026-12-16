#!/usr/bin/env python3
"""#7891's class on lamp-dbda: hearings of the name at 0.9 or more (the
product's own bar, `lamp-name --least 0.9`) and what the words rule made of
each, from the rule's journal lines in <arm>/verdicts.txt.

Word-free: it reads only `name words:` lines and `a hearing of the name in no
line` lines, and prints counts of codes (outcome, path, the words' classes
and how many words), never a word.

    python3 -I high_hearings.py ROOT ARM [ARM ...]

A hearing at 0.9 or more is a call on the product today, where the words rule
is off (`deploy/product`: LAMP_SIMPLE_CALL on, LAMP_NAME_WORDS unset). Each row
counted here as `no call` is one the rule holds that the product would not.
"""

import re
import sys
from pathlib import Path

BAR = 0.9
RULE = re.compile(
    r"request (\d+): name words: (call|no call) path=(\S+)( shadow)?"
    r"(?: score=([0-9.]+))?")
NO_LINE = re.compile(r"a hearing of the name in no line: score ([0-9.]+).*?quiet=(\S+)")


def field(raw, name):
    m = re.search(rf" {name}=(\S+)", raw)
    return m.group(1) if m else "-"


def words_bucket(n):
    if n == "-" or not n.isdigit():
        return "-"
    n = int(n)
    return "0" if n == 0 else "1-2" if n <= 2 else "3+"


def band(score):
    return "0.999+" if score >= 0.999 else "0.98-0.999" if score >= 0.98 else "0.90-0.98"


def main(argv):
    if len(argv) < 3:
        raise SystemExit(__doc__)
    root = Path(argv[1])
    for arm in argv[2:]:
        path = root / arm / "verdicts.txt"
        if not path.exists():
            raise SystemExit(f"refused: no verdicts.txt for arm {arm!r} under {root}")
        rows, no_line = {}, {}
        if path.exists():
            with path.open(errors="replace") as f:
                raws = f.readlines()
            for raw in raws:
                m = RULE.search(raw)
                if m and m.group(5) and float(m.group(5)) >= BAR:
                    score = float(m.group(5))
                    outcome = m.group(2) + (" shadow" if m.group(4) else "")
                    key = (band(score), outcome, m.group(3), field(raw, "line"),
                           words_bucket(field(raw, "line_words")), field(raw, "segment"),
                           words_bucket(field(raw, "segment_words")))
                    rows.setdefault(key, []).append(int(m.group(1)))
                    continue
                m = NO_LINE.search(raw)
                if m and float(m.group(1)) >= BAR:
                    key = (band(float(m.group(1))), m.group(2))
                    no_line[key] = no_line.get(key, 0) + 1
        total = sum(len(v) for v in rows.values())
        calls = sum(len(v) for k, v in rows.items() if k[1] == "call")
        print(f"ARM {arm} rule_rows_at_0.9={total} calls={calls} held={total - calls} "
              f"no_line_at_0.9={sum(no_line.values())}")
        for key in sorted(rows):
            b, outcome, p, lc, lw, sc, sw = key
            reqs = ",".join(map(str, sorted(rows[key])))
            print(f"  ROW {arm} band={b} outcome={outcome.replace(' ', '_')} path={p} "
                  f"line={lc} line_words={lw} segment={sc} segment_words={sw} "
                  f"n={len(rows[key])} requests={reqs}")
        for (b, code), n in sorted(no_line.items()):
            print(f"  NO_LINE {arm} band={b} quiet={code} n={n}")


if __name__ == "__main__":
    main(sys.argv)
