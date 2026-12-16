import tempfile
import unittest
from pathlib import Path

import ab_report
from test_count import recording


def joint_states(effort_elbow):
    return [
        (i * 80_000, {"name": ["base", "shoulder", "elbow"], "position": [0, 0, 0], "commanded": [0, 0, 0],
                      "effort": [0.0, 0.2, effort_elbow]})
        for i in range(40)
    ]


class Report(unittest.TestCase):
    def test_a_run_folder_gives_its_line_with_the_highest_elbow_load_and_the_lead_kind(self):
        with tempfile.TemporaryDirectory() as root:
            for run, load in (("w1", 0.3), ("c1", 0.316)):
                Path(root, run).mkdir()
                recording(Path(root, run), "body/joint_states", joint_states(load))
            without, led = ab_report.report(root, "w1"), ab_report.report(root, "c1")
        self.assertIn("w1 without", without)
        self.assertIn("highest load shoulder 200 elbow 300;", without)
        self.assertIn("c1 with lead", led)
        self.assertIn("elbow 316;", led)

    def test_a_run_that_is_not_there_gives_nothing(self):
        with tempfile.TemporaryDirectory() as root:
            self.assertIsNone(ab_report.report(root, "w1"))


if __name__ == "__main__":
    unittest.main()
