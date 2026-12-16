"""Tests for high_hearings.py on made-up journal lines (codes only)."""

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import high_hearings as hh  # noqa: E402

P = "2026-12-10T23:50:00+07:00 lamp lamp-voice[1]: lamp-voice second: "
LINES = [
    P + "request 4: name words: no call path=no_path score=0.973 line=other line_words=1 "
        "segment=other segment_words=1 after_ms=300",
    P + "request 29: name words: no call path=no_path score=0.939 line=other line_words=1 "
        "segment=other segment_words=1 after_ms=3300",
    P + "request 13: name words: call path=sure score=1.000 line=greeting_lamp line_words=7 "
        "segment=none segment_words=0 after_ms=500",
    P + "request 50: name words: no call path=no_path score=0.400 line=other line_words=1 "
        "segment=other segment_words=1 after_ms=300",
    "2026-12-10T23:51:00+07:00 lamp lamp-voice[1]: lamp-voice: a hearing of the name in no line: "
    "score 0.950 bright_db 3.1 level_db -40.0 active 3 window_ms 900 quiet=dim (path=no_line)",
]


class HighHearings(unittest.TestCase):
    def test_counts_by_code_over_the_bar_only(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "m").mkdir()
            (Path(d) / "m" / "verdicts.txt").write_text("\n".join(LINES) + "\n")
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                hh.main(["high_hearings.py", d, "m"])
            out = out.getvalue()
        self.assertIn("ARM m rule_rows_at_0.9=3 calls=1 held=2 no_line_at_0.9=1", out)
        self.assertIn("band=0.90-0.98 outcome=no_call path=no_path line=other line_words=1-2 "
                      "segment=other segment_words=1-2 n=2 requests=4,29", out)
        self.assertIn("NO_LINE m band=0.90-0.98 quiet=dim n=1", out)
        self.assertNotIn("requests=50", out)


if __name__ == "__main__":
    unittest.main()
