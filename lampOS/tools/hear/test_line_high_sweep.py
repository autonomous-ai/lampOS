#!/usr/bin/env python3
"""Tests for line_high_sweep.py, on lines in the rule's own form."""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import line_high_sweep as sweep  # noqa: E402

BARS = [0.99, 0.97, 0.95, 0.90]


def ruled(request, call, path, score, line, words):
    return (
        f"Dec 12 09:00:00 lamp lamp-voice[1]: lamp-voice second: request {request}: "
        f"name words: {call} path={path} score={score:.3f} line={line} "
        f"line_words={words} segment=none segment_words=0 after_ms=812 (LAMP_NAME_WORDS)"
    )


class Sweep(unittest.TestCase):
    def test_a_no_path_line_is_swept_by_its_score(self):
        rows = sweep.sweep([ruled(7, "no call", "no_path", 0.962, "other", 6)], BARS)
        self.assertEqual(rows, [("-", 7, "0.962", "other", 6, "no_path", "0.95,0.90")])

    def test_what_line_high_never_takes_is_left_out(self):
        lines = [
            # Too few words.
            ruled(1, "no call", "no_path", 0.995, "other", 2),
            # Another name after a greeting, "OK Lamp", no words, no line.
            ruled(2, "no call", "no_path", 0.995, "greeting_another_name", 5),
            ruled(3, "no call", "ok_lamp", 0.995, "ok_lamp", 5),
            ruled(4, "no call", "no_path", 0.995, "no_words", 0),
            ruled(5, "no call", "no_path", 0.995, "none", 0),
            # Under every bar.
            ruled(6, "no call", "no_path", 0.899, "other", 9),
            # A call by another path: nothing for line_high to change.
            ruled(8, "call", "line", 0.995, "greeting_lamp", 5),
        ]
        self.assertEqual(sweep.sweep(lines, BARS), [])

    def test_its_own_calls_are_said_at_every_bar_under_them(self):
        rows = sweep.sweep([ruled(9, "call", "line_high", 0.993, "other", 13)], BARS)
        self.assertEqual(rows[0][5:], ("line_high", "0.99,0.97,0.95,0.90"))

    def test_shadow_and_other_lines_are_not_read(self):
        lines = [
            ruled(10, "no call", "no_path", 0.98, "other", 5).replace(
                "path=no_path", "path=no_path shadow"
            ),
            "lamp-voice second: request 11: anchored check: call hearing=late window=whole score=0.980",
            "something else entirely",
        ]
        self.assertEqual(sweep.sweep(lines, BARS), [])

    def test_no_word_is_written(self):
        # The rule's line holds no word; the rows hold only its codes.
        rows = sweep.sweep([ruled(12, "no call", "no_path", 0.991, "other", 4)], BARS)
        for field in rows[0]:
            self.assertNotIn(" ", str(field))


if __name__ == "__main__":
    unittest.main()
