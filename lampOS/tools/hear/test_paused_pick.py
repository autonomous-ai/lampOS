#!/usr/bin/env python3
"""Tests for paused_pick.py on a made-up yw table."""
import io
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import paused_pick  # noqa: E402

WAYS = ["excited", "fast", "loud", "normal", "slow", "tired"]


def table(missed=(), uncut=()):
    lines = ["n\tway\tlevel\tvoice\theard\tcut_ms"]
    for n in range(1, 132):
        way = WAYS[n % 6]
        level = "0.5" if (n // 6) % 2 else "1.0"
        voice = f"v{n % 40}"
        heard = "0" if n in missed else "1"
        cut = "" if n in uncut else str(600 + n)
        lines.append(f"{n}\t{way}\t{level}\t{voice}\t{heard}\t{cut}")
    return io.StringIO("\n".join(lines) + "\n")


class Pick(unittest.TestCase):
    def test_forty_spread_over_ways_levels_and_pauses(self):
        picked = paused_pick.pick(paused_pick.read(table()))
        self.assertEqual(len(picked), 40)
        per_way = {way: [row for row in picked if row["way"] == way] for way in WAYS}
        self.assertEqual(sorted(len(rows) for rows in per_way.values()), [6, 6, 7, 7, 7, 7])
        for rows in per_way.values():
            pauses = [row["pause_ms"] for row in rows]
            self.assertLessEqual(abs(pauses.count(2000) - pauses.count(4000)), 1)
            levels = [row["level"] for row in rows]
            self.assertLessEqual(abs(levels.count("0.5") - levels.count("1.0")), 1)
        self.assertLessEqual(abs(sum(row["pause_ms"] == 2000 for row in picked) - 20), 3)
        # Neither pause holds one level only, in any way.
        for rows in per_way.values():
            for level in ("0.5", "1.0"):
                pauses = {row["pause_ms"] for row in rows if row["level"] == level}
                if sum(row["level"] == level for row in rows) >= 2:
                    self.assertEqual(pauses, {2000, 4000}, rows)
        # A voice is reused only where the pool forces it (this table ties
        # voice to way by n's parity, so half the voices fit each way).
        self.assertGreaterEqual(len({row["voice"] for row in picked}), 30)

    def test_only_heard_clips_with_a_cut_point(self):
        missed, uncut = {19, 28, 59, 86}, {7, 8, 9}
        picked = paused_pick.pick(paused_pick.read(table(missed, uncut)))
        self.assertFalse({row["n"] for row in picked} & (missed | uncut))

    def test_the_seed_fixes_the_pick(self):
        rows = paused_pick.read(table())
        self.assertEqual(paused_pick.pick(rows, 1212), paused_pick.pick(rows, 1212))
        self.assertNotEqual(paused_pick.pick(rows, 1212), paused_pick.pick(rows, 7))


if __name__ == "__main__":
    unittest.main()
