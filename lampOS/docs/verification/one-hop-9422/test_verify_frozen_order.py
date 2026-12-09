import copy
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest
import wave

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from scene_order import build
from verify_frozen_order import verify


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class FrozenOrder(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.inventory = self.root / "inventory.tsv"
        self.order = self.root / "order.json"
        rows = ["scene_index\twav\tpcm_sha256"]
        for i in range(20):
            name = f"A{i}.wav"
            pcm = i.to_bytes(2, "little") * (100 + i)
            with wave.open(str(self.root / name), "wb") as wav:
                wav.setparams((1, 2, 16000, 0, "NONE", ""))
                wav.writeframes(pcm)
            rows.append(f"{i+1}\t{name}\t{hashlib.sha256(pcm).hexdigest()}")
        self.inventory.write_text("\n".join(rows) + "\n")
        self.native = build(self.root, self.inventory, digest(self.inventory))

    def check(self, content):
        self.order.write_text(json.dumps(content))
        return verify(self.inventory, digest(self.inventory), self.order, digest(self.order))

    def test_new_pcm_identity_still_matches_the_original_pairing(self):
        valid = self.check(self.native)
        self.assertEqual((valid["matched_pairs"], valid["unique_pcm_frames"]), (40, 2190))
        with self.assertRaises(ValueError):
            verify(self.inventory, "0" * 64, self.order, digest(self.order))
        with self.assertRaises(ValueError):
            verify(self.inventory, digest(self.inventory), self.order, "0" * 64)

    def test_even_fresh_hashes_do_not_authorize_a_different_crossover(self):
        for n, key, value in ((1, "arm", "on"), (20, "pair", 21), (40, "pcm_sha256", "0" * 64),
                              (40, "frames", 104), (79, "attempt", 79), (0, "scene_index", True)):
            with self.subTest(key=key):
                output = copy.deepcopy(self.native)
                output["plays"][n][key] = value
                with self.assertRaises(ValueError):
                    self.check(output)
        self.native["plays"].pop()
        with self.assertRaises(ValueError):
            self.check(self.native)

    def test_renamed_or_duplicate_scene_identity_is_detected(self):
        text = self.inventory.read_text()
        self.inventory.write_text(text.replace("A0.wav", "A1.wav", 1))
        with self.assertRaises(ValueError):
            self.check(self.native)
        self.inventory.write_text(text.replace(text.splitlines()[2].split("\t")[-1],
                                              text.splitlines()[1].split("\t")[-1]))
        with self.assertRaises(ValueError):
            self.check(self.native)


if __name__ == "__main__":
    unittest.main()
