"""Host tests without downloads, synthesis, model training or a live robot."""

import argparse
import functools
import json
import operator
import tempfile
import unittest
from pathlib import Path

import numpy as np
import quick


class QuickTests(unittest.TestCase):
    def test_plain_phrase_only(self):
        self.assertEqual(quick.phrase("  Hey   Reachy "), "Hey Reachy")
        for text in ["", "../reachy", "[[phonemes]]", "a" * 49]:
            with self.assertRaises(argparse.ArgumentTypeError):
                quick.phrase(text)

    def test_no_call_in_negatives(self):
        self.assertEqual(
            quick.negatives("Hey Reachy", ["hey reachy", "Hey Reachy please"]),
            quick.negatives("Hey Reachy", []),
        )
        self.assertIn("Hey Lamp", quick.negatives("Hey Reachy", []))

    def test_generated_speakers_are_disjoint(self):
        groups = {"train": set(), "test": set()}
        for row in quick.prompts("Hey Reachy", ["Hey Reechy"]):
            groups[row["split"]].add(row["speaker"])
            self.assertEqual(row["kind"] == "call", row["spoken"] == "Hey Reechy")
        self.assertEqual(len(groups["train"]), 791)
        self.assertEqual(len(groups["test"]), 113)
        self.assertTrue(groups["train"].isdisjoint(groups["test"]))

    def test_pronunciation(self):
        from piper.phonemize_espeak import EspeakPhonemizer

        spoken = quick.pronunciation("Hey Reachy")
        phones = EspeakPhonemizer().phonemize("en-us", spoken)
        self.assertIn("iːtʃi", "".join(functools.reduce(operator.iadd, phones, [])))
        self.assertEqual(quick.pronunciation("Hey Lamp"), "Hey Lamp")

    def test_reuse_rejects_wrong_phrase_and_leakage(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            rows = []
            for split in ("train", "test"):
                for kind in ("call", "near", "talk"):
                    rows.append(
                        {
                            "split": split,
                            "kind": kind,
                            "file": f"{len(rows)}.npy",
                            "text": "Hey Reachy" if kind == "call" else "hello",
                            "speaker": quick.speakers(split)[0],
                        }
                    )
            for row in rows:
                row["spoken"] = quick.pronunciation(row["text"])
            path = root / "clips.json"
            path.write_text(json.dumps(rows))
            self.assertEqual(quick.read_clips(root, "Hey Reachy"), rows)
            with self.assertRaises(ValueError):
                quick.read_clips(root, "Hey Lamp")
            rows[-1]["speaker"] = rows[0]["speaker"]
            path.write_text(json.dumps(rows))
            with self.assertRaises(ValueError):
                quick.read_clips(root, "Hey Reachy")

    def test_flush_does_not_change_the_sound_or_exposure(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "talk.raw"
            sound = np.ones(quick.RATE, dtype="<i2")
            quick.write_replay(path, sound)
            played = np.fromfile(path, dtype="<i2")
            np.testing.assert_array_equal(played[: len(sound)], sound)
            self.assertGreater(len(played) - len(sound), quick.WINDOW)
            self.assertFalse(played[len(sound) :].any())
            sheet = quick.summarize(
                {"talk.raw": "talk"}, "talk.raw\thighest\t1.0\t0.1\n", len(sound)
            )
            self.assertEqual(sheet["talk"]["seconds"], 1)

    def test_unclosed_peak_cannot_count_as_a_miss(self):
        with self.assertRaisesRegex(ValueError, "unclosed"):
            quick.summarize({"a": "call"}, "a\thighest\t0.8\t0.9999\n", quick.RATE)

    def test_count_calls_once_but_all_false_events(self):
        files = {"a": "call", "b": "call", "c": "near", "d": "talk"}
        # Printed peaks round to four places. Only the detector's events count.
        output = "".join(f"{file}\theard\t1.2\t0.98\n" for file in "aacdd")
        with self.assertRaises(ValueError):
            quick.summarize(files, output, 1800 * quick.RATE)
        output += "".join(f"{file}\thighest\t1.2\t0.9000\n" for file in files)
        result = quick.summarize(files, output, 1800 * quick.RATE)
        self.assertEqual(result["call"], {"heard": 1, "total": 2})
        self.assertEqual(result["near"], {"heard": 1, "total": 1})
        self.assertEqual(result["talk"]["false_wakes_per_hour"], 4)


if __name__ == "__main__":
    unittest.main()
