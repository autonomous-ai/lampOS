import io
import unittest
from types import SimpleNamespace

import numpy as np
from scipy import signal

from acoustic import measure
from acoustic_capture import RATE, annotate, capture_slice, search_window
from acoustic_report import latency, report


def buffer(pcm, origin=1000.0, block=512):
    chunks = []
    for i in range(0, len(pcm), block):
        data = pcm[i : i + block]
        chunks.append(
            (
                origin + i / RATE,
                origin + (i + len(data)) / RATE,
                bytearray(data.astype("<i2").tobytes()),
            )
        )
    return SimpleNamespace(error=None, chunks=chunks)


def fixture():
    rng = np.random.default_rng(141)
    x = rng.normal(size=RATE)
    x = signal.sosfilt(signal.butter(4, 2400, fs=RATE, output="sos"), x)
    ask = (x * 3000).astype("<i2")
    mic = (rng.normal(size=4 * RATE) * 10).astype("<i2")
    mic[RATE : 2 * RATE] += ask
    start = int(RATE * 1.90)
    mic[start : start + 3 * RATE // 4] += rng.integers(
        -6000, 6000, 3 * RATE // 4, dtype=np.int16
    )
    return buffer(mic), ask


class CaptureTests(unittest.TestCase):
    def test_slice_respects_clock(self):
        src = np.arange(2000, dtype="<i2")
        origin, samples = capture_slice(buffer(src), 1000.01, 1000.10)
        first = round((origin - 1000) * RATE)
        self.assertLessEqual(abs(first - 160), 1)
        np.testing.assert_equal(samples, src[first : first + len(samples)])

    def test_gap_and_drift(self):
        for shift in (0.001, -0.001):
            buf = buffer(np.zeros(4096))
            a, b, data = buf.chunks[2]
            buf.chunks[2] = (a + shift, b + shift, data)
            self.assertIsNone(capture_slice(buf, 1000.0, 1000.22))
        buf = buffer(np.zeros(4096))
        buf.chunks = [
            (a + i * 0.3 / RATE, b + i * 0.3 / RATE, d)
            for i, (a, b, d) in enumerate(buf.chunks)
        ]
        self.assertIsNone(capture_slice(buf, 1000.0, 1000.22))

    def test_missing_coverage_and_recorder_error(self):
        buf = buffer(np.zeros(RATE))
        self.assertIsNone(capture_slice(buf, 999.9, 1000.5))
        self.assertIsNone(capture_slice(buf, 1000.1, 1001.1))
        buf.error = "capture_clock_changed"
        self.assertIsNone(capture_slice(buf, 1000.1, 1000.5))

    def test_capture_through_snapshot_and_report(self):
        buf, ask = fixture()
        plays = [{"t0": 1000.85, "t1": 1002.15}]  # historical integer ID
        lines = [
            {
                "utterance_id": 0,
                "outcome": "answered",
                "expect": "answer",
                "request_count": 1,
                "request_id": 2,
                "direct": True,
                "scene": "A",
                "i": 0,
                "role": "line",
                "latency_s": 2.689,
            }
        ]
        win = search_window(1001.89, 0.02)
        annotate(buf, plays, lines, {0: (ask, RATE)}, {0: win})
        result = lines[0]["acoustic"]
        seconds, reason = latency(result)
        self.assertEqual(reason, "measured")
        self.assertAlmostEqual(seconds, -0.1, delta=0.025)
        for key, expected in [("ask_end", 1002.0), ("answer_start", 1001.9)]:
            self.assertAlmostEqual(
                result["origin_mac_s"] + result[key] / RATE, expected, delta=0.025
            )
        self.assertEqual(lines[0]["latency_s"], 2.689)
        out = io.StringIO()
        report(
            {
                "version": "interleaved-eval/1",
                "blocks": [
                    {
                        "block": 1,
                        "pair": 1,
                        "arm": "new",
                        "evaluation": {"lines": lines},
                    }
                ],
            },
            out,
        )
        self.assertIn("proxy_s\tacoustic", out.getvalue())
        self.assertIn("\t2.689\t-0.", out.getvalue())
        self.assertIn("new\t1\t1\t0\t0\t1", out.getvalue())
        self.assertTrue(any(buf.chunks[RATE // 512 + 1][2]))

    def test_unowned_and_duplicate_ids(self):
        line = {
            "utterance_id": "x",
            "expect": "answer",
            "outcome": "answered",
            "request_count": 1,
            "direct": True,
            "request_id": 2,
        }
        p = {"t0": 1.0, "t1": 2.0, "utterance_id": "x"}
        for plays, lines, reason in [
            ([p], [line], "unattributed"),
            ([p, p], [line], "ambiguous_play"),
            ([p], [line, line.copy()], "ambiguous_play"),
        ]:
            annotate(None, plays, lines, {}, {})
            self.assertTrue(all(row["acoustic"]["reason"] == reason for row in lines))
        self.assertIsNone(search_window(1, 0.11))
        self.assertEqual(
            measure([], RATE, [], RATE, (0, 0), attributed=False).reason, "unattributed"
        )

    def test_invalid_inputs_and_duplicate_request(self):
        self.assertEqual(
            measure([], 16000.5, [], 16000, (0, 1), attributed=True).reason,
            "invalid_rate",
        )
        self.assertEqual(
            measure(np.zeros((2, 2)), 16000, [], 16000, (0, 1), attributed=True).reason,
            "invalid_pcm",
        )
        self.assertEqual(
            measure([], 16000, [], 16000, (0, 1.1), attributed=True).reason,
            "invalid_window",
        )
        plays = [{"utterance_id": i} for i in (1, 2)]
        rows = [
            {"utterance_id": i, "request_id": 7, "request_epoch": 0} for i in (1, 2)
        ]
        annotate(None, plays, rows, {}, {})
        self.assertEqual(
            [row["acoustic"]["reason"] for row in rows], ["unattributed"] * 2
        )

    def test_old_and_corrupt_rows(self):
        self.assertEqual(latency(None), (None, "unavailable"))
        self.assertEqual(
            latency({"version": "kr3-acoustic/1", "reason": "measured"}),
            (None, "invalid_record"),
        )
        out = io.StringIO()
        row = {
            "scene": "A",
            "i": 0,
            "role": "line",
            "outcome": "answered",
            "latency_s": 2.689,
        }
        report(
            {
                "version": "interleaved-eval/1",
                "blocks": [
                    {
                        "block": 1,
                        "pair": 1,
                        "arm": "baseline",
                        "evaluation": {"lines": [row]},
                    }
                ],
            },
            out,
        )
        self.assertIn("2.689\t\tunavailable", out.getvalue())


if __name__ == "__main__":
    unittest.main()
