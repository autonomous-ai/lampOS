"""#10173 (Core Loop, 12 Dec): which rule held a line meant for an answer, kept as its tag alone and counted per scene."""
import json
import unittest

import ab_report
import evaluation as ev
import journal_counts

BOOT = "b" * 32
SIMPLE = 'lamp-voice second: request 7: its answer is held back: not "Hey Lamp", and no conversation going on (LAMP_SIMPLE_CALL)'


def raw(t, message, unit="lamp-voice", pid="42"):
    return json.dumps({"_SYSTEMD_UNIT": unit + ".service", "_PID": pid, "_BOOT_ID": BOOT,
                       "__REALTIME_TIMESTAMP": str(int(t * 1_000_000)), "MESSAGE": message}) + "\n"


class HeldByTests(unittest.TestCase):
    def test_the_rules_tag_is_kept_and_nothing_else(self):
        kept = journal_counts.sanitize(raw(1796000000.25, SIMPLE))
        self.assertTrue(kept.endswith("request 7: its answer is held back: held (LAMP_SIMPLE_CALL)\n"), kept)
        self.assertNotIn("Hey Lamp", kept)

    def test_an_issue_tag_is_kept(self):
        kept = journal_counts.sanitize(raw(1796000000.25, "lamp-voice second: request 8: its answer is held back: an echo of its own line (#4175)"))
        self.assertTrue(kept.endswith("its answer is held back: held (#4175)\n"), kept)

    def test_words_after_the_tag_or_no_tag_keep_only_held(self):
        for message in (SIMPLE + " PRIVATE_CANARY", "lamp-voice second: request 9: its answer is held back: what (LAMP_x) said"):
            with self.subTest(message=message):
                kept = journal_counts.sanitize(raw(1796000000.25, message))
                self.assertTrue(kept.endswith("its answer is held back: held\n"), kept)
                self.assertNotIn("PRIVATE_CANARY", kept)

    def test_a_long_number_is_not_an_issue_tag(self):
        # Reviewer 1's P3 (#9784 c7627152849): a tag is an issue number, never a longer number taken from what was said.
        kept = journal_counts.sanitize(raw(1796000000.25, "lamp-voice second: request 9: its answer is held back: x (#1234567)"))
        self.assertTrue(kept.endswith("its answer is held back: held\n"), kept)

    def test_the_first_hold_names_the_rule_even_untagged(self):
        lines = [journal_counts.sanitize(raw(1796000000.25, "lamp-voice second: request 7: its answer is held back: x")),
                 journal_counts.sanitize(raw(1796000001.25, SIMPLE))]
        q = next(iter(ev.requests(ev.parse(lines)).values()))
        self.assertIsNone(q["held_by"])

    def test_the_request_keeps_the_rule(self):
        kept = journal_counts.sanitize(raw(1796000000.25, SIMPLE))
        q = next(iter(ev.requests(ev.parse([kept])).values()))
        self.assertEqual(q["held"][1], "held")
        self.assertEqual(q["held_by"], "LAMP_SIMPLE_CALL")

    def test_the_report_counts_holds_meant_for_an_answer_per_scene(self):
        line = lambda scene, outcome, by, expect="answer": {"scene": scene, "outcome": outcome, "held_by": by, "expect": expect}
        result = {"bad_moments": {"rows": {}, "exposure_s": 60}, "rows": {}, "implicit": {}, "lines": [
            line("A", "held", "LAMP_SIMPLE_CALL"), line("A", "held", "LAMP_SIMPLE_CALL"), line("A", "held", None),
            line("A", "answered", None), line("D", "held", "LAMP_SIMPLE_CALL", "hold"), line("E", "held", "#4285")]}
        a = ab_report.arm_summary([(None, "A1", result, [])])
        self.assertEqual(a["held_by"], {"A": {"LAMP_SIMPLE_CALL": 2, "other": 1}, "E": {"#4285": 1}})


if __name__ == "__main__":
    unittest.main()
