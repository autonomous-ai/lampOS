"""The reader is deterministic: the same samples decode to the same marks.

Needs the hash-locked recognizer environment, `LOCAL_VOSK_MODEL` and
`SYNTHETIC_ROOM_ZIP` (the frozen archive); skipped without them.
"""

import base64
import json
import os
from pathlib import Path
import sys
import unittest
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parent))

MODEL = os.environ.get("LOCAL_VOSK_MODEL")
ARCHIVE = os.environ.get("SYNTHETIC_ROOM_ZIP")


@unittest.skipUnless(MODEL and ARCHIVE, "set LOCAL_VOSK_MODEL and SYNTHETIC_ROOM_ZIP")
class Deterministic(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import numpy as np
        from independent_word import Reader, words
        from verify_independent_word import altered

        cls.reader = Reader(MODEL)
        cls.tracks = {}
        with ZipFile(ARCHIVE) as z:
            said = {}
            for line in z.read("kit/s0/bus/voice_said.jsonl").splitlines():
                r = json.loads(line)
                if "payload_b64" in r:
                    payload = json.loads(base64.b64decode(r["payload_b64"]))
                    said[payload["request"]] = words(payload["text"])
            headers = json.loads(z.read("native-headers.json"))
            frames = np.frombuffer(z.read("native-samples.s16le"), "<i2").reshape(-1, 320)
            for row in json.loads(z.read("joined.json"))["replies"]:
                n = row["play"]
                idx = [i for i, (h, _) in enumerate(headers) if h["at_us"] // 32000000 == n]
                origin = headers[idx[0]][0]["at_us"] - 20000
                word = round((row["marks_us"]["heard"] - origin) * 0.016)
                packet = round((row["marks_us"]["answer_packet"] - origin) * 0.016)
                pcm = frames[idx].flatten()
                # The four tracks Reviewer 1 saw change between decodes with dither on.
                for kind, gap in (("tone", 115), ("buzz", 145), ("buzz", 55), ("noise", 55), ("intact", 0)):
                    cls.tracks[n, kind, gap] = (altered(pcm, word, kind, gap, n), packet, said[n])

    def test_three_decodes_of_each_window_agree(self):
        for key in [(4, "tone", 115), (5, "buzz", 145), (3, "buzz", 55), (2, "noise", 55), (1, "intact", 0)]:
            pcm, packet, expected = self.tracks[key]
            results = {self.reader.locate(pcm, packet, expected) for _ in range(3)}
            self.assertEqual(len(results), 1, key)

    def test_the_loaded_features_have_dither_off(self):
        conf = Path(self.reader._private.name) / "conf/mfcc.conf"
        self.assertTrue(conf.read_text().endswith("--dither=0\n"))


if __name__ == "__main__":
    unittest.main()
