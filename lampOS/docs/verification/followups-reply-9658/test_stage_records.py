"""stage_records keeps only the named numeric fields of two kinds."""
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import stage_records as s  # noqa: E402


class StageRecords(unittest.TestCase):
    def test_words_ids_and_other_kinds_never_leave(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder / "metadata").mkdir()
            lines = [
                {"kind": "answer_stages", "turn": 3, "at_us": 10, "words_ms": 319, "chat_first_ms": None,
                 "first_answer_audio_ms": 1853, "from": "line_end", "text": "hello there",
                 "provider_clocks": {"http_posts": 1, "post_poll_us": 5, "secret": "x"}},
                {"wrapped": {"kind": "local_endpoint", "at_us": 9, "includes_silence_wait_ms": 400,
                             "probability": 0.97, "session": "abcd1234", "words": "go on"}},
                {"kind": "heard", "text": "never"},
            ]
            (folder / "metadata/events-0.jsonl").write_text("".join(json.dumps(x) + "\n" for x in lines) + "not json\n")
            got = s.read(folder)
        self.assertEqual(got, [
            {"kind": "answer_stages", "turn": 3, "at_us": 10, "words_ms": 319, "first_answer_audio_ms": 1853,
             "provider_clocks": {"http_posts": 1, "post_poll_us": 5}},
            {"kind": "local_endpoint", "at_us": 9, "includes_silence_wait_ms": 400, "probability": 0.97},
        ])


if __name__ == "__main__":
    unittest.main()
