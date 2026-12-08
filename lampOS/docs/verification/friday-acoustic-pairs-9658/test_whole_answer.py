"""Run with the original scorer environment: python -I test_whole_answer.py SCORER_DIR."""

import base64
from datetime import datetime
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest
from zoneinfo import ZoneInfo

sys.path.insert(0, str(Path(__file__).resolve().parent))
from whole_answer import SCORER, audit, check

source = Path(sys.argv.pop(1))
if hashlib.sha256((source / "score.py").read_bytes()).hexdigest() != SCORER:
    raise SystemExit("expected original scorer directory")
sys.path.insert(0, str(source.resolve()))
import score


class WholeAnswerTest(unittest.TestCase):
    def test_entire_reply(self):
        for form, text, result in [
            ("addition", "four", "expected"),
            ("addition", "-4", "unresolved"),
            ("addition", "4/4", "unresolved"),
            ("addition", "Four. Actually five.", "unresolved"),
            ("addition", "40", "contradicted"),
            ("percent", "The answer is twelve.", "expected"),
            ("weight", "16 ounces", "expected"),
            ("weight", "16 pounds", "contradicted"),
            ("weight", "one pound", "unresolved"),
            ("capital", "Canberra?", "unresolved"),
            ("capital", "Canberra. Actually, Sydney.", "unresolved"),
            ("spelling", "N E C E S S A R Y.", "expected"),
            ("spanish", "You say gracias!", "expected"),
            ("greeting", "Morning, maybe.", "unresolved"),
            ("open_request", "Four", "unresolved"),
        ]:
            with self.subTest(form=form, text=text):
                self.assertEqual(check(form, text), result)

    def test_clock(self):
        tz = "Asia/Ho_Chi_Minh"
        stamp = (
            datetime(2026, 12, 11, 6, 35, 10, tzinfo=ZoneInfo(tz)).timestamp() * 1000
        )
        for answer, result in [
            ("6:35", "expected"),
            ("six thirty five am", "expected"),
            ("six thirty five pm", "contradicted"),
            ("6:35 or 6:45", "unresolved"),
            ("6:99", "unresolved"),
        ]:
            self.assertEqual(
                check("time", answer, start_ms=stamp, heard_ms=stamp + 20, zone=tz),
                result,
            )
        self.assertEqual(
            check("time", "6:35", start_ms=stamp, heard_ms=stamp + 50000, zone=tz),
            "unresolved",
        )
        self.assertEqual(
            check("weekday", "Friday", start_ms=stamp, heard_ms=stamp + 20),
            "unresolved",
        )
        self.assertEqual(
            check("weekday", "Friday", start_ms=stamp, heard_ms=stamp - 10, zone=tz),
            "unresolved",
        )
        # Identical local wall minute in the autumn fold, an hour apart.
        london = ZoneInfo("Europe/London")
        a = datetime(2026, 10, 25, 1, 30, 5, tzinfo=london).timestamp() * 1000
        self.assertEqual(
            check("time", "1:30", start_ms=a, heard_ms=a + 3600000, zone=london.key),
            "unresolved",
        )

    def test_native_identity_and_completion(self):
        with tempfile.TemporaryDirectory() as temp:
            kit = Path(temp)
            bus = kit / "s0/bus"
            bus.mkdir(parents=True)
            script = "Hi Lamp, what day is it?"
            (kit / "live-playlist.tsv").write_text("n\tid\tlabel\n1\t0001\tcall\n")
            (kit / "scripts.tsv").write_text(
                f"n\tid\tlabel\tcohort\ttext\n1\t0001\tcall\tquestion\t{script}\n"
            )
            (kit / "plays-s0.tsv").write_text(
                "n\tid\tlamp_minus_mac_ns\tstart_ns\tend_ns\tended\tstate_at_start\n1\t0001\t0\t1796945432764687000\t1796945434305937000\twhole\tresting\n"
            )

            def records(topic, payloads, restart=False):
                rows = []
                for i, payload in enumerate(payloads, 1):
                    header = dict(
                        topic="voice/" + topic,
                        boot=topic + ("2" if restart and i > 1 else ""),
                        seq=i,
                        at_us=35735937 + i,
                        at_unix_ms=1796945435735,
                    )
                    rows.append(
                        json.dumps(
                            dict(
                                header=header,
                                payload_b64=base64.b64encode(
                                    json.dumps(dict(request=1, **payload)).encode()
                                ).decode(),
                            )
                        )
                    )
                (bus / f"voice_{topic}.jsonl").write_text("\n".join(rows) + "\n")

            records("turn", [dict(verdict="answered")])
            records("heard", [dict(text=script, finished=True)])
            records(
                "playout",
                [
                    dict(
                        turn=1, session_id="fixture", start_us=35735937, end_us=36735937
                    )
                ],
            )
            records(
                "timing",
                [
                    dict(
                        turn=1,
                        session_id="fixture",
                        event="scheduled",
                        first_audio_us=35735937,
                    )
                ],
            )
            records("exchange", [dict(first_answer_audio_ms=900)])
            pieces = [
                dict(text="Fri", finished=False),
                dict(text="day.", finished=True),
            ]
            records("said", pieces)
            row = dict(
                play=1,
                clip="0001",
                boot="turn",
                verdict_seq=1,
                request=1,
                session="fixture",
                cohort="question",
                receipt="complete_question",
                reason="measured",
                direct=True,
                room_first_answer_us=35804997,
            )
            room = dict(
                played=1, unplayed=0, scorer="5657c4f81", segment="s0", answered=[row]
            )

            def report():
                return audit(score, kit, json.dumps(room).encode(), "Asia/Ho_Chi_Minh")

            result = report()
            self.assertEqual(result["counts"], {"expected": 1})
            self.assertEqual(result["rows"][0]["boot"], "turn")
            self.assertEqual(
                result["room_sha256"],
                hashlib.sha256(json.dumps(room).encode()).hexdigest(),
            )
            for attr, other in [
                ("boot", "other"),
                ("session", "other"),
                ("verdict_seq", 2),
                ("request", 2),
                ("clip", "0002"),
            ]:
                with self.subTest(attr=attr):
                    before = row[attr]
                    row[attr] = other
                    with self.assertRaises(ValueError):
                        report()
                    row[attr] = before
            records("said", pieces, restart=True)
            with self.assertRaises(ValueError):
                report()
            for endings in [(True, True), (False, False), (1, True)]:
                records(
                    "said",
                    [
                        dict(text=p["text"], finished=e)
                        for p, e in zip(pieces, endings, strict=True)
                    ],
                )
                with self.assertRaises(ValueError):
                    report()
            row["direct"] = False
            self.assertEqual(report()["rows"], [])


if __name__ == "__main__":
    unittest.main()
