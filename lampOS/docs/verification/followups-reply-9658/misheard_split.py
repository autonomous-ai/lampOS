#!/usr/bin/env python3
"""Where a question's heard words went wrong (#9695, Builder 2's c7650885550): the free
split before any speech-to-text lamp run. Counts and codes only: no word leaves.

    python3.12 -I misheard_split.py PAIRS.jsonl

PAIRS.jsonl has one line per played question: {"id": "...", "question": "...",
"heard": "..."}, the question as the bank says it and the lamp's heard request (on Mac 2
only). Each is cut into words (lower case, letters, digits and apostrophes) and aligned
(difflib). A line whose words all match is `whole`. Every other line's wrong words are
counted by:

- where: `first` (the line's first word), `last` (its last), `middle`;
- what happened: `missing` (in the question, not heard), `extra` (heard, not asked),
  `changed` (a word heard as another);
- why it may be: `number` (a digit on either side, or a number word against a digit:
  smart_format's writing, not a mishearing), `key_term` (the heard word is one of the
  speech-to-text's key terms: Lamp and the stop and skill words), `name` (the question's
  word is the lamp's name, or the heard one is), else `other`.

It prints the totals, the lines where the only differences are numbers (`format_only`),
the lines whose only difference is a missing last word (`last_only`), and a per-line
table of codes, keyed by the line's id. Never a word.
"""
import difflib
import json
import re
import sys
from collections import Counter

# The key terms' single words (Hold on, Hang on, make a skill and new skill are
# ordinary words one at a time).
SINGLE_KEY_TERMS = {"lamp", "stop", "wait", "enough", "pause", "skill"}
NUMBER_WORDS = {"zero", "one", "two", "three", "four", "five", "six", "seven", "eight",
                "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen",
                "sixteen", "seventeen", "eighteen", "nineteen", "twenty", "thirty", "forty",
                "fifty", "sixty", "seventy", "eighty", "ninety", "hundred", "thousand",
                "million", "first", "second", "third", "half", "percent", "point"}
WORD = re.compile(r"[a-z0-9']+")


def words(text):
    return WORD.findall((text or "").lower())


def numberish(word):
    return any(c.isdigit() for c in word) or word in NUMBER_WORDS


def why(asked, heard):
    """The likely reason for one wrong word (either side may be None)."""
    sides = [w for w in (asked, heard) if w]
    if any(numberish(w) for w in sides):
        return "number"
    if heard and heard in SINGLE_KEY_TERMS and heard != asked:
        return "key_term"
    if "lamp" in sides:
        return "name"
    return "other"


def split(question, heard):
    """Each wrong word as (where, what, why)."""
    q, h = words(question), words(heard)
    out = []
    last = len(q) - 1

    def where(i):
        return "first" if i == 0 else "last" if i >= last else "middle"

    for tag, i1, i2, j1, j2 in difflib.SequenceMatcher(a=q, b=h, autojunk=False).get_opcodes():
        if tag == "equal":
            continue
        asked, got = q[i1:i2], h[j1:j2]
        for k in range(max(len(asked), len(got))):
            a = asked[k] if k < len(asked) else None
            g = got[k] if k < len(got) else None
            what = "changed" if a and g else "missing" if a else "extra"
            at = where(i1 + k) if a else where(min(i1, last))
            out.append((at, what, why(a, g)))
    return out


def main(path):
    totals = Counter()
    lines = whole = format_only = last_only = 0
    table = []
    with open(path) as f:
        rows = [json.loads(line) for line in f if line.strip()]
    for row in rows:
        lines += 1
        wrong = split(row.get("question"), row.get("heard"))
        if not wrong:
            whole += 1
            continue
        totals.update(wrong)
        if all(w[2] == "number" for w in wrong):
            format_only += 1
        if wrong == [("last", "missing", wrong[0][2])] and wrong[0][2] != "number":
            last_only += 1
        table.append((row.get("id"), len(wrong), " ".join(f"{a}/{b}/{c}" for a, b, c in wrong)))
    print(f"misheard_split.py: {lines} lines, {whole} whole, {lines - whole} with a word or more off; "
          f"{format_only} differ only in numbers (format), {last_only} only by a missing last word")
    print()
    print("| where | what | why | words |")
    print("|---|---|---|---:|")
    for (a, b, c), n in sorted(totals.items(), key=lambda kv: (-kv[1], kv[0])):
        print(f"| {a} | {b} | {c} | {n} |")
    print()
    for name, index in (("where", 0), ("what", 1), ("why", 2)):
        c = Counter()
        for key, n in totals.items():
            c[key[index]] += n
        print(f"by {name}: " + ", ".join(f"{k} {v}" for k, v in c.most_common()))
    print()
    print("| id | wrong words | codes |")
    print("|---|---:|---|")
    for id_, n, codes in table:
        print(f"| {id_} | {n} | {codes} |")


if __name__ == "__main__":
    main(sys.argv[1])
