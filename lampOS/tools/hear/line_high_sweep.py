#!/usr/bin/env python3
"""How low `line_high` could go (#9697, the PM's c7642770184, item 2).

Reads lamp-voice journals (the kept `journal*.txt` or `journalctl -o cat`
text) and, for each words-rule line the rule ruled no call by `no_path`,
says at which of the swept bars `line_high` would have made it a call. That
path is the rule's last (`name_rule::decide`, step 5): a hearing from the bar
on a line of `HIGH_WORDS_LEAST` (3) words or more whose own words open
neither with a greeting and another name, nor with "OK Lamp", nor with no
words. Lines `line_high` already called (`path=line_high`) are said too, at
every bar at or under their score.

Numbers and codes only: the rule's line holds no word, and nothing else of
the journal is read or written.

Output, one tab-separated row per such line:
  file  request  score  line_class  line_words  path_now  bars
where `bars` lists the swept bars it would be a call at (`0.99,0.97,...`).
The counts helper joins `file` and `request` with its own call and talk
windows (step credit, the loop flag); this tool knows neither.

Usage: line_high_sweep.py [--bars 0.99,0.97,0.95,0.90] JOURNAL...
"""
import argparse
import re
import sys

# `name_rule::ruled`'s line (`lamp-voice second: request N: name words: ...`).
RULED = re.compile(
    r"lamp-voice second: request (?P<request>\d+): name words: "
    r"(?P<call>call|no call) path=(?P<path>[a-z_]+)(?: shadow)? "
    r"score=(?P<score>[0-9.]+) line=(?P<line>[a-z_]+) line_words=(?P<words>\d+) "
)
# `name_rule::HIGH_WORDS_LEAST` and the classes `high_words` refuses.
LEAST_WORDS = 3
REFUSED_CLASSES = {"greeting_another_name", "ok_lamp", "no_words", "none"}


def bars_at(score, line, words, bars):
    """The swept bars `line_high` holds this line at."""
    if words < LEAST_WORDS or line in REFUSED_CLASSES:
        return []
    return [bar for bar in bars if score >= bar]


def sweep(lines, bars, name="-"):
    """Rows for the words-rule lines of one journal."""
    rows = []
    for text in lines:
        match = RULED.search(text)
        if not match or " shadow " in text[match.start() : match.end()]:
            continue
        path = match["path"]
        # Only what line_high can change: a no-path refusal, or its own call.
        if not (
            (match["call"] == "no call" and path == "no_path")
            or (match["call"] == "call" and path == "line_high")
        ):
            continue
        score = float(match["score"])
        words = int(match["words"])
        at = bars_at(score, match["line"], words, bars)
        if not at:
            continue
        rows.append(
            (
                name,
                int(match["request"]),
                f"{score:.3f}",
                match["line"],
                words,
                path,
                ",".join(f"{bar:.2f}" for bar in at),
            )
        )
    return rows


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--bars", default="0.99,0.97,0.95,0.90")
    parser.add_argument("journals", nargs="+")
    args = parser.parse_args(argv)
    bars = sorted({float(bar) for bar in args.bars.split(",")}, reverse=True)
    out = sys.stdout
    out.write("file\trequest\tscore\tline_class\tline_words\tpath_now\tbars\n")
    totals = {bar: 0 for bar in bars}
    for name in args.journals:
        with open(name, encoding="utf-8", errors="replace") as journal:
            for row in sweep(journal, bars, name):
                out.write("\t".join(str(field) for field in row) + "\n")
                for bar in row[6].split(","):
                    totals[float(bar)] += 1
    sys.stderr.write(
        "lines line_high would call, by bar: "
        + " ".join(f"{bar:.2f}={totals[bar]}" for bar in bars)
        + "\n"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
