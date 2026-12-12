import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import arm_stage_split as split  # noqa: E402


def record(inv, words, posted_ms, first, audio, decided=10_000_000, posts=1):
    return json.dumps({"kind": "answer_stages", "invocation": inv, "turn": 1, "decided_at_us": decided,
                       "words_ms": words, "chat_first_ms": first, "first_answer_audio_ms": audio,
                       "provider_clocks": {"http_posts": posts, "post_poll_us": decided + posted_ms * 1000,
                                           "success_headers_us": decided + posted_ms * 1000 + 500_000,
                                           "first_text_delta_us": decided + first * 1000}})


class ArmStageSplit(unittest.TestCase):
    def setUp(self):
        self.run = Path(tempfile.mkdtemp())
        (self.run / "cases").mkdir()
        plays = [(1, "off", "a" * 32), (2, "end", "b" * 32), (3, "end", "b" * 32)]
        (self.run / "ledger.jsonl").write_text("".join(
            json.dumps({"attempt": n, "arm": arm, "played": True}) + "\n" for n, arm, _ in plays)
            + json.dumps({"attempt": 4, "arm": "pause", "played": False}) + "\n")
        for n, _, inv in plays:
            (self.run / "cases" / f"{n:03d}-before.json").write_text(json.dumps({"invocation": inv}))

    def test_stages_per_arm_from_the_voices_records(self):
        lines = [json.dumps({"wall_minus_monotonic_us": 5}),
                 record("aaaaaaaa", 300, 320, 1400, 1800),
                 record("bbbbbbbb", 300, -50, 900, 1300),   # begun early, kept
                 record("bbbbbbbb", 280, 310, 1350, 1750),
                 json.dumps({"kind": "local_endpoint", "invocation": "bbbbbbbb", "includes_silence_wait_ms": 400}),
                 record("cccccccc", 1, 1, 1, 1)]             # not this run's: ignored
        r = split.split(self.run, lines)
        self.assertEqual(sorted(r), ["end", "off"])
        off = r["off"]["stages"]
        self.assertEqual(off["line end -> chat posted (negative: begun early)"]["p50"], 320)
        self.assertEqual(off["chat posted -> first words"]["p50"], 1080)
        self.assertEqual(off["first words -> first answer audio"]["p50"], 400)
        self.assertEqual(off["chat posted -> response headers"]["p50"], 500)
        end = r["end"]
        self.assertEqual(end["chats_posted_before_line_end"], 1)
        self.assertEqual(end["stages"]["line end -> chat posted (negative: begun early)"]["n"], 2)
        self.assertEqual(end["stages"]["end-of-speech wait (last sound -> line end)"]["p50"], 400)
        self.assertEqual(end["stages"]["line end -> first answer audio"]["p50"], 1300)
        self.assertIn("| line end -> final words |", split.markdown(r))

    def test_a_record_with_two_posts_gives_no_chat_marks(self):
        r = split.split(self.run, [record("aaaaaaaa", 300, 320, 1400, 1800, posts=2)])
        self.assertEqual(r["off"]["stages"]["chat posted -> first words"]["n"], 0)
        self.assertEqual(r["off"]["stages"]["line end -> first answer audio"]["n"], 1)


if __name__ == "__main__":
    unittest.main()
