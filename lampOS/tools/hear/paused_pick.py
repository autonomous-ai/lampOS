#!/usr/bin/env python3
"""GOAL-RUN 2's paused leg: which 40 clips, and each one's pause (#9697, the
PM's c7644315967).

A paused call is a main-way clip cut after the name, then 2 s or 4 s of
silence, then the rest of the same clip. The 40 come from the yw clips
GOAL-RUN 1 heard in one breath, so each paused clip's twin is a call heard,
and the pause is the only thing changed.

Reads a tab-separated table, one row per yw play, with a header:
  n  way  level  voice  heard  cut_ms
`heard` is 1 if GOAL-RUN 1 heard it (step credit), else 0; `cut_ms` is the
clip's cut point after the name in ms, or empty when the clip has no clean
gap there (the counts helper's level check). Numbers and codes only.

Picks, by a seeded order (`--seed`, default 1212):
- only heard clips with a cut point;
- 40 in all: the six ways as evenly as they go (7,7,7,7,6,6 in the ways'
  sorted order), and within a way, the two levels alternated;
- a voice at most once, where the pool allows;
- within each way and level, 2 s and 4 s alternated in pick order, so the
  two pauses hold the same ways and levels.

Prints: n  way  level  voice  cut_ms  pause_ms  (sorted by n), and checks
to stderr. Usage: paused_pick.py [--seed 1212] [--count 40] TABLE
"""
import argparse
import hashlib
import sys

PAUSES_MS = (2000, 4000)


def order_key(seed, n):
    return hashlib.sha256(f"{seed}:{n}".encode()).hexdigest()


def read(lines):
    rows = []
    header = None
    for line in lines:
        fields = line.rstrip("\n").split("\t")
        if header is None:
            header = fields
            continue
        if not line.strip():
            continue
        row = dict(zip(header, fields))
        rows.append(
            {
                "n": int(row["n"]),
                "way": row["way"],
                "level": row["level"],
                "voice": row["voice"],
                "heard": row["heard"] == "1",
                "cut_ms": int(row["cut_ms"]) if row.get("cut_ms", "").strip() else None,
            }
        )
    return rows


def pick(rows, seed=1212, count=40):
    pool = [row for row in rows if row["heard"] and row["cut_ms"] is not None]
    ways = sorted({row["way"] for row in pool})
    all_levels = sorted({row["level"] for row in pool})
    if not ways:
        return []
    base, extra = divmod(count, len(ways))
    quota = {way: base + (1 if index < extra else 0) for index, way in enumerate(ways)}
    picked, voices = [], set()
    for way in ways:
        candidates = sorted(
            (row for row in pool if row["way"] == way),
            key=lambda row: order_key(seed, row["n"]),
        )
        levels = sorted({row["level"] for row in candidates})
        taken = []
        # Two passes: a voice not yet used first, then any, so a small pool
        # still fills its quota. Each pass sweeps again while it takes
        # something: a row passed over because the other level was due is
        # looked at again (the counts helper's fix, c7644664434).
        for fresh_only in (True, False):
            progress = True
            while progress and len(taken) < quota[way]:
                progress = False
                for row in candidates:
                    if len(taken) == quota[way]:
                        break
                    if row in taken or (fresh_only and row["voice"] in voices):
                        continue
                    # Alternate the levels: take this level only if it is
                    # the one due, unless no row of the due level is left.
                    due = levels[len(taken) % len(levels)] if levels else row["level"]
                    if row["level"] != due and any(
                        other["level"] == due
                        and other not in taken
                        and (not fresh_only or other["voice"] not in voices)
                        for other in candidates
                    ):
                        continue
                    taken.append(row)
                    voices.add(row["voice"])
                    progress = True
        # The pauses alternate within each level of the way, starting apart
        # per level and per way, so neither pause holds one level only.
        seen = {}
        for row in taken:
            index = seen.get(row["level"], 0)
            seen[row["level"]] = index + 1
            start = all_levels.index(row["level"]) + ways.index(way)
            picked.append({**row, "pause_ms": PAUSES_MS[(index + start) % 2]})
    return sorted(picked, key=lambda row: row["n"])


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--seed", type=int, default=1212)
    parser.add_argument("--count", type=int, default=40)
    parser.add_argument("table")
    args = parser.parse_args(argv)
    with open(args.table, encoding="utf-8") as table:
        rows = read(table)
    picked = pick(rows, args.seed, args.count)
    out = sys.stdout
    out.write("n\tway\tlevel\tvoice\tcut_ms\tpause_ms\n")
    for row in picked:
        out.write(
            f"{row['n']}\t{row['way']}\t{row['level']}\t{row['voice']}\t{row['cut_ms']}\t{row['pause_ms']}\n"
        )
    by = lambda key: sorted(  # noqa: E731
        {(row[key], row["pause_ms"]) for row in picked}
    )
    count = lambda key, value, pause: sum(  # noqa: E731
        1 for row in picked if row[key] == value and row["pause_ms"] == pause
    )
    sys.stderr.write(f"picked {len(picked)} of {args.count}\n")
    for key in ("way", "level"):
        for value in sorted({row[key] for row in picked}):
            sys.stderr.write(
                f"  {key} {value}: 2 s {count(key, value, 2000)}, 4 s {count(key, value, 4000)}\n"
            )
    voices = [row["voice"] for row in picked]
    sys.stderr.write(f"  voices: {len(set(voices))} distinct of {len(voices)}\n")
    return 0 if len(picked) == args.count else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
