"""The PM's c7640257004: each block of a run is read against other lamps' PLAYING spans from #8309."""
import datetime
import json
import os
import tempfile
import unittest

import playing_spans as ps

DAY = datetime.date(2026, 12, 13)


def post(cid, created, body):
    return {"id": cid, "created_at": created, "body": body}


class PlayingSpansTests(unittest.TestCase):
    def test_each_ending_is_read_and_a_span_with_none_is_marked(self):
        got = ps.spans([
            post(1, "2026-12-13T05:00:00Z", "x: PLAYING on lamp-9adf 12:00: a ROW (~31 min, up to 103)."),
            post(2, "2026-12-13T05:10:00Z", "y: PLAYING on lamp-b028 12:10: parts staged. Hard end 13:00; a dead-man."),
            post(3, "2026-12-13T05:20:00Z", "z: PLAYING on lamp-4ace 12:20: recorded calls, until about 14:30."),
            post(4, "2026-12-13T05:30:00Z", "w: PLAYING on lamp-52e6 12:30: something."),
            post(5, "2026-12-13T05:40:00Z", "no span here"),
        ], DAY)
        self.assertEqual([(n, f"{a:%H:%M}", f"{b:%H:%M}", said, c) for n, a, b, said, c in got], [
            ("lamp-9adf", "12:00", "12:31", True, 1), ("lamp-b028", "12:10", "13:00", True, 2),
            ("lamp-4ace", "12:20", "14:30", True, 3), ("lamp-52e6", "12:30", "13:30", False, 4)])

    def test_a_stated_length_wins_over_a_hard_end_or_until(self):
        for body in ("PLAYING on lamp-9adf 12:00: a run (~25 min). Hard end 13:30.",
                     "PLAYING on lamp-9adf 12:00: until about 14:00, ~25 min"):
            (_, start, end, said, _), = ps.spans([post(1, "2026-12-13T05:00:00Z", body)], DAY)
            self.assertEqual((end - start).total_seconds(), 25 * 60, body)
            self.assertTrue(said)

    def test_a_hard_end_before_the_stated_length_still_caps_it(self):
        (_, start, end, _, _), = ps.spans([post(1, "2026-12-13T05:00:00Z", "PLAYING on lamp-9adf 12:00 (~90 min). Hard end 12:40.")], DAY)
        self.assertEqual((end - start).total_seconds(), 40 * 60)

    def test_a_late_post_for_after_midnight_is_the_next_day(self):
        (_, start, end, _, _), = ps.spans([post(1, "2026-12-12T16:50:00Z", "PLAYING on lamp-9adf 00:05: until about 01:00")],
                                           DAY)
        self.assertEqual((f"{start:%d %H:%M}", f"{end:%d %H:%M}"), ("13 00:05", "13 01:00"))

    def test_an_evening_posts_until_ends_that_evening_not_on_the_runs_day(self):
        # Reviewer 3's P2 on #9784: posts on 12 Dec 20:00 (GMT+7), a run on 13 Dec 08:00-08:40.
        log = ["08:00:00 block A1: run.py", "08:20:00 block B1: run.py", "08:40:00 ab_report rc 0"]
        for body in ("PLAYING on lamp-9adf 20:00: talk (until about 21:00)", "PLAYING on lamp-9adf 20:00: x. Hard end 21:00",
                     "PLAYING on lamp-9adf 20:00 (~60 min)"):
            (_, start, end, _, _), = ps.spans([post(1, "2026-12-12T13:00:00Z", body)], DAY)
            self.assertEqual((f"{start:%d %H:%M}", f"{end:%d %H:%M}"), ("12 20:00", "12 21:00"), body)
            lines = ps.report([post(1, "2026-12-12T13:00:00Z", body)], log, DAY, "lamp-dbda")
            self.assertEqual(lines[0], "playing: 0 other-lamp PLAYING span(s) from #8309 over the run (lamp-dbda itself left out)")
            self.assertIn("block A1 08:00:00-08:20:00: another lamp playing 0.0 min", lines)

    def test_a_span_not_on_the_runs_day_shows_its_date(self):
        log = ["00:10:00 block A1: run.py", "00:50:00 ab_report rc 0"]
        lines = ps.report([post(1, "2026-12-12T16:30:00Z", "PLAYING on lamp-9adf 23:30 (~60 min)")], log, DAY, "lamp-dbda")
        self.assertIn("span lamp-9adf 12-12 23:30-00:30 c1", lines)

    def test_blocks_overlap_and_the_lamp_itself_is_left_out(self):
        log = ["11:58:00 lock taken", "12:00:00 block A1: run.py --label ab-A1", "12:40:00 block B1: run.py --label ab-B1",
               "13:20:00 ab_report rc 0"]
        comments = [post(1, "2026-12-13T05:00:00Z", "PLAYING on lamp-9adf 12:30 (~20 min)"),
                    post(2, "2026-12-13T05:00:00Z", "PLAYING on lamp-dbda 12:00 (~90 min)"),
                    post(3, "2026-12-13T08:00:00Z", "PLAYING on lamp-b028 15:00 (~20 min)")]
        lines = ps.report(comments, log, DAY, "lamp-dbda")
        self.assertEqual(lines[0], "playing: 1 other-lamp PLAYING span(s) from #8309 over the run (lamp-dbda itself left out)")
        self.assertIn("block A1 12:00:00-12:40:00: another lamp playing 10.0 min (lamp-9adf)", lines)
        self.assertIn("block B1 12:40:00-13:20:00: another lamp playing 10.0 min (lamp-9adf)", lines)

    def test_a_run_across_midnight_and_a_failed_fetch_leaves_the_run_standing(self):
        log = ["23:50:00 block A1: run.py", "00:30:00 block B1: run.py", "01:10:00 ab_report rc 0"]
        (_, a0, a1), (_, b0, b1) = ps.blocks(log, DAY)
        self.assertEqual((f"{a0:%d %H:%M}", f"{b0:%d %H:%M}", f"{b1:%d %H:%M}"), ("12 23:50", "13 00:30", "13 01:10"))
        with tempfile.TemporaryDirectory() as d:
            with open(os.path.join(d, "log.txt"), "w") as f:
                f.write("\n".join(log) + "\n")
            with open(os.path.join(d, "c.json"), "w") as f:
                f.write("not json")
            self.assertEqual(ps.main([d, "--comments", os.path.join(d, "c.json")]), 0)
            with open(os.path.join(d, "playing.txt")) as f:
                self.assertTrue(f.read().startswith("playing: not read (JSONDecodeError"))


if __name__ == "__main__":
    unittest.main()
