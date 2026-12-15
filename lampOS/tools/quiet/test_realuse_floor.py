"""Tests for realuse_floor.py on made-up answer rows."""

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import realuse_floor as rf  # noqa: E402


def run(answers, minutes=60.0, ticks=None):
    with tempfile.TemporaryDirectory() as d:
        a = Path(d) / "answers.tsv"
        a.write_text("t\twhy\tpresent\tfaces\n"
                     + "".join("\t".join(map(str, r)) + "\n" for r in answers))
        argv = ["realuse_floor.py", str(a), str(minutes)]
        if ticks is not None:
            t = Path(d) / "tally.tsv"
            t.write_text("t\n" + "".join(f"{x}\n" for x in ticks))
            argv.append(str(t))
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            rf.main(argv)
        return out.getvalue()


class Floor(unittest.TestCase):
    def test_an_empty_hour_is_zero_with_its_bound(self):
        out = run([])
        self.assertIn("HOUR answers=0 floor=0 unwanted=0 link_up_minutes=60.0 "
                      "an_hour=0.00 upper95=3.00", out)

    def test_a_call_with_someone_there_is_wanted(self):
        out = run([(10, "SIMPLE_CALLED", 1, 0), (20, "SIMPLE_GOING_ON", 1, 1)])
        self.assertIn("floor=0 unwanted=0", out)

    def test_a_call_to_an_empty_room_and_its_chain_are_unwanted(self):
        out = run([(10, "SIMPLE_CALLED", 0, 0), (25, "SIMPLE_GOING_ON", 1, 0),
                   (40, "SIMPLE_GOING_ON", 1, 1), (300, "SIMPLE_CALLED", 1, 1),
                   (310, "SIMPLE_GOING_ON", 1, 1)])
        self.assertIn("floor=3 unwanted=3", out)

    def test_a_call_with_a_face_in_view_is_not_floor(self):
        out = run([(10, "SIMPLE_CALLED", 0, 1)])
        self.assertIn("floor=0", out)

    def test_a_quiet_path_open_counts_as_a_call(self):
        out = run([(10, "quiet=call_sure", 0, 0)])
        self.assertIn("floor=1", out)

    def test_going_on_with_nobody_present_is_unwanted(self):
        out = run([(10, "SIMPLE_CALLED", 1, 1), (20, "SIMPLE_GOING_ON", 0, 0)])
        self.assertIn("floor=1 unwanted=1", out)

    def test_ticks_match_within_five_seconds_once_each(self):
        out = run([(10, "SIMPLE_CALLED", 1, 1), (100, "SIMPLE_CALLED", 1, 1)],
                  ticks=[12, 13, 200])
        self.assertIn("TALLY ticks=3 matched=1 unmatched=2 ticked_not_floor=1", out)
        self.assertIn("floor=0 unwanted=1", out)

    def test_the_rate_is_over_link_up_minutes(self):
        out = run([(10, "SIMPLE_CALLED", 0, 0)], minutes=30.0)
        self.assertIn("unwanted=1 link_up_minutes=30.0 an_hour=2.00 upper95=9.49", out)

    def test_answers_are_counted_by_why(self):
        out = run([(10, "SIMPLE_CALLED", 1, 1), (20, "SIMPLE_GOING_ON", 1, 1),
                   (30, "SIMPLE_GOING_ON", 1, 1)])
        self.assertIn("WHY SIMPLE_CALLED answers=1", out)
        self.assertIn("WHY SIMPLE_GOING_ON answers=2", out)


if __name__ == "__main__":
    unittest.main()
