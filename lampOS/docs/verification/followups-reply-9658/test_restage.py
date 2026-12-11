import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import restage  # noqa: E402

S = 1_000_000_000
BOOT = "12345678-1234-1234-1234-123456789abc"


class Restage(unittest.TestCase):
    def setUp(self):
        self.run = Path(tempfile.mkdtemp()) / "run"
        (self.run / "cases").mkdir(parents=True)
        (self.run / "segments" / "001").mkdir(parents=True)
        # block A: cases 1 and 2 (off); block B: case 3 (end); case 4 not played
        plays = [(1, "off", "a" * 32, 1000), (2, "off", "a" * 32, 1060), (3, "end", "b" * 32, 1130)]
        lines = []
        for n, arm, inv, start in plays:
            (self.run / "cases" / f"{n:03d}-before.json").write_text(json.dumps({"invocation": inv, "system_boot": BOOT}))
            lines.append(json.dumps({"attempt": n, "arm": arm, "played": True, "play_start_ns": start * S,
                                     "answer_stages": []}))
        lines.append(json.dumps({"attempt": 4, "arm": "pause", "played": False, "answer_stages": None}))
        (self.run / "ledger.jsonl").write_text("\n".join(lines) + "\n")
        # The session's records by the lamp time they were made (seconds), per invocation.
        self.records = {
            "a" * 32: [(1005, {"turn": 1, "first_answer_audio_ms": 900}),
                       (1065, {"turn": 2, "first_answer_audio_ms": 800})],
            "b" * 32: [(1135, {"turn": 1, "first_answer_audio_ms": 700})],
        }
        self.asked = []

    def read(self, inv, since):
        self.asked.append((inv, since))
        return [r for at, r in self.records[inv] if at >= since]

    def test_each_case_gets_its_own_records_and_the_ledger_only_changes_there(self):
        out = self.run.parent / "out"
        counts = restage.restage(self.run, out, self.read, BOOT)
        self.assertEqual(counts, {"end with_stages": 1, "off with_stages": 2})
        rows = {json.loads(l)["attempt"]: json.loads(l) for l in (out / "ledger.jsonl").read_text().splitlines()}
        self.assertEqual(rows[1]["answer_stages"], [{"turn": 1, "first_answer_audio_ms": 900}])
        self.assertEqual(rows[2]["answer_stages"], [{"turn": 2, "first_answer_audio_ms": 800}])
        self.assertEqual(rows[3]["answer_stages"], [{"turn": 1, "first_answer_audio_ms": 700}])
        self.assertIsNone(rows[4]["answer_stages"])
        self.assertEqual(rows[1]["play_start_ns"], 1000 * S)
        self.assertTrue((out / "segments" / "001").is_dir())
        # the original run is untouched
        orig = [json.loads(l)["answer_stages"] for l in (self.run / "ledger.jsonl").read_text().splitlines()]
        self.assertEqual(orig, [[], [], [], None])
        # each case read from 2 s before its play, and each (invocation, start) once
        self.assertIn(("a" * 32, 998), self.asked)
        self.assertEqual(len(self.asked), len(set(self.asked)))

    def test_a_record_repeated_in_a_later_case_is_taken_off_once(self):
        self.records["a" * 32].append((1066, {"turn": 1, "first_answer_audio_ms": 900}))
        out = self.run.parent / "out2"
        restage.restage(self.run, out, self.read, BOOT)
        rows = {json.loads(l)["attempt"]: json.loads(l) for l in (out / "ledger.jsonl").read_text().splitlines()}
        self.assertEqual(rows[1]["answer_stages"], [{"turn": 1, "first_answer_audio_ms": 900}])
        self.assertEqual(len(rows[2]["answer_stages"]), 2)

    def test_a_reboot_since_the_run_or_a_bad_invocation_writes_nothing(self):
        out = self.run.parent / "out3"
        with self.assertRaises(SystemExit):
            restage.restage(self.run, out, self.read, "another-boot")
        self.assertFalse(out.exists())
        self.assertEqual(self.asked, [])
        receipt = self.run / "cases" / "003-before.json"
        receipt.write_text(json.dumps({"invocation": "b" * 32, "system_boot": "an-earlier-boot"}))
        with self.assertRaises(SystemExit):
            restage.restage(self.run, out, self.read, BOOT)
        receipt.write_text(json.dumps({"invocation": "b; reboot", "system_boot": BOOT}))
        with self.assertRaises(SystemExit):
            restage.restage(self.run, out, self.read, BOOT)
        self.assertFalse(out.exists())


if __name__ == "__main__":
    unittest.main()
