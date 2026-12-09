"""Numeric checks for Friday reference-bank verification. All clip bytes here are synthetic."""

import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from verify_play_inputs import ORDER_SHA, THREE_SHA, inputs_map, layout, pinned


class Bank(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.waves = Path(folder.name)
        self.order = json.loads(
            pinned(Path(__file__).with_name("friday-order.json"), ORDER_SHA)
        )
        source_rows = ["n\tid\tfile\tlevel\tlabel"]
        lines = []
        self.unique = {}
        for r in self.order:
            if r["clip"] in self.unique:
                continue
            clip, n = r["clip"], r["s0_play"]
            raw = f"synthetic wave {clip}".encode()
            (self.waves / f"{clip}.wav").write_bytes(raw)
            digest = hashlib.sha256(raw).hexdigest()
            self.unique[clip] = digest
            source = f"bank/{n}.wav"
            source_rows.append(f"{n}\t{clip}\t{source}\t0.75\tcall")
            name = source if n % 2 else f"./clips/{clip}.wav"
            lines.append(f"{digest}  {name}")
        self.playlist = "\n".join(source_rows).encode()
        self.sums = "\n".join(lines).encode()

    def test_all_slots_retain_the_same_wav_and_level_in_both_arms(self):
        rows = layout(self.order, self.playlist, self.sums, self.waves)
        self.assertEqual(len(rows), 74)
        self.assertEqual(len(self.unique), 37)
        for block in range(1, 5):
            arms = [
                [r for r in rows if r["block"] == block and r["arm"] == a]
                for a in ("off", "on")
            ]
            for group in arms:
                self.assertEqual(
                    [r["local_n"] for r in group], list(range(1, len(group) + 1))
                )
            self.assertEqual(
                [(r["clip"], r["wav_sha256"], r["level"]) for r in arms[0]],
                [(r["clip"], r["wav_sha256"], r["level"]) for r in arms[1]],
            )
        self.assertTrue(all(r["wav_sha256"] == self.unique[r["clip"]] for r in rows))

    def test_changed_bytes_and_wrong_original_play_fail(self):
        wrong = self.order.copy()
        wrong[0] = {**wrong[0], "s0_play": wrong[1]["s0_play"]}
        with self.assertRaises(ValueError):
            layout(wrong, self.playlist, self.sums, self.waves)
        (self.waves / f"{wrong[0]['clip']}.wav").write_bytes(b"restaged differently")
        with self.assertRaises(ValueError):
            layout(self.order, self.playlist, self.sums, self.waves)

    def test_missing_duplicate_or_changed_source_pins_fail(self):
        lines = self.sums.splitlines()
        for bad in (
            b"\n".join(lines[1:]),
            self.sums + b"\n" + lines[0],
            b"unparseable",
        ):
            with self.subTest(first=bad[:8]), self.assertRaises(ValueError):
                layout(self.order, self.playlist, bad, self.waves)
        pin = self.waves / "SHA256SUMS"
        pin.write_bytes(self.sums + b"\n")
        with self.assertRaises(ValueError):
            pinned(pin, hashlib.sha256(self.sums).hexdigest())


class ThreeArm(unittest.TestCase):
    def test_rotated_order_maps_every_clip_to_one_verified_wav_and_level(self):
        order = json.loads(pinned(Path(__file__).with_name("friday-three-order.json"), THREE_SHA))
        with tempfile.TemporaryDirectory() as folder:
            waves = Path(folder)
            rows, lines, seen = ["n\tid\tfile\tlevel\tlabel"], [], set()
            for r in order:
                if r["clip"] in seen:
                    continue
                seen.add(r["clip"])
                raw = f"synthetic wave {r['clip']}".encode()
                (waves / f"{r['clip']}.wav").write_bytes(raw)
                rows.append(f"{r['s0_play']}\t{r['clip']}\tbank/{r['s0_play']}.wav\t0.75\tcall")
                lines.append(f"{hashlib.sha256(raw).hexdigest()}  ./clips/{r['clip']}.wav")
            checked = layout(order, "\n".join(rows).encode(), "\n".join(lines).encode(), waves)
            mapped = inputs_map(checked, waves)
            self.assertEqual(len(checked), 159)
            self.assertEqual(len(mapped), 61)
            self.assertTrue(all(m["level"] == 0.75 and Path(m["wav"]).exists() for m in mapped.values()))
            (waves / f"{order[5]['clip']}.wav").write_bytes(b"changed")
            with self.assertRaises(ValueError):
                layout(order, "\n".join(rows).encode(), "\n".join(lines).encode(), waves)


if __name__ == "__main__":
    unittest.main()
