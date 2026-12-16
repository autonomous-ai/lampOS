"""#10173 (Core Loop, 11 Dec): ab_report prints each arm's known bad moments per scene-hour and the voice lane's."""
import unittest

import ab_report


class RatesTests(unittest.TestCase):
    def test_voice_lane_rate_and_its_unknown_bound(self):
        rows = {"calls_not_answered": {"known": 45, "unknown": 3}, "speaking_over_person": {"known": 12, "unknown": 0},
                "unprompted_room_answers": {"known": 9, "unknown": 12}, "late_answers": {"known": 1, "unknown": 8}}
        r = ab_report.rates(rows, 7200)
        self.assertEqual(r["scene_hours"], 2.0)
        self.assertEqual(r["voice_lane"], {"known": 66, "unknown": 15, "per_hour": 33.0, "per_hour_at_most": 40.5})
        self.assertEqual(r["all_known"], 33.5)
        self.assertEqual(r["rows"]["late_answers"], 0.5)

    def test_no_exposure_gives_no_rate(self):
        self.assertIsNone(ab_report.rates({}, 0))

    def test_a_missing_lane_row_counts_zero(self):
        r = ab_report.rates({"calls_not_answered": {"known": 3, "unknown": 0}}, 3600)
        self.assertEqual(r["voice_lane"]["known"], 3)


if __name__ == "__main__":
    unittest.main()
