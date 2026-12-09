"""Native bus and mic controls for the independent empty-room reader."""

import base64
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import retained_word as w
from test_event_playout import BOOT, WALL, MONO, records, play


class Probe:
    def locate(self, pcm, packet, expected):
        assert expected == ["friday"] and len(pcm) > 30000
        return "aligned", packet + 1120


class RetainedWord(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.kit = Path(self.temp.name)
        folder = self.kit / "s0"
        (folder / "bus").mkdir(parents=True)
        (folder / "audio1").mkdir()
        self.mic = folder / "audio1/mic1_audio.jsonl"
        BOOT.update({"voice/said": "dd" * 8, "voice/exchange": "de" * 8})
        refrows = w.pinned_table(w.HERE / "c-last-word-ms-400.tsv", w.REFERENCE_SHA)
        self.ledger = self.kit / "plays-s0.tsv"
        lines = ["n\tid\tstart_ns\tend_ns\tlamp_minus_mac_ns\tended"]
        for n, r in enumerate(refrows[:80], 1):
            mac = WALL * 1_000_000 + (n - 1) * 32_000_000_000 - 180_000_000
            lines.append(
                f"{n}\t{r['id']}\t{mac}\t{mac + 16_000_000_000}\t180000000\twhole"
            )
        self.ledger.write_text("\n".join(lines) + "\n")
        # All native topics have different publisher boots. The selected question
        # is play 2; native microphones and playout share a host clock.
        self.pos = 32_000_000 + 5_000_000
        self.epoch = MONO + self.pos
        records(
            self.kit,
            "voice/turn",
            [(self.epoch - 400000, dict(request=7, verdict="answered"))],
        )
        records(self.kit, "voice/timing", [])
        records(self.kit, "voice/playout", [play(1, 7, self.pos, 0.5)])
        records(
            self.kit,
            "voice/exchange",
            [
                (
                    self.epoch + 300000,
                    dict(request=7, first_answer_audio_ms=1000, cue_ms=None),
                )
            ],
        )
        self.sayfile = records(
            self.kit,
            "voice/said",
            [(self.epoch + 230000, dict(request=7, text="Friday.", finished=True))],
        )
        self.frames = []
        for i in range(105):
            at = self.epoch - 500000 + 20000 * i
            head = dict(
                boot="01" * 8,
                seq=i + 1,
                topic=w.MIC,
                source="ears",
                kind="event",
                enc="json+pcm",
                type="lamp_msgs/Audio",
                at_us=at,
                at_unix_ms=WALL + (at - MONO) // 1000,
                clock="clock",
            )
            inf = dict(sequence=i, sample_rate=16000, channels=1, sample_format="S16LE")
            self.frames.append((head, inf))
        self.write_mic()

    def write_mic(self):
        rows = [dict(topic=w.MIC, declaration=w.DECL)]
        for h, b in self.frames:
            rows.append(
                dict(
                    header=h,
                    payload_b64=base64.b64encode(
                        json.dumps(b).encode() + b"\n" + bytes(640)
                    ).decode(),
                )
            )
        self.mic.write_text("\n".join(map(json.dumps, rows)) + "\n")

    def report(self):
        return w.report(self.kit, "s0", Probe())

    def test_native_clock_and_denominator(self):
        r = self.report()
        self.assertEqual(
            (
                r["played"],
                r["eligible"],
                r["answered_verdicts"],
                r["aligned"],
                len(r["rows"]),
            ),
            (80, 35, 1, 1, 80),
        )
        row = r["rows"][1]
        self.assertEqual(
            (row["mic_word_us"], row["playout_us"], row["last_frame_to_mic_word_us"]),
            (self.epoch + 70000, self.epoch, 2420000),
        )
        self.assertNotIn("Friday", json.dumps(r))

    def test_gap_boot_clock(self):
        for scope in ("block", "header", "boot", "clock", "drift"):
            h, b = self.frames[10]
            h0, b0 = h.copy(), b.copy()
            if scope == "block":
                b["sequence"] += 1
            elif scope == "header":
                h["seq"] += 1
            elif scope == "boot":
                h["boot"] = "03" * 8
            elif scope == "clock":
                h["clock"] = "other"
            else:
                h["at_us"] += 9000
            self.write_mic()
            self.assertIn(self.report()["rows"][1]["reason"], (7, 8))
            h.clear()
            h.update(h0)
            b.clear()
            b.update(b0)

    def test_output_lifetime(self):
        class TooLate:
            def locate(self, pcm, packet, expected):
                return "aligned", packet + 8000

        self.assertEqual(w.report(self.kit, "s0", TooLate())["rows"][1]["reason"], 12)
        records(
            self.kit,
            "voice/turn",
            [(self.epoch + 100000, dict(request=7, verdict="answered"))],
        )
        self.assertEqual(self.report()["rows"][1]["reason"], 4)

    def test_mic_schema(self):
        for key, val in [
            ("source", "voice"),
            ("type", "wrong"),
            ("kind", "latest"),
            ("seq", True),
        ]:
            h, _ = self.frames[10]
            original = h[key]
            h[key] = val
            self.write_mic()
            with self.assertRaises(ValueError):
                self.report()
            h[key] = original

    def test_contradictory_audio(self):
        for text, finished in [("", True), ("123 apples", True), ("Friday", False)]:
            records(
                self.kit,
                "voice/said",
                [(self.epoch + 230000, dict(request=7, text=text, finished=finished))],
            )
            self.assertEqual(self.report()["rows"][1]["reason"], 5)
        records(
            self.kit,
            "voice/said",
            [
                (self.epoch + 230000, dict(request=7, text="Friday.", finished=True)),
                (self.epoch + 240000, dict(request=8, text="Friday.", finished=True)),
            ],
        )
        self.assertEqual(self.report()["rows"][1]["reason"], 6)

    def test_absent_window_and_changed_mapping(self):
        self.frames = []
        self.write_mic()
        self.assertEqual(self.report()["rows"][1]["reason"], 9)
        self.ledger.write_text(self.ledger.read_text().replace("0410", "7777"))
        with self.assertRaises(ValueError):
            self.report()
