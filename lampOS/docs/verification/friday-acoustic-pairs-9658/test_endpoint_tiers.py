import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import endpoint_tiers as t  # noqa: E402


class Waits(unittest.TestCase):
    def test_only_local_endpoint_waits_leave_wherever_they_nest(self):
        with tempfile.TemporaryDirectory() as d:
            folder = Path(d)
            lines = [
                {"kind": "local_endpoint", "includes_silence_wait_ms": 400, "owner": "private words"},
                {"t": 1, "event": {"kind": "local_endpoint", "includes_silence_wait_ms": 2000}},
                {"kind": "transcript", "includes_silence_wait_ms": 999, "text": "private"},
                {"kind": "local_endpoint", "includes_silence_wait_ms": "1200"},
            ]
            (folder / "metadata").mkdir()
            (folder / "metadata" / "events-1.jsonl").write_text("\n".join(map(json.dumps, lines)) + "\nnot json\n")
            # A file outside metadata/ or not named events-N is not the voice's record.
            (folder / "other.jsonl").write_text(json.dumps(lines[0]) + "\n")
            self.assertEqual(t.read(folder), [400, 2000])

    def test_since_keeps_only_this_cases_waits(self):
        # A block's cases share one invocation: a case reads from its own start.
        with tempfile.TemporaryDirectory() as d:
            folder = Path(d)
            lines = [
                {"kind": "local_endpoint", "at_us": 1_000_000, "includes_silence_wait_ms": 400},
                {"kind": "local_endpoint", "at_us": 61_000_000, "includes_silence_wait_ms": 1200},
                {"kind": "local_endpoint", "includes_silence_wait_ms": 2000},
            ]
            (folder / "metadata").mkdir()
            (folder / "metadata" / "events-0.jsonl").write_text("\n".join(map(json.dumps, lines)) + "\n")
            self.assertEqual(t.read(folder, 60_000_000), [1200])
            self.assertEqual(t.read(folder), [400, 1200, 2000])

    def test_a_folder_without_metadata_reads_empty(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(t.read(Path(d)), [])


if __name__ == "__main__":
    unittest.main()
