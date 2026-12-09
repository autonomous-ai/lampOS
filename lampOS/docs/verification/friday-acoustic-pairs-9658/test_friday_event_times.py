import base64
import hashlib
import json
import sys
import tempfile
import unittest
from itertools import groupby
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from friday_event_times import run
from test_event_playout import BOOT, MONO, WALL, play, records

BOOT["voice/exchange"] = "cd" * 8


class Friday(unittest.TestCase):
    def setUp(self):
        order = json.loads(Path(__file__).with_name("friday-order.json").read_bytes())
        self.make_blocks(order)

    def make_blocks(self, order, chronological=False):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        base = Path(self.temp.name)
        self.blocks = []
        for i, ((block, arm), group) in enumerate(
            groupby(order, key=lambda x: (x["block"], x["arm"])), 1
        ):
            kit = base / str(i)
            (kit / "s0/bus").mkdir(parents=True)
            BOOT["voice/turn"] = f"{i:016x}"
            rows = []
            turns = []
            chunks = []
            exchanges = []
            answered = []
            receipts = []
            for j, s in enumerate(group, 1):
                slot = s["attempt"] if chronological else j
                origin = (WALL + slot * 40000) * 1000000
                start = MONO + slot * 40000000
                rows.append(
                    f"{j}\t{s['clip']}\t{origin}\t{origin + 3000000000}\t0\twhole"
                )
                turns.append((start + 3400000, dict(request=j, verdict="answered")))
                chunks.append(play(1, j, slot * 40000000 + 4500000, 0.4))
                exchanges.append(
                    (
                        start + 5500000,
                        dict(request=j, cue_ms=None, first_answer_audio_ms=700),
                    )
                )
                answered.append(
                    dict(
                        boot=BOOT["voice/turn"],
                        verdict_seq=j,
                        request=j,
                        play=j,
                        clip=s["clip"],
                        reason="measured",
                        room_first_answer_us=start + 4600000,
                        room_last_input_us=start + 2800000,
                    )
                )
                receipts.append(
                    dict(local_play=j, attempt=s["attempt"], clip=s["clip"], arm=arm)
                )
            (kit / "plays-s0.tsv").write_text(
                "n\tid\tstart_ns\tend_ns\tlamp_minus_mac_ns\tended\n"
                + "\n".join(rows)
                + "\n"
            )
            for topic, events in (
                ("voice/turn", turns),
                ("voice/playout", chunks),
                ("voice/exchange", exchanges),
                ("voice/timing", []),
            ):
                records(kit, topic, events)
            room = kit / "room.json"
            room.write_text(
                json.dumps(
                    dict(
                        segment="s0",
                        scorer="5657c4f81",
                        played=len(rows),
                        answered=answered,
                    )
                )
            )
            receipt = kit / "receipt.json"
            receipt.write_text(
                json.dumps(
                    dict(
                        room=dict(
                            file=room.name,
                            sha256=hashlib.sha256(room.read_bytes()).hexdigest(),
                        ),
                        plays=receipts,
                    )
                )
            )
            self.blocks.append((kit, receipt))
        self.addCleanup(BOOT.update, {"voice/turn": "ab" * 8})

    def test_complete_and_partial_acceptance(self):
        result = run(self.blocks)
        self.assertEqual(len(result["attempts"]), 74)
        for arm in result["arms"].values():
            self.assertEqual(arm["event"]["timed"], 35)
            self.assertTrue(arm["reaches_sample_minimum"])
            self.assertEqual(arm["room_crosschecks"], 35)
        result = run(self.blocks[:1])
        self.assertEqual(result["arms"]["on"]["event"]["timed"], 0)
        self.assertFalse(result["arms"]["off"]["reaches_sample_minimum"])

    def test_uncertain_arm_and_duplicate_receipt(self):
        with self.assertRaises(ValueError):
            run([self.blocks[0]] * 2)
        f = self.blocks[0][1]
        raw = json.loads(f.read_bytes())
        for r in raw["plays"]:
            r["arm"] = None
        f.write_text(json.dumps(raw))
        self.assertEqual(run(self.blocks[:1])["arms"]["off"]["event"]["timed"], 0)
        raw["plays"][0]["clip"] = "0000"
        f.write_text(json.dumps(raw))
        with self.assertRaises(ValueError):
            run(self.blocks[:1])

    def test_outside_native_coverage(self):
        def append(kit, receipt, header=None, repeats=1):
            bus = kit / "s0/bus/voice_turn.jsonl"
            last = json.loads(bus.read_text().splitlines()[-1])
            if header is None:
                header = last["header"].copy()
                header["seq"] += 1
                header["at_unix_ms"] += 600000
                header["at_us"] += 600000000
            last["header"] = header
            last["payload_b64"] = base64.b64encode(
                b'{"request":999,"verdict":"answered"}'
            ).decode()
            with bus.open("a") as f:
                f.write(json.dumps(last) + "\n")
            row = dict(boot=header["boot"], verdict_seq=header["seq"],
                       request=999, reason="outside_play_window")
            room = kit / "room.json"
            data = json.loads(room.read_bytes())
            data["answered"].extend([row] * repeats)
            room.write_text(json.dumps(data))
            r = json.loads(receipt.read_bytes())
            r["room"]["sha256"] = hashlib.sha256(room.read_bytes()).hexdigest()
            receipt.write_text(json.dumps(r))
            return header

        header = append(*self.blocks[0])
        result = run(self.blocks)
        self.assertEqual(result["all_answered_verdicts"], 75)
        self.assertEqual(result["attributed_verdicts"], 74)
        self.assertEqual(result["outside_answered_verdicts"], 1)
        self.assertEqual(result["unattributed"][0]["request"], 999)
        self.assertEqual([a["event"]["timed"] for a in result["arms"].values()], [35, 35])
        append(*self.blocks[1], header=header)
        self.assertEqual(run(self.blocks)["outside_answered_verdicts"], 1)
        append(*self.blocks[2], repeats=2)
        with self.assertRaisesRegex(ValueError, "outside verdict"):
            run(self.blocks)

    def test_inconsistent_native_source(self):
        kit, _ = self.blocks[0]
        f = kit / "s0/bus/voice_turn.jsonl"
        rows = f.read_text().splitlines()
        r = json.loads(rows[1])
        r["payload_b64"] = base64.b64encode(
            b'{"request":194,"verdict":"answered"}'
        ).decode()
        rows[1] = json.dumps(r)
        f.write_text("\n".join(rows) + "\n")
        with self.assertRaisesRegex(ValueError, "native verdict"):
            run(self.blocks[:1])


if __name__ == "__main__":
    unittest.main()
