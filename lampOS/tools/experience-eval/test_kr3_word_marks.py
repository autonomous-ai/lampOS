import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch

import numpy as np

import kr3_word_marks as marks


class WordMarkTests(unittest.TestCase):
    def test_blind_slice_and_negative_overlap(self):
        pcm = np.arange(16000, dtype=np.int16)
        commands = iter(["p -1 .1", "p .2 .25", "m .45 .375"])
        heard = []
        record = marks.mark_clip(
            pcm, 123.25, heard.append, lambda _: next(commands), lambda _: None
        )
        self.assertEqual(
            record,
            {
                "reason": "marked",
                "origin_mac_s": 123.25,
                "rate": 16000,
                "ask_end": 7200,
                "answer_start": 6000,
            },
        )
        self.assertEqual(len(heard), 1)
        np.testing.assert_array_equal(heard[0], pcm[3200:4000])

    def test_no_answer_and_unknown_have_no_timestamps(self):
        pcm = np.zeros(16000, dtype=np.int16)
        for cmd, reason in (("n", "no_answer"), ("u", "unknown")):
            self.assertEqual(
                marks.mark_clip(
                    pcm, 3, self.fail, Mock(return_value=cmd), lambda _: None
                ),
                {"reason": reason},
            )

    def test_device_and_capture_ownership(self):
        raw = np.full(16000, 1000, dtype=np.int16)
        buffer = SimpleNamespace(error=None, chunks=[(10, 11, raw.tobytes())])
        output = Mock()
        with (
            patch.dict("sys.modules", {"sounddevice": output}),
            patch.object(marks, "mark_clip", return_value={"reason": "unknown"}),
        ):
            self.assertEqual(
                marks.mark_play(buffer, {"t0": 10.7}, 11, 7), {"reason": "unknown"}
            )
            self.assertEqual(
                output.play.call_args.kwargs,
                {"samplerate": 16000, "device": 7, "blocking": True},
            )
            self.assertFalse(output.play.call_args.args[0].any())  # copy was cleared
            self.assertTrue(np.frombuffer(buffer.chunks[0][2], dtype=np.int16).all())
            buffer.error = "lost"
            self.assertEqual(
                marks.mark_play(buffer, {"t0": 10.7}, 11, 7),
                {"reason": "capture_discontinuity"},
            )
            self.assertEqual(output.play.call_count, 1)
