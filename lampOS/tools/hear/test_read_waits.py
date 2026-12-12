#!/usr/bin/env python3
"""Tests for read_waits.py, on lines in the voice's own forms."""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import read_waits  # noqa: E402

P = "lamp-voice second: "


def ruled(request, call, path, score, segment, late=False):
    late_part = " shadow" if late == "shadow" else ""
    return (
        f"{P}request {request}: name words: {call} path={path}{late_part} score={score} "
        f"line=other line_words=5 segment={segment} segment_words=2 after_ms=2100 (LAMP_NAME_WORDS)"
    )


def timed(request, how, ms):
    return f"{P}request {request}: name words second read: {how} at {ms} ms (LAMP_NAME_WORDS)"


class Waits(unittest.TestCase):
    def test_who_waited_and_how_long(self):
        lines = [
            # Sure: no read asked, no wait.
            ruled(1, "call", "sure", 1.0, "none"),
            # Called by its read, back at 2.3 s.
            timed(2, "back class=greeting_lamp words=2", 2310),
            ruled(2, "call", "segment", 0.62, "greeting_lamp"),
            # Its own words decided it: a read was asked, not waited for.
            ruled(3, "call", "line", 0.4, "none"),
            # No call on a read back saying something else: waited 1.8 s.
            timed(4, "back class=other words=3", 1800),
            ruled(4, "no call", "no_path", 0.7, "other"),
            # Late: kept unread, waited the whole 3 s.
            timed(5, "late past 3000 ms, then back class=greeting_lamp words=2", 4200),
            ruled(5, "call", "unread", 0.95, "late"),
            # A late hearing's line and a shadow line are not the start's.
            ruled(6, "call", "late", 0.91, "greeting_lamp"),
            ruled(7, "no call", "no_path", 0.5, "other", late="shadow"),
        ]
        rows = {row[0]: row for row in read_waits.rows_of(lines)}
        self.assertEqual(sorted(rows), [1, 2, 3, 4, 5])
        self.assertEqual(rows[1][5:], (0, 0))
        self.assertEqual(rows[2][4:], (2310, 1, 2310))
        self.assertEqual(rows[3][5:], (0, 0))
        self.assertEqual(rows[4][5:], (1, 1800))
        self.assertEqual(rows[5][5:], (1, 3000))

    def test_a_read_with_no_timing_line_that_decided_counts_the_whole_wait(self):
        rows = read_waits.rows_of([ruled(9, "no call", "no_path", 0.7, "other")])
        self.assertEqual(rows[0][4:], ("", 1, 3000))


if __name__ == "__main__":
    unittest.main()
