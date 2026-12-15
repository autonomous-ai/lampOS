"""#10173 (the PM's c7627503646 point 4): the paired per-line compare and its exact sign test."""
import json
import os
import tempfile
import unittest
from unittest import mock

import ab_report


def line(scene, i, outcome, expect="answer", role="line", latency_s=1.0):
    # An answered line answers within the goal's 5 s unless a test says otherwise.
    return {"scene": scene, "i": i, "role": role, "outcome": outcome, "expect": expect,
            "latency_s": latency_s if outcome == "answered" else None}


class PairedTests(unittest.TestCase):
    def test_sign_test_exact(self):
        self.assertIsNone(ab_report.sign_test(0, 0))
        self.assertEqual(ab_report.sign_test(0, 5), 0.0625)
        self.assertEqual(ab_report.sign_test(3, 3), 1.0)
        self.assertEqual(ab_report.sign_test(1, 9), 0.0215)

    def test_lines_are_matched_within_each_pair(self):
        a1 = {"lines": [line("A", 0, "answered"), line("A", 1, "held"), line("A", 2, "held"), line("A", 3, "unknown"),
                        line("D", 0, "answered", "hold"), line("B", 0, "held", role="question")]}
        b1 = {"lines": [line("A", 0, "answered"), line("A", 1, "answered"), line("A", 2, "held"), line("A", 3, "answered"),
                        line("D", 0, "held", "hold"), line("B", 0, "answered", role="question"), line("C", 0, "answered")]}
        r = ab_report.paired([(a1, b1)])
        self.assertEqual(r["answer"], {"both": 1, "neither": 1, "a_only": 0, "b_only": 2, "unknown": 1, "unpaired": 1, "p": 0.5})
        self.assertEqual(r["hold"], {"both": 0, "neither": 0, "a_only": 1, "b_only": 0, "unknown": 0, "unpaired": 0, "p": 1.0})

    def test_the_same_line_in_another_pair_is_its_own(self):
        a = {"lines": [line("A", 0, "held")]}
        b = {"lines": [line("A", 0, "answered")]}
        self.assertEqual(ab_report.paired([(a, b), (a, b)])["answer"]["b_only"], 2)

    def test_the_goal_counts_a_line_bad_once_and_needs_the_ratio_and_the_sign_test(self):
        # A: 12 answer lines not answered, 2 hold lines answered, 1 answered line spoken over, and a held one spoken over
        # (one bad moment, not two): 16 bad; B: all good but 1. Known paired lines 20.
        a_lines = ([line("A", i, "held") for i in range(12)] + [line("D", i, "answered", "hold") for i in range(2)]
                   + [dict(line("C", 0, "answered"), lamp_spoke_over_it=True, lamp_yielded=False),
                      dict(line("C", 1, "held"), lamp_spoke_over_it=True, lamp_yielded=False),
                      dict(line("C", 2, "answered"), lamp_spoke_over_it=True, lamp_yielded=True)]
                   + [line("E", i, "answered") for i in range(3)])
        b_lines = ([line("A", i, "answered") for i in range(12)] + [line("D", i, "held", "hold") for i in range(2)]
                   + [line("C", 0, "answered"), line("C", 1, "answered"), line("C", 2, "answered")]
                   + [line("E", 0, "held")] + [line("E", i, "answered") for i in (1, 2)])
        g = ab_report.paired([({"lines": a_lines}, {"lines": b_lines})])["bad"]
        self.assertEqual((g["n"], g["a_only"], g["b_only"], g["both"]), (20, 16, 1, 0))
        self.assertEqual((g["per100_a"], g["per100_b"], g["ratio"]), (80.0, 5.0, 0.062))
        self.assertTrue(g["met"])
        # The same with one pair's worth of discordance too small for the test: not met, whatever the ratio.
        g = ab_report.paired([({"lines": [line("A", 0, "held")]}, {"lines": [line("A", 0, "answered")]})])["bad"]
        self.assertEqual((g["ratio"], g["met"]), (0.0, False))
        # An unknown line is counted apart, never as good or bad.
        g = ab_report.paired([({"lines": [line("A", 0, "unknown")]}, {"lines": [line("A", 0, "held")]})])["bad"]
        self.assertEqual((g["n"], g["unknown"], g["ratio"]), (0, 1, None))

    def test_an_answer_after_five_seconds_is_bad_and_one_with_no_latency_unknown(self):
        # #10173 (c7640436605): an answer line is bad when not answered within 5 s of its end.
        a = {"lines": [line("A", 0, "answered", latency_s=5.1), line("A", 1, "answered", latency_s=4.9),
                       line("A", 2, "answered", latency_s=None), line("D", 0, "answered", "hold", latency_s=None)]}
        b = {"lines": [line("A", 0, "answered", latency_s=1.0), line("A", 1, "answered", latency_s=1.0),
                       line("A", 2, "answered", latency_s=1.0), line("D", 0, "held", "hold")]}
        r = ab_report.paired([(a, b)])
        g = r["bad"]
        self.assertEqual((g["n"], g["a_only"], g["b_only"], g["neither"], g["unknown"]), (3, 2, 0, 1, 1))
        # The per-line answered compare is unchanged: all three answer lines were answered in both arms.
        self.assertEqual(r["answer"]["both"], 3)
        # Spoken over without yielding is bad whatever its latency.
        spoke = dict(line("A", 0, "answered", latency_s=None), lamp_spoke_over_it=True, lamp_yielded=False)
        self.assertEqual(ab_report.paired([({"lines": [spoke]}, {"lines": [line("A", 0, "answered")]})])["bad"]["a_only"], 1)


    def test_a_hold_line_answered_late_is_bad_and_an_answer_before_the_end_is_in_time(self):
        # Sixth's P2s on #10706: a room line answered by a later request is a room answer (bad_moments counts it);
        # an answer begun before its line ended is within 5 s, not unknown.
        self.assertTrue(ab_report.bad_line({"outcome": "late"}, "hold"))
        self.assertFalse(ab_report.bad_line({"outcome": "held"}, "hold"))
        self.assertFalse(ab_report.bad_line({"outcome": "answered", "latency_s": None,
                                             "latency_exclusion": "before_play_end"}, "answer"))
        self.assertIsNone(ab_report.bad_line({"outcome": "answered", "latency_s": None,
                                              "latency_exclusion": "missing_question_start"}, "answer"))
    def test_a_second_read_never_replaces_the_folders_report(self):
        with tempfile.TemporaryDirectory() as d, mock.patch.object(ab_report, "report", return_value={"ok": True, "n": 1}), \
                mock.patch.object(ab_report, "text", return_value="report"):
            self.assertEqual(ab_report.main(["ab_report.py", d]), 0)
            with open(os.path.join(d, "ab-report.json")) as f:
                first = f.read()
            ab_report.report.return_value = {"ok": True, "n": 2}
            self.assertEqual(ab_report.main(["ab_report.py", d]), 0)
            with open(os.path.join(d, "ab-report.json")) as f:
                self.assertEqual(f.read(), first)
            rereads = [n for n in os.listdir(d) if n.startswith("ab-report.reread-")]
            self.assertEqual(len(rereads), 1)
            with open(os.path.join(d, rereads[0])) as f:
                self.assertEqual(json.load(f)["n"], 2)

    def test_lines_meant_for_an_answer_are_counted_by_voice(self):
        result = {"bad_moments": {"rows": {}, "exposure_s": 60}, "rows": {}, "implicit": {}, "lines": [
            dict(line("A", 0, "held"), voice="Fred"), dict(line("A", 1, "answered"), voice="Fred"),
            dict(line("A", 2, "held"), voice="Samantha"), dict(line("D", 0, "answered", "hold"), voice="Fred"),
            line("A", 3, "held")]}
        self.assertEqual(ab_report.arm_summary([(None, "B1", result, [])])["by_voice"],
                         {"Fred": {"held": 1, "answered": 1}, "Samantha": {"held": 1}})

    def test_the_goal_is_also_given_without_the_novelty_voices_after_the_full_one(self):
        def block(outcomes):
            return {"lines": [dict(line("A", i, o), voice=v) for i, (o, v) in enumerate(outcomes)]}
        a = block([("held", "Albert"), ("held", "Junior"), ("held", "Fred"), ("held", "Karen")])
        b = block([("held", "Albert"), ("held", "Junior"), ("answered", "Fred"), ("answered", "Karen")])
        r = {"paired": ab_report.paired([(a, b)]),
             "paired_no_novelty": ab_report.paired([({"lines": a["lines"][2:]}, {"lines": b["lines"][2:]})])}
        self.assertEqual(r["paired"]["bad"]["n"], 4)
        self.assertEqual((r["paired_no_novelty"]["bad"]["n"], r["paired_no_novelty"]["bad"]["per100_b"]), (2, 0.0))

    def test_a_line_no_request_reached_is_unknown_unless_the_journal_is_complete(self):
        a = {"lines": [dict(line("G", 0, "not heard", "hold"), in_the_calls_request=False)]}
        b = {"lines": [line("G", 0, "answered", "hold")]}
        self.assertEqual(ab_report.paired([(a, b)])["hold"]["unknown"], 1)
        a["journal_capture_complete"] = True
        self.assertEqual(ab_report.paired([(a, b)])["hold"]["b_only"], 1)

    def test_two_whole_builds_are_ok_only_with_build_arms_and_one_build_each(self):
        # #10671: arm A on 20631, arm B on 20760; refused unless AB_BUILD_ARMS=1, and an arm on two builds still is.
        def ok(names, env):
            with tempfile.TemporaryDirectory() as d, mock.patch.dict(os.environ, env, clear=False), \
                    mock.patch.object(ab_report, "arm_summary", return_value={}), \
                    mock.patch.object(ab_report.bad_moments, "compare", return_value={}), \
                    mock.patch.object(ab_report, "paired", return_value={}):
                for n in names:
                    with open(os.path.join(d, n), "w") as f:
                        json.dump({"lines": [], "bad_moments": {}}, f)
                return ab_report.report(d)["ok"]
        apart = ["20631-ab-A1-20261215-1330.json", "20760-ab-B1-20261215-1410.json"]
        mixed = apart + ["20760-ab-A2-20261215-1450.json", "20760-ab-B2-20261215-1530.json"]
        self.assertFalse(ok(apart, {"AB_BUILD_ARMS": ""}))
        self.assertTrue(ok(apart, {"AB_BUILD_ARMS": "1"}))
        self.assertFalse(ok(mixed, {"AB_BUILD_ARMS": "1"}))


if __name__ == "__main__":
    unittest.main()
