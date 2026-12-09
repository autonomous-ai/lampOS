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
            (folder / "events-1.jsonl").write_text("\n".join(map(json.dumps, lines)) + "\nnot json\n")
            self.assertEqual(t.read(folder), [400, 2000])


if __name__ == "__main__":
    unittest.main()
