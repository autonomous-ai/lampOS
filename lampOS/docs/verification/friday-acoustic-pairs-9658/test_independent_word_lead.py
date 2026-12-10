"""A sound before the first word cannot move the reader's mark.

Reviewer 1's 9 Dec point (#9658 c7540366295): the frozen scorer took a 50 ms
tone 75-150 ms before the first word as the word, moving the mark early on 34
of 40 variants. The independent reader must either estimate the same mark as
the intact track, within half a decoder frame (15 ms), or refuse; every intact
track keeps its mark. Covered: the 50 ms tone at Reviewer 1's 75, 100, 125 and 150 ms,
and tone, noise and buzz at the kit's 55, 85, 115 and 145 ms, on all ten tracks.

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
BOUND = 240  # samples: 15 ms, half a 30 ms Vosk frame
LEADS = [("tone", g) for g in (75, 100, 125, 150)] + [
    (k, g) for k in ("tone", "noise", "buzz") for g in (55, 85, 115, 145)
]


@unittest.skipUnless(MODEL and ARCHIVE, "set LOCAL_VOSK_MODEL and SYNTHETIC_ROOM_ZIP")
class LeadSound(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import numpy as np
        from independent_word import Reader, words
        from verify_independent_word import altered

        cls.reader = Reader(MODEL)
        cls.cases = []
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
                cls.cases.append((n, pcm, word, packet, said[n], altered))

    def test_a_lead_sound_leaves_the_mark_or_is_refused(self):
        checked = refused = 0
        worst = 0
        for n, pcm, word, packet, expected, altered in self.cases:
            why, intact = self.reader.locate(pcm, packet, expected)
            self.assertIsNotNone(intact, f"play {n}: intact track has no mark ({why})")
            for kind, gap in LEADS:
                why, mark = self.reader.locate(altered(pcm, word, kind, gap, n), packet, expected)
                if mark is None:
                    refused += 1
                    continue
                checked += 1
                worst = max(worst, abs(mark - intact))
                self.assertLessEqual(abs(mark - intact), BOUND,
                                     f"play {n} {kind} {gap} ms moved the mark {(mark - intact) / 16:.1f} ms")
        print(f"lead sounds: {checked} estimates within {worst / 16:.1f} ms of intact, {refused} refused",
              file=sys.stderr)


if __name__ == "__main__":
    unittest.main()
