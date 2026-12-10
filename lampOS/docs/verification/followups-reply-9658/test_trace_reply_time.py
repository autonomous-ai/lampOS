"""trace_reply_time gives each play its own decision on the lamp's wall clock."""
import io
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import trace_reply_time as t  # noqa: E402

HEAD = "n\tid\tstart_ns\tend_ns\tstate_at_start\twaited_ms\tlamp_minus_mac_ns\tlevel\tended\tsince_spoke_ms\tface_in_play\n"
VOICED = "id\tsha256\tms\tlast_word_ms\nA0\taa\t3000\t2600\nA1\tbb\t3000\t2500\n"


class TraceReplyTime(unittest.TestCase):
    def test_a_play_is_timed_from_its_last_voiced_frame_and_an_empty_window_is_not(self):
        # Mac 1,000 s; lamp clock 1 s ahead; monotonic 900 s behind the lamp's wall.
        plays = HEAD + ("1\tA0\t1000000000000\t1003000000000\tr\t0\t1000000000\t70\tnormal\t-\t0\n"
                        "2\tA1\t1050000000000\t1053000000000\tr\t0\t1000000000\t70\tnormal\t-\t0\n"
                        "3\tA0\t1100000000000\t1103000000000\tr\t0\t1000000000\t70\tnormal\t-\t0\n")
        offset = 900_000_000
        # Play 1's lamp start is 1,001 s; its last voiced frame 1,003.6 s; decision 1,004.4 s.
        stages = [json.dumps({"wall_minus_monotonic_us": offset}),
                  json.dumps({"kind": "answer_stages", "decided_at_us": 1_004_400_000 - offset, "first_answer_audio_ms": 1800}),
                  json.dumps({"kind": "answer_stages", "decided_at_us": 1_054_300_000 - offset, "first_answer_audio_ms": None})]
        got = t.read(io.StringIO(VOICED), stages, [io.StringIO(plays)])
        self.assertEqual([r["basis"] for r in got["rows"]], ["timed", "no_answer_audio", "no_decision"])
        self.assertEqual(got["rows"][0]["last_voiced_to_first_answer_audio_ms"], 2600.0)
        self.assertIn("not the speaker event", got["measure"])

    def test_the_first_builders_wrapped_lines_read_the_same(self):
        plays = HEAD + "1\tA0\t1000000000000\t1003000000000\tr\t0\t1000000000\t70\tnormal\t-\t0\n"
        stages = [json.dumps({"counts": {}, "wall_minus_monotonic_us": 900_000_000}),
                  json.dumps({"a": {"decided_at_us": 1_004_400_000 - 900_000_000, "first_answer_audio_ms": 1800}})]
        got = t.read(io.StringIO(VOICED), stages, [io.StringIO(plays)])
        self.assertEqual(got["rows"][0]["last_voiced_to_first_answer_audio_ms"], 2600.0)

    def test_without_the_clock_line_it_refuses(self):
        with self.assertRaises(ValueError):
            t.read(io.StringIO(VOICED), [], [io.StringIO(HEAD)])


if __name__ == "__main__":
    unittest.main()
