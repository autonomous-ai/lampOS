"""#10173 (the PM's c7627503646 point 6): each bare call says whether the body moved by 1 s after its end."""
import json
import unittest

import ab_report
import evaluation as ev
import journal_counts

BOOT = "c" * 32


def raw(t, unit, message, pid="7"):
    return json.dumps({"_SYSTEMD_UNIT": unit + ".service", "_PID": pid, "_BOOT_ID": BOOT,
                       "__REALTIME_TIMESTAMP": str(int(t * 1_000_000)), "MESSAGE": message}) + "\n"


def b_pair(i, t):
    return [{"scene": "B", "i": i, "role": "call", "t0": t, "t1": t + 1, "word_count": 2, "scored": False},
            {"scene": "B", "i": i, "role": "question", "t0": t + 3, "t1": t + 5, "word_count": 5}]


class CallMovedTests(unittest.TestCase):
    def test_a_move_by_1_s_after_the_call_counts_and_a_later_one_does_not(self):
        t = 1796000000.0
        plays = b_pair(0, t) + b_pair(1, t + 60)
        kept = [journal_counts.sanitize(raw(t + 1.6, "lamp-body", "lamp-body: gesture called")),        # 0.6 s after call 0's end
                journal_counts.sanitize(raw(t + 60 + 2.5, "lamp-body", "lamp-body: gesture called"))]   # 1.5 s after call 1's end
        events = ev.parse([k for k in kept if k])
        self.assertEqual(len(events), 2)
        lines = ev.score_played_core(events, plays, 0)["lines"]
        self.assertEqual([(l["i"], l["call_moved_within_1s"]) for l in lines if l["scene"] == "B"], [(0, True), (1, False)])

    def test_the_report_counts_per_scene(self):
        result = {"bad_moments": {"rows": {}, "exposure_s": 60}, "rows": {}, "implicit": {}, "lines": [
            {"scene": "B", "call_moved_within_1s": True}, {"scene": "B", "call_moved_within_1s": False},
            {"scene": "G", "call_moved_within_1s": None}, {"scene": "A", "call_moved_within_1s": True}]}
        self.assertEqual(ab_report.arm_summary([(None, "B1", result, [])])["call_moved"], {"B": {"n": 2, "moved": 1}})


if __name__ == "__main__":
    unittest.main()
