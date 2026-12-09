"""Friday first-word timings per case, on the reader's own native fixture."""
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path

BASE = Path(__file__).resolve().parent
sys.path.insert(0, str(BASE))
import friday_words as fw  # noqa: E402
import test_retained_word as tw  # noqa: E402
from test_event_playout import WALL  # noqa: E402

ORDER = json.loads((BASE / "friday-three-order.json").read_bytes())


class FridayWords(unittest.TestCase):
    def setUp(self):
        self.fixture = tw.RetainedWord("report")
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.run_dir = Path(tmp.name)
        (self.run_dir / "segments").mkdir()
        segment = self.fixture.kit / "s0"
        (segment / "lamp_minus_mac_ns").write_text("180000000\n")
        # The fixture's question is its play 2: bank play 2, clip 0410, which is
        # the first frozen Friday case.
        self.case = ORDER[0]
        self.assertEqual((self.case["s0_play"], self.case["clip"]), (2, "0410"))
        start = WALL * 1_000_000 + 32_000_000_000 - 180_000_000
        rows = []
        for c in ORDER:
            if c["attempt"] == self.case["attempt"]:
                rows.append(dict(c, played=True, play_start_ns=start, play_end_ns=start + 16_000_000_000))
                os.symlink(segment, self.run_dir / "segments" / f"{c['attempt']:03d}")
            else:
                rows.append(dict(c, played=False, reason="not_reached"))
        (self.run_dir / "ledger.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))

    def test_the_case_gets_the_readers_own_timing_in_its_arm(self):
        r = fw.report(self.run_dir, BASE, tw.Probe())
        row = next(x for x in r["rows"] if x["attempt"] == self.case["attempt"])
        self.assertEqual((row["reason"], row["last_frame_to_mic_word_ms"]), (0, 2420.0))
        arm = r["arms"][self.case["arm"]]
        self.assertEqual((arm["timed"], arm["p50_ms"], arm["at_least_30"]), (1, 2420.0, False))
        self.assertNotIn("Friday", json.dumps(r))

    def test_missing_mic_is_named(self):
        (self.fixture.kit / "s0/audio1/mic1_audio.jsonl").unlink()
        r = fw.report(self.run_dir, BASE, tw.Probe())
        row = next(x for x in r["rows"] if x["attempt"] == self.case["attempt"])
        self.assertEqual(row["reason"], "missing_segment")


if __name__ == "__main__":
    unittest.main()
