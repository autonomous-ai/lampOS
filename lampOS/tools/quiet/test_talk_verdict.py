"""Tests for talk_verdict.py on made-up block rows shaped as TALK-SAT's."""

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import talk_verdict as tv  # noqa: E402

HEAD = "arm\tblock\tminutes\treplies\tstatus\trepeat_minutes\treplies_in_repeat\n"


def run(rows):
    with tempfile.TemporaryDirectory() as d:
        p = Path(d) / "rows.tsv"
        p.write_text(HEAD + "".join("\t".join(map(str, r)) + "\n" for r in rows))
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            tv.main(["talk_verdict.py", str(p)])
        return out.getvalue()


def sat(p=(0, 0, 0), d=(0, 0, 0), m=(0, 0, 0), void=None):
    rows = []
    for arm, mins, reps, rpt in (
            ("p", (30.0, 28.463, 31.563), p, (0, 0, 3.2)),
            ("d", (30.0, 30.0, 30.0), d, (0, 0, 0)),
            ("m", (30.0, 29.980, 30.059), m, (0, 0, 1.0))):
        for i in range(3):
            st = "valid" if void != (arm, i) else "void:someone_in_view"
            rows.append((arm, f"{arm}{i + 1}", mins[i], reps[i], st, rpt[i], 0))
    return rows


class Verdict(unittest.TestCase):
    def test_a_clean_night_meets_and_says_p_leans_on_its_repeat(self):
        out = run(sat())
        self.assertIn("ARM p hours=1.500 replies=0 an_hour=0.00 upper95=2.00 verdict=MET "
                      "leans_on_repeat=fresh_hours=1.447<1.5", out)
        self.assertIn("ARM d hours=1.500 replies=0 an_hour=0.00 upper95=2.00 verdict=MET "
                      "leans_on_repeat=no", out)
        self.assertIn("GOAL MET", out)

    def test_one_reply_in_one_and_a_half_hours_meets_and_two_do_not(self):
        out = run(sat(p=(1, 0, 0), d=(1, 1, 0)))
        self.assertIn("ARM p hours=1.500 replies=1 an_hour=0.67 upper95=3.16 verdict=MET", out)
        self.assertIn("ARM d hours=1.500 replies=2 an_hour=1.33", out)
        self.assertIn("verdict=NOT MET", out)
        self.assertIn("GOAL NOT MET", out)

    def test_a_void_block_is_left_out_and_named(self):
        out = run(sat(m=(0, 5, 0), void=("m", 1)))
        self.assertIn("ARM m hours=1.001 replies=0 an_hour=0.00", out)
        self.assertIn("verdict=NOT ENOUGH EXPOSURE", out)
        self.assertIn("void=m2(someone_in_view)", out)
        self.assertIn("GOAL NOT MET", out)

    def test_a_short_arm_over_the_rate_is_not_met_at_once(self):
        out = run([("d", "d1", 30.0, 1, "valid", 0, 0)])
        self.assertIn("ARM d hours=0.500 replies=1 an_hour=2.00", out)
        self.assertIn("verdict=NOT MET", out)

    def test_the_upper_bound_matches_the_known_values(self):
        self.assertAlmostEqual(tv.upper95(0, 1.0), 2.996, places=2)
        self.assertAlmostEqual(tv.upper95(1, 1.0), 4.744, places=2)
        self.assertAlmostEqual(tv.upper95(2, 1.0), 6.296, places=2)


if __name__ == "__main__":
    unittest.main()
