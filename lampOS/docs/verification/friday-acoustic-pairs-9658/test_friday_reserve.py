import json
from itertools import groupby
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_friday_event_times as primary_fixture
from friday_reserve import OPEN, LAST_START, block_disposition, evaluate, primary_order, reserve_order


class Reserve(unittest.TestCase):
    def setUp(self):
        self.plan = primary_order() + reserve_order()
        self.groups = [list(g) for _, g in groupby(self.plan, key=lambda r: (r["block"], r["arm"]))]
        for target in ("test_event_playout.WALL", "test_friday_event_times.WALL"):
            self.enterContext(patch(target, OPEN // 1000000))
        source = primary_fixture.Friday()
        self.addCleanup(source.doCleanups)
        source.make_blocks(self.plan, chronological=True)
        self.blocks = source.blocks
        for (kit, _), group in zip(self.blocks, self.groups, strict=True):
            (kit / "live-playlist.tsv").write_text("n\tid\n" + "".join(
                f"{i}\t{r['clip']}\n" for i, r in enumerate(group, 1)))
            (kit / "not-played-s0.tsv").write_text("n\tid\twhy\n")
            (kit / "receipt-s0.txt").write_text("ended=2026-12-11 07:01:00 done\nnot_played=0\n")

    def test_count_gate_and_combined_candidate(self):
        primary, extra = self.blocks[:-1], self.blocks[-1]
        r = evaluate(primary)
        self.assertFalse(r["reserve_triggered_by_count"])
        with self.assertRaisesRegex(ValueError, "already reached 30"):
            evaluate(primary, extra)
        f = self.blocks[1][0] / "plays-s0.tsv"
        rows = f.read_text().splitlines()
        # Interrupted questions still have native verdicts, but cannot time the whole input.
        f.write_text("\n".join([rows[0], *(r.replace("whole", "stopped") for r in rows[1:8]), *rows[8:]]) + "\n")
        r = evaluate(primary, extra)
        measured = r["primary_arms"]["on"]["event"]["timed"]
        self.assertLess(measured, 30)
        self.assertEqual(r["reserve_arm"]["event"]["timed"], 20)
        self.assertEqual(r["arms"]["on"]["event"]["timed"], measured+20)
        self.assertEqual(r["arms"]["off"], r["primary_arms"]["off"])
        self.assertEqual(len(r["attempts"]),94)

    def test_unrecorded_interruption_and_terminal_mismatch(self):
        kit, _ = self.blocks[0]
        f = kit / "plays-s0.tsv"
        rows = f.read_text().splitlines()
        n, clip = rows[-1].split("\t")[:2]
        f.write_text("\n".join(rows[:-1]) + "\n")
        terminal = kit / "receipt-s0.txt"
        terminal.write_text("ended=2026-12-11 06:10:02 interrupted\nnot_played=0\n")
        with self.assertRaisesRegex(ValueError, "dispositions"):
            evaluate(self.blocks[:-1])
        (kit / "not-played-s0.tsv").write_text(f"n\tid\twhy\n{n}\t{clip}\tinterrupted\n")
        with self.assertRaisesRegex(ValueError, "count or reason"):
            evaluate(self.blocks[:-1])
        terminal.write_text("ended=2026-12-11 06:10:02 interrupted\nnot_played=1 (interrupted)\n")
        self.assertEqual(block_disposition(kit,self.groups[0])[1],{int(n)})
        terminal.write_text("started=2026-12-11 05:00:00\n")
        with self.assertRaisesRegex(ValueError,"terminal"):
            evaluate(self.blocks[:-1])

    def test_receipt_bound_to_recording(self):
        _, path = self.blocks[0]
        receipt = json.loads(path.read_bytes())
        receipt["plays"][0]["attempt"] += 10
        path.write_text(json.dumps(receipt))
        with self.assertRaisesRegex(ValueError, "frozen block"):
            evaluate(self.blocks[:-1])

    def test_booking_order_and_arm(self):
        with self.assertRaisesRegex(ValueError, "eight"):
            evaluate(self.blocks[:7], self.blocks[-1])
        with self.assertRaisesRegex(ValueError, "playlist"):
            evaluate(self.blocks[-2::-1],self.blocks[-1])
        kit, _ = self.blocks[-1]
        f = kit / "plays-s0.tsv"
        rows = f.read_text().splitlines()
        fields = rows[-1].split("\t")
        fields[2:4] = [str(LAST_START + 1),str(LAST_START + 1000001)]
        rows[-1] = "\t".join(fields)
        f.write_text("\n".join(rows)+"\n")
        with self.assertRaisesRegex(ValueError, "outside Friday"):
            evaluate(self.blocks[:-1],self.blocks[-1])


if __name__ == "__main__":
    unittest.main()
