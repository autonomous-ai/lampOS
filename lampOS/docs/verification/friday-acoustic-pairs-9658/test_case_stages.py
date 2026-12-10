import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import case_stages as c  # noqa: E402


class Stages(unittest.TestCase):
    def test_only_numbers_of_answer_stages_since_the_time_leave(self):
        with tempfile.TemporaryDirectory() as d:
            folder = Path(d)
            lines = [
                {"kind": "answer_stages", "at_us": 5_000_000, "turn": 1, "decided_at_us": 4_000_000,
                 "cue_ms": None, "first_answer_audio_ms": 1400, "words": "private"},
                {"wrap": {"kind": "answer_stages", "at_us": 70_000_000, "turn": 2, "decided_at_us": 69_000_000,
                          "cue_ms": 1520, "first_answer_audio_ms": 2100, "from": "line_end"}},
                {"kind": "local_endpoint", "at_us": 80_000_000, "turn": 3},
            ]
            (folder / "metadata").mkdir()
            (folder / "metadata" / "events-0.jsonl").write_text("\n".join(map(json.dumps, lines)) + "\nnot json\n")
            self.assertEqual(c.read(folder, 60_000_000), [
                {"turn": 2, "decided_at_us": 69_000_000, "cue_ms": 1520, "first_answer_audio_ms": 2100}])
            self.assertEqual(len(c.read(folder, 0)), 2)


if __name__ == "__main__":
    unittest.main()
