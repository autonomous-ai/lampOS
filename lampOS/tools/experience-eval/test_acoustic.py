import io
import unittest
from types import SimpleNamespace

import numpy as np
from scipy import signal

from acoustic import measure
from acoustic_capture import RATE, annotate, capture_slice, search_window
from acoustic_report import latency, report
from qualify_acoustic import failed_targets, room_ir, summary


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


def delayed_lamp_fixture():
    """Source-only analogue of review call 314. All positions are 16 kHz samples."""
    rng = np.random.default_rng(23)
    t = np.arange(40160) / RATE
    reference = np.zeros(42560)
    reference[1200:41360] = rng.uniform(-0.20, 0.20, len(t)) * (
        0.65 + 0.2 * np.sin(19 * t)
    )
    mic = rng.normal(0, 0.0007, 150420)
    mic[10212:50372] += reference[1200:41360]

    # A voiced harmonic series changes pitch and timbre during a syllable.
    t = np.arange(5333) / RATE
    pitch = rng.uniform(90, 190) + 4 * np.sin(18 * t) + 5 * t
    phase = 2 * np.pi * np.cumsum(pitch) / RATE
    prior = np.zeros(len(t))
    for harmonic in range(1, 10):
        carrier = np.sin(harmonic * phase + rng.uniform(0, 2 * np.pi))
        envelope = 0.48 + 0.4 * np.sin(t * rng.uniform(8, 24) + harmonic)
        prior += carrier * envelope / harmonic**0.95
    prior *= 0.16
    echo = 0.35 * signal.fftconvolve(prior, room_ir(rng, True))
    mic[85076 : 85076 + len(echo)] += echo
    without_prior = mic.copy()
    mic[3213:8546] += prior
    return reference, mic, without_prior


class CaptureTests(unittest.TestCase):
    def test_independent_input_edge_requires_the_end_of_the_recorded_reference(self):
        rng = np.random.default_rng(9658)
        ask = rng.integers(-4000, 4000, RATE, dtype=np.int16)
        pcm = rng.integers(-8, 8, 3 * RATE, dtype=np.int16)
        pcm[RATE : 2 * RATE] += ask

        def input_edge(samples):
            return measure(samples, RATE, ask, RATE, (len(samples)-1, len(samples)),
                           attributed=True, input_only=True)

        result = input_edge(pcm)
        self.assertEqual(result.reason, "input_measured")
        self.assertLessEqual(abs(result.ask_end - 2 * RATE), RATE // 200)
        self.assertIsNone(result.answer_start)
        self.assertIsNone(result.latency_ms)
        for length in (RATE // 25, RATE // 4):
            missing = pcm.copy()
            missing[2 * RATE - length:2 * RATE] = 0
            self.assertIsNone(input_edge(missing).ask_end)
        self.assertIsNone(input_edge(pcm[:2 * RATE + RATE // 20]).ask_end)

    def test_delayed_lamp_speech_is_not_a_new_answer(self):
        # 2d6d8bf58 returned ask_end=50452 and answer_start=85040 (2161.75 ms).
        reference, echo_only, new_sound = delayed_lamp_fixture()

        def detect(track):
            pcm = np.rint(track * 32768).clip(-32768, 32767).astype(np.int16)
            return measure(pcm, RATE, reference, RATE, (79635, 107580), attributed=True)

        rejected = detect(echo_only)
        self.assertEqual(rejected.reason, "repeated_room_audio")
        self.assertIsNone(rejected.latency_ms)
        self.assertEqual(detect(new_sound).reason, "measured")

    def test_qualification_gates_use_all_attempts(self):
        rows = [
            {
                "condition": condition,
                "reason": "measured",
                "ask_end_error_ms": 0,
                "answer_onset_error_ms": 0,
                "latency_error_ms": 0,
            }
            for condition in ("quiet", "echo", "overlap")
            for _ in range(4)
        ]
        rows += [
            {"condition": condition, "reason": "answer_not_heard"}
            for condition in ("ask_echo_only", "lamp_echo_only", "lamp_reflection_only")
        ]
        rows.append({"condition": "overlap", "reason": "uncertain_overlap"})
        self.assertEqual(failed_targets(summary(rows)), [])
        rows.append({"condition": "lamp_echo_only", "reason": "measured"})
        rows.append({"condition": "overlap", "reason": "uncertain_overlap"})
        rows[0]["answer_onset_error_ms"] = 200
        self.assertCountEqual(
            failed_targets(summary(rows)),
            [
                "quiet: answer_onset p90 outside 100 ms",
                "overlap: coverage below 80%",
                "lamp_echo_only: false answer",
            ],
        )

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
