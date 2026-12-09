import hashlib
from pathlib import Path
import sys
import tempfile
import unittest
import wave

sys.path.insert(0, str(Path(__file__).resolve().parent))
from scene_order import build


class SceneOrder(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.bank = Path(tmp.name)
        self.table = self.bank / "bank.tsv"
        self.rows = ["scene_index\twav\tpcm_sha256"]
        for i in range(1, 21):
            pcm = i.to_bytes(2, "little") * (30 + i)
            file = f"clip-{i}.wav"
            with wave.open(str(self.bank / file), "wb") as wav:
                wav.setparams((1, 2, 16000, 0, "NONE", ""))
                wav.writeframes(pcm)
            self.rows.append(f"{i}\t{file}\t{hashlib.sha256(pcm).hexdigest()}")

    def make(self, rows, pin=None):
        self.table.write_text("\n".join(rows) + "\n")
        return build(self.bank, self.table, pin or hashlib.sha256(self.table.read_bytes()).hexdigest())

    def test_all_pairs_have_the_same_pcm_in_both_orders(self):
        plan = self.make(self.rows)["plays"]
        self.assertEqual([p["attempt"] for p in plan], list(range(1, 81)))
        for i in range(1, 41):
            a, b = [p for p in plan if p["pair"] == i]
            self.assertEqual((a["arm"], b["arm"]), ("off", "on") if i <= 20 else ("on", "off"))
            self.assertEqual((a["pcm_sha256"], a["frames"]), (b["pcm_sha256"], b["frames"]))
        self.assertTrue(all("wav" not in p for p in plan))

    def test_identity_and_format_refusals(self):
        for changed in (self.rows[:-1], [*self.rows[:-1], self.rows[-2].replace("19\t", "20\t", 1)],
                        [self.rows[0], self.rows[2], self.rows[1], *self.rows[3:]],
                        [*self.rows[:-1], self.rows[-1].replace("clip-20.wav", "../other.wav")]):
            with self.assertRaises(ValueError):
                self.make(changed)
        with self.assertRaises(ValueError):
            self.make(self.rows, "f" * 64)
        wav = self.bank / "clip-20.wav"
        original = wav.read_bytes()
        for invalid in (original[:-2], original[:-1] + b"\xff", original.replace((16000).to_bytes(4, "little"), (8000).to_bytes(4, "little"))):
            wav.write_bytes(invalid)
            with self.assertRaises(ValueError):
                self.make(self.rows)


if __name__ == "__main__":
    unittest.main()
