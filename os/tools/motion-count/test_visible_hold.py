import math
import tempfile
import unittest

import visible_hold
from test_count import recording

COUNTS = visible_hold.COUNTS


def joints(rows):
    """rows of (shoulder position, shoulder command, elbow position, elbow command) in counts, 80 ms apart."""
    return [
        (i * 80_000, {"name": ["shoulder", "elbow"],
                      "position": [r[0] / COUNTS, r[2] / COUNTS], "commanded": [r[1] / COUNTS, r[3] / COUNTS]}, None)
        for i, r in enumerate(rows)
    ]


class Holding(unittest.TestCase):
    def test_a_joint_still_while_its_command_moves_is_a_hold_with_its_length_and_release_gap(self):
        # 1 s still (13 samples) while the command goes 0 -> 24 counts, then the joint follows.
        rows = [(0, c * 2, 0, 0) for c in range(13)] + [(24, 24, 0, 0)]
        found = visible_hold.holds(joints(rows), "shoulder")
        self.assertEqual(len(found), 1)
        start, seconds, travel, gap = found[0]
        self.assertAlmostEqual(seconds, 0.96, places=2)
        self.assertEqual(round(travel), 24)
        self.assertEqual(round(gap), 24)

    def test_a_still_joint_with_a_still_command_is_not_a_hold(self):
        self.assertEqual(visible_hold.holds(joints([(5, 5, 0, 0)] * 30), "shoulder"), [])

    def test_a_short_still_or_a_small_command_move_is_not_a_hold(self):
        short = [(0, c * 10, 0, 0) for c in range(3)] + [(30, 30, 0, 0)]  # 0.16 s
        small = [(0, c, 0, 0) for c in range(10)] + [(10, 10, 0, 0)]  # 9 counts
        self.assertEqual(visible_hold.holds(joints(short), "shoulder"), [])
        self.assertEqual(visible_hold.holds(joints(small), "shoulder"), [])

    def test_a_joint_that_moves_more_than_the_still_band_ends_the_hold(self):
        rows = [(0, c * 3, 0, 0) for c in range(8)] + [(10, 30, 0, 0)] * 2 + [(10, 40, 0, 0)] * 8
        found = visible_hold.holds(joints(rows), "shoulder")
        self.assertEqual(len(found), 1)

    def test_a_report_counts_the_elbow_and_the_shoulder_apart(self):
        rows = [(0, 0, 0, c * 2) for c in range(13)] + [(0, 0, 24, 24)]
        with tempfile.TemporaryDirectory() as directory:
            recording(directory, "body/joint_states", [(at, state) for at, state, _ in joints(rows)])
            text = visible_hold.report(directory)
        self.assertIn("elbow: 1 holds", text)
        self.assertIn("shoulder: 0 holds", text)


if __name__ == "__main__":
    unittest.main()
