"""Tests for talk_verdict.py on made-up block rows shaped as TALK-SAT's."""

import contextlib
import io
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import talk_verdict as tv  # noqa: E402

HEAD = "arm\tblock\tminutes\treplies\tstatus\trepeat_minutes\treplies_in_repeat"


def run(rows, held=None, source=None, extra=True):
    """held and source map (arm, index within the arm) to the new columns."""
    held, source = held or {}, source or {}
    lines, seen = [HEAD + ("\theld_back\tsource" if extra else "")], {}
    for r in rows:
        i = seen[r[0]] = seen.get(r[0], -1) + 1
        cells = list(map(str, r))
        if extra:
            cells += [str(held.get((r[0], i), 0)), source.get((r[0], i), "sat")]
        lines.append("\t".join(cells))
    with tempfile.TemporaryDirectory() as d:
        p = Path(d) / "rows.tsv"
        p.write_text("\n".join(lines) + "\n")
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
    def test_one_complete_arm_cannot_meet_the_three_arm_goal(self):
        out = run([("d", "d1", 90, 0, "valid", 0, 0)])
        self.assertIn("ARM d hours=1.500 replies=0", out)
        self.assertIn("missing_arms=m,p", out)
        self.assertIn("GOAL NOT MET", out)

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

    def test_held_back_lines_count_as_replies(self):
        out = run(sat(p=(0, 0, 0)), held={("p", 0): 2})
        self.assertIn("ARM p hours=1.500 replies=2 an_hour=1.33", out)
        self.assertIn("answered=0 held_back=2", out)
        self.assertIn("GOAL NOT MET", out)

    def test_a_pooled_leg_adds_hours_and_sat_alone_is_said_beside(self):
        rows = sat() + [("d", "ud", 30.14, 0, "valid", 0, 0)]
        out = run(rows, source={("d", 3): "today"})
        self.assertIn("ARM d hours=2.002 replies=0 an_hour=0.00", out)
        self.assertIn("SAT-ALONE d hours=1.500 replies=0 an_hour=0.00 upper95=2.00", out)
        self.assertNotIn("SAT-ALONE p", out)

    def test_old_rows_without_the_new_columns_still_read(self):
        out = run(sat(), extra=False)
        self.assertIn("ARM m hours=1.501 replies=0 an_hour=0.00", out)
        self.assertIn("GOAL MET", out)

    def test_simple_holds_are_shown_and_never_counted(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "rows.tsv"
            p.write_text(HEAD + "\theld_back\tsource\theld_simple\n"
                         + "d\td1\t30\t0\tvalid\t0\t0\t0\tsat\t68\n"
                         + "d\td2\t30\t0\tvalid\t0\t0\t0\tsat\t40\n"
                         + "d\td3\t30\t1\tvalid\t0\t0\t0\tsat\t12\n")
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                tv.main(["talk_verdict.py", str(p)])
        out = out.getvalue()
        self.assertIn("ARM d hours=1.500 replies=1 an_hour=0.67", out)
        self.assertIn("verdict=MET", out)
        self.assertIn("answered=1 held_back=0 held_simple=120", out)
        self.assertIn("held_simple=68", out)

    def test_the_upper_bound_matches_the_known_values(self):
        self.assertAlmostEqual(tv.upper95(0, 1.0), 2.996, places=2)
        self.assertAlmostEqual(tv.upper95(1, 1.0), 4.744, places=2)
        self.assertAlmostEqual(tv.upper95(2, 1.0), 6.296, places=2)


class Ours(unittest.TestCase):
    def test_answers_in_our_own_lamp_turns_window_are_shown_never_counted(self):
        head = HEAD + "\tours"
        rows = [
            "d\t1\t30.0\t0\tvalid\t0\t0\t13",
            "d\t2\t30.0\t0\tvalid\t0\t0\t0",
            "d\t3\t30.0\t1\tvalid\t0\t0\t0",
        ]
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "rows.tsv"
            p.write_text("\n".join([head] + rows) + "\n")
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                tv.main(["talk_verdict.py", str(p)])
        text = out.getvalue()
        self.assertIn("BLOCK d 1 minutes=30.000 replies=0", text)
        self.assertIn(" ours=13", text)
        self.assertIn("ARM d hours=1.500 replies=1 ", text)
        self.assertIn("verdict=MET", text)
        self.assertIn("ours=13 (not counted)", text)


class InputValidation(unittest.TestCase):
    def assert_invalid(self, text):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "rows.tsv"
            p.write_text(text)
            out, err = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                result = tv.main(["talk_verdict.py", str(p)])
        self.assertEqual(result, 2)
        self.assertEqual(out.getvalue(), "")
        self.assertIn("INVALID INPUT", err.getvalue())

    def test_empty_or_incomplete_tables_cannot_produce_a_verdict(self):
        for text in ("", HEAD + "\n", "arm\tblock\nd\td1\n",
                     HEAD + "\tarm\nd\td1\t90\t0\tvalid\t0\t0\td\n",
                     HEAD + "\nd\td1\t90\t0\tvalid\t0\n",
                     HEAD + "\nd\td1\t90\t0\tvalid\t0\t0\textra\n"):
            with self.subTest(text=text):
                self.assert_invalid(text)

    def test_bad_counts_and_exposure_are_rejected_before_any_output(self):
        good = "d\td1\t90\t0\tvalid\t0\t0\n"
        for column, value in ((0, "x"), (1, ""), (2, "nan"), (2, "inf"),
                              (2, "-1"), (2, "0"), (3, "-1"), (3, "1.5"),
                              (3, ""), (4, "unknown"), (4, "void:"),
                              (5, "91"), (5, "nan"), (6, "1")):
            row = ["p", "p1", "90", "0", "valid", "0", "0"]
            row[column] = value
            with self.subTest(column=column, value=value):
                self.assert_invalid(HEAD + "\n" + good + "\t".join(row) + "\n")

    def test_duplicate_block_cannot_double_exposure(self):
        row = "d\td1\t45\t0\tvalid\t0\t0\n"
        self.assert_invalid(HEAD + "\n" + row + row)

    def test_whitespace_cannot_disguise_a_duplicate_block(self):
        first = "d\td1\t45\t0\tvalid\t0\t0\tsat\n"
        controls = "p\tp1\t90\t0\tvalid\t0\t0\tsat\n" + \
                   "m\tm1\t90\t0\tvalid\t0\t0\tsat\n"
        for block, source in (("d1 ", "sat"), (" d1", "sat"),
                              ("d1", " sat"), ("d1", "sat "), ("d1", " ")):
            with self.subTest(block=block, source=source):
                second = f"d\t{block}\t45\t0\tvalid\t0\t0\t{source}\n"
                self.assert_invalid(HEAD + "\tsource\n" + first + second + controls)

    def test_blank_source_still_means_sat(self):
        out = run(sat(), source={("d", 0): ""})
        self.assertIn("GOAL MET", out)
        self.assertNotIn("SAT-ALONE", out)

    def test_bad_optional_counts_are_not_silently_accepted(self):
        for name in ("held_back", "held_simple", "ours"):
            self.assert_invalid(HEAD + f"\t{name}\n"
                                + "d\td1\t90\t0\tvalid\t0\t0\t-1\n")

    def test_distinct_sources_can_reuse_a_block_code(self):
        rows = [("d", "d1", 45, 0, "valid", 0, 0)] * 2
        out = run(rows, source={("d", 1): "today"})
        self.assertIn("ARM d hours=1.500 replies=0", out)
        self.assertIn("GOAL NOT MET", out)

    def test_cli_distinguishes_invalid_partial_and_complete_input(self):
        complete = "".join(f"{arm}\t{arm}1\t90\t0\tvalid\t0\t0\n"
                           for arm in ("d", "p", "m"))
        for rows, code, goal in (("", 2, ""),
                                 ("d\td1\t90\t0\tvalid\t0\t0\n", 0, "GOAL NOT MET"),
                                 (complete, 0, "GOAL MET")):
            with self.subTest(code=code, goal=goal), tempfile.TemporaryDirectory() as d:
                p = Path(d) / "rows.tsv"
                p.write_text(HEAD + "\n" + rows)
                result = subprocess.run([sys.executable, "-B", str(Path(tv.__file__)), str(p)],
                                        capture_output=True, text=True, check=False)
                self.assertEqual(result.returncode, code)
                if goal:
                    self.assertIn(goal, result.stdout)
                    self.assertEqual(result.stderr, "")
                else:
                    self.assertEqual(result.stdout, "")
                    self.assertIn("INVALID INPUT", result.stderr)


if __name__ == "__main__":
    unittest.main()
