"""stage_split joins each timed reply to its own voice records."""
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import stage_split as s  # noqa: E402


class StageSplit(unittest.TestCase):
    def test_the_reply_splits_into_its_stages_and_a_far_record_is_not_joined(self):
        reply = {"rows": [
            dict(play=1, request=4, verdict_at_us=10_000_000, last_voiced_to_verdict_ms=750,
                 last_voiced_to_answer_start_ms=2900),
            dict(play=2, request=5, verdict_at_us=40_000_000, last_voiced_to_verdict_ms=700,
                 last_voiced_to_answer_start_ms=2800),
        ]}
        lines = [json.dumps(x) for x in (
            {"a": dict(turn=4, decided_at_us=10_001_000, words_ms=320, chat_first_ms=1000,
                       first_answer_audio_ms=1530, provider_clocks=dict(post_poll_us=10_041_000))},
            {"a": dict(turn=5, decided_at_us=40_009_000, words_ms=300)},
            {"b": dict(request=4, connection="reused", first_audio_byte_ms=290, sent_after_words_ms=700)},
            {"b": dict(request=4, connection="new", first_audio_byte_ms=500)},
        )]
        got = s.split(reply, lines)
        r1, r2 = got["rows"]
        self.assertEqual((r1["wait"], r1["words"], r1["posted"], r1["model"], r1["speech"], r1["sound"]),
                         (750, 320, 40.0, 960.0, 530, 620))
        self.assertEqual((r1["tts"], r1["connection"]), (290, "reused"))
        # Final words at 320 ms, the piece sent 700 ms later, first content at 1,000 ms.
        self.assertEqual(r1["piece"], 20)
        self.assertEqual(got["stages"]["first content -> first piece sent (lamp)"]["timed"], 1)
        self.assertFalse(r2["joined"])
        self.assertEqual((got["timed"], got["joined"], got["connections"]["reused"]), (2, 1, 1))


if __name__ == "__main__":
    unittest.main()
