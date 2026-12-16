import base64
import json
import tempfile
import unittest
from pathlib import Path

import count


def recording(directory, topic, messages):
    lines = [json.dumps({"topic": topic, "declaration": {}})]
    for at, payload in messages:
        body = base64.b64encode(json.dumps(payload).encode()).decode()
        lines.append(json.dumps({"header": {"topic": topic, "at_us": at}, "payload_b64": body}))
    Path(directory, topic.replace("/", "_") + ".jsonl").write_text("\n".join(lines) + "\n")


def joints(pairs):
    return [
        (i * 80_000, {"name": ["elbow"], "position": [p], "commanded": [c]})
        for i, (p, c) in enumerate(pairs)
    ]


class Counting(unittest.TestCase):
    def counted(self, pairs, hand=()):
        with tempfile.TemporaryDirectory() as directory:
            recording(directory, "body/joint_states", joints(pairs))
            recording(directory, "body/hand", hand)
            return count.count(directory)[1]

    def test_a_smooth_move_and_a_steady_sag_are_nothing(self):
        self.assertEqual(self.counted([(i * 0.02 - 0.055, i * 0.02) for i in range(40)]), [])

    def test_a_catch_up_in_one_step_is_a_jerk(self):
        found = self.counted([(0.0, 0.0), (0.0, 0.03), (0.09, 0.04)])
        self.assertEqual([m["what"] for m in found], [{"jerk elbow"}])

    def test_a_joint_left_behind_is_a_stall(self):
        found = self.counted([(0.0, i * 0.04) for i in range(5)])
        self.assertEqual([m["what"] for m in found], [{"stall elbow"}])

    def test_a_hold_inside_the_dead_band_is_a_stick_not_a_stall(self):
        pairs = [(0.0, 0.0)] + [(0.0, 0.01 * i) for i in range(1, 7)] + [(0.06, 0.07)]
        with tempfile.TemporaryDirectory() as directory:
            recording(directory, "body/joint_states", joints(pairs))
            recording(directory, "body/hand", ())
            held = count.stuck(directory)
            self.assertEqual(count.count(directory)[1], [])
        self.assertEqual([(h[1], round(h[3], 2)) for h in held], [("elbow", 0.06)])

    def test_a_hand_on_the_lamp_is_not_the_lamps_jerk(self):
        self.assertEqual(self.counted([(0.0, 0.0), (0.09, 0.0)], [(80_000, {"pushed": True})]), [])


if __name__ == "__main__":
    unittest.main()
