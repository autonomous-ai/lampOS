"""last_voiced finds the end of the last frame within 35 dB of the loudest and over -60 dBFS."""
import io
import math
import struct
import sys
import tempfile
import unittest
import wave
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import last_voiced as lv  # noqa: E402


def wav(path, parts, rate=16000):
    """parts: (ms, amplitude) runs of a 440 Hz tone (amplitude 0 is silence)."""
    samples = []
    for ms, amp in parts:
        for i in range(rate * ms // 1000):
            samples.append(int(amp * math.sin(2 * math.pi * 440 * i / rate)))
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        w.writeframes(struct.pack(f"<{len(samples)}h", *samples))


class LastVoiced(unittest.TestCase):
    def test_quiet_tail_below_35_db_and_silence_are_not_voiced(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp) / "a.wav"
            # 1 s loud, 500 ms at -30 dB (voiced), 300 ms at -40 dB (not), 700 ms silence.
            wav(p, [(1000, 16000), (500, 16000 * 10 ** (-30 / 20)), (300, 16000 * 10 ** (-40 / 20)), (700, 0)])
            self.assertEqual(lv.last_word_ms(p), (1500, 2500))
            out = io.StringIO()
            lv.main([f"q1\t{p}\n"], out)
        rows = out.getvalue().splitlines()
        self.assertEqual(rows[0], "id\tsha256\tms\tlast_word_ms")
        self.assertTrue(rows[1].startswith("q1\t") and rows[1].endswith("\t2500\t1500"))

    def test_a_silent_clip_has_none(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp) / "s.wav"
            wav(p, [(500, 0)])
            self.assertEqual(lv.last_word_ms(p), (None, 500))


if __name__ == "__main__":
    unittest.main()
