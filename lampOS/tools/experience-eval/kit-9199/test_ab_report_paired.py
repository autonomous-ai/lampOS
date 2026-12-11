"""#10173 (the PM's c7627503646 point 4): the paired per-line compare and its exact sign test."""
import unittest

import ab_report


def line(scene, i, outcome, expect="answer", role="line"):
    return {"scene": scene, "i": i, "role": role, "outcome": outcome, "expect": expect}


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
        self.assertEqual(r["answer"], {"both": 1, "neither": 1, "a_only": 0, "b_only": 2, "unknown": 2, "p": 0.5})
        self.assertEqual(r["hold"], {"both": 0, "neither": 0, "a_only": 1, "b_only": 0, "unknown": 0, "p": 1.0})

    def test_the_same_line_in_another_pair_is_its_own(self):
        a = {"lines": [line("A", 0, "held")]}
        b = {"lines": [line("A", 0, "answered")]}
        self.assertEqual(ab_report.paired([(a, b), (a, b)])["answer"]["b_only"], 2)


if __name__ == "__main__":
    unittest.main()
