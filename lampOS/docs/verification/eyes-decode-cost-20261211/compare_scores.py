"""Two `lamp-eyes-replay --asd` runs' scores.jsonl, second by second.

    python3 -I compare_scores.py BEFORE/scores.jsonl AFTER/scores.jsonl

Prints how many seconds were read, how many had any frame's score change,
the largest and mean change, and how many verdicts (`yes`) changed: numbers
only.
"""
import json
import sys


def main(before, after):
    a = [json.loads(line) for line in open(before)]
    b = [json.loads(line) for line in open(after)]
    assert [(x["face"], x["end_us"]) for x in a] == [(x["face"], x["end_us"]) for x in b], "other seconds read"
    changes = [[abs(p - q) for p, q in zip(x["scores"], y["scores"])] for x, y in zip(a, b)]
    every = [d for second in changes for d in second]
    print(
        f"{len(a)} seconds read, {sum(max(c) > 0 for c in changes)} with a score changed, "
        f"largest change {max(every):.6f}, mean {sum(every) / len(every):.8f}, "
        f"verdicts changed {sum(x['yes'] != y['yes'] for x, y in zip(a, b))}, "
        f"yes {sum(x['yes'] for x in a)} and {sum(y['yes'] for y in b)}"
    )


if __name__ == "__main__":
    main(*sys.argv[1:3])
