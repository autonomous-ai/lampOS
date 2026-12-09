import base64
from datetime import datetime
import json
from itertools import groupby
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_friday_event_times as primary_fixture
from friday_reserve import OPEN, LAST_START, ZONE, block_disposition, evaluate, primary_order, reserve_order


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
            clocks = [
                datetime.fromtimestamp(OPEN // 10**9 + group[0]["attempt"] * 40 - 3, ZONE),
                datetime.fromtimestamp(OPEN // 10**9 + group[-1]["attempt"] * 40 + 6, ZONE),
            ]
            (kit / "receipt-s0.txt").write_text(
                f"started={clocks[0]:%Y-%m-%d %H:%M:%S %z}\nended={clocks[1]:%Y-%m-%d %H:%M:%S} done\nnot_played=0\n")

    def test_count_gate_and_combined_candidate(self):
        primary, extra = self.blocks[:-1], self.blocks[-1]
        r = evaluate(primary)
        self.assertFalse(r["reserve_triggered_by_count"])
        with self.assertRaisesRegex(ValueError, "already reached 30"):
            evaluate(primary, extra)
        # Six eligible replies with zero-level playout remain untimed.
        f = self.blocks[1][0] / "s0/bus/voice_playout.jsonl"
        frames = [json.loads(line) for line in f.read_text().splitlines()]
        eligible = {r["attempt"] for r in evaluate(primary)["attempts"] if r["eligible"]}
        changed = 0
        for frame,s in zip(frames[1:], self.groups[1], strict=True):
            if changed < 6 and s["attempt"] in eligible:
                body = json.loads(base64.b64decode(frame["payload_b64"]))
                body["level"] = 0
                frame["payload_b64"] = base64.b64encode(json.dumps(body).encode()).decode()
                changed += 1
        f.write_text("".join(json.dumps(frame)+"\n" for frame in frames))
        r = evaluate(primary, extra)
        measured = r["primary_arms"]["on"]["event"]["timed"]
        self.assertEqual(measured, 29)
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
        orig = terminal.read_text()
        terminal.write_text(orig.replace(" done", " interrupted"))
        with self.assertRaisesRegex(ValueError, "dispositions"):
            evaluate(self.blocks[:-1])
        (kit / "not-played-s0.tsv").write_text(f"n\tid\twhy\n{n}\t{clip}\tinterrupted\n")
        with self.assertRaisesRegex(ValueError, "count or reason"):
            evaluate(self.blocks[:-1])
        terminal.write_text(orig.replace(" done", " interrupted").replace("not_played=0", "not_played=1 (interrupted)"))
        self.assertEqual(block_disposition(kit,self.groups[0])[1],{int(n)})
        terminal.write_text("started=2026-12-11 05:00:00\n")
        with self.assertRaisesRegex(ValueError,"terminal"):
            evaluate(self.blocks[:-1])

    def test_terminal_bounds_and_stopped_prefix(self):
        kit, _ = self.blocks[-2]
        f = kit / "receipt-s0.txt"
        lines = f.read_text().splitlines()
        for end in ("2026-12-11 07:01:00", "2026-99-99 99:99:99", "2026-12-11 05:01:00"):
            f.write_text("\n".join([lines[0], f"ended={end} done", lines[2]]) + "\n")
            with self.assertRaises(ValueError):
                evaluate(self.blocks[:-1], self.blocks[-1])
        f.write_text("\n".join(lines)+"\n")
        plays = kit / "plays-s0.tsv"
        source = plays.read_text()
        plays.write_text(source.replace("whole","stopped",1))
        with self.assertRaisesRegex(ValueError,"dispositions"):
            evaluate(self.blocks[:-1])
        rows = source.splitlines()
        rows[-1] = rows[-1].replace("whole","stopped")
        plays.write_text("\n".join(rows)+"\n")
        with self.assertRaisesRegex(ValueError,"dispositions"):
            evaluate(self.blocks[:-1])
        f.write_text("\n".join(lines).replace(" done"," stopped: guard")+"\n")
        block_disposition(kit,self.groups[-2])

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
