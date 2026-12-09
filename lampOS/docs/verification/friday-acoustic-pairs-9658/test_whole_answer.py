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
from whole_answer import SCORER, audit, check, strict_json

source = Path(sys.argv.pop(1))
if hashlib.sha256((source / "score.py").read_bytes()).hexdigest() != SCORER:
    raise SystemExit("expected original scorer directory")
sys.path.insert(0, str(source.resolve()))
import score


class WholeAnswerTest(unittest.TestCase):
    def test_native_extension_json_numbers(self):
        for token in ("NaN", "Infinity", "-Infinity", "1e999", "-1e999"):
            with self.subTest(token=token), self.assertRaises(ValueError):
                strict_json('{"header":{"extra":[' + token + "]}}")
        self.assertEqual(
            strict_json('{"extension": [1.25, -7e2, "NaN", null]}'),
            {"extension": [1.25, -700.0, "NaN", None]},
        )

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

            types = {
                "said": "Speech",
                "heard": "Speech",
                "turn": "VoiceTurn",
                "exchange": "VoiceExchange",
                "playout": "VoicePlayout",
                "timing": "VoiceTiming",
            }
            boots = {name: f"{i:016x}" for i, name in enumerate(types, 1)}

            def records(topic, payloads, restart=False):
                full = "voice/" + topic
                decl = {
                    "type": "lamp_msgs/" + types[topic],
                    "kind": "latest" if topic == "timing" else "event",
                    "version": 1,
                }
                if topic in ("timing", "playout"):
                    period, lifespan = (100, 500) if topic == "timing" else (20, 200)
                    decl.update(period_ms=period, lifespan_ms=lifespan)
                rows = [json.dumps(dict(topic=full, declaration=decl))]
                for i, payload in enumerate(payloads, 1):
                    header = dict(
                        topic=full,
                        type=decl["type"],
                        kind=decl["kind"],
                        source="voice",
                        enc="json",
                        boot="0123456789abcdef" if restart and i > 1 else boots[topic],
                        seq=i,
                        at_us=35735937 + i,
                        at_unix_ms=1796945435735,
                    )
                    body = dict(request=1, **payload)
                    if topic in ("timing", "playout"):
                        body["stamp"] = {
                            "at_us": 35735936,
                            "sequence": i,
                            "clock_id": "fixture-clock",
                        }
                    if topic == "timing":
                        body.update(state="thinking", accepting_input=False)
                    if topic == "playout":
                        body["level"] = 0.5
                    rows.append(
                        json.dumps(
                            dict(
                                header=header,
                                payload_b64=base64.b64encode(
                                    json.dumps(body).encode()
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
                        turn=1, session_id="fixture", start_us=35735937, end_us=35885937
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
                boot=boots["turn"],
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
            self.assertEqual(result["rows"][0]["boot"], boots["turn"])
            self.assertEqual(
                result["room_sha256"],
                hashlib.sha256(json.dumps(room).encode()).hexdigest(),
            )
            # Real producers repeat Finished at rest after the recording window closes.
            timing = bus / "voice_timing.jsonl"
            original_timing = timing.read_bytes()
            native_t = list(map(json.loads, original_timing.splitlines()))
            template = native_t[-1]["header"]

            def finish(seq, offset, **changes):
                header = dict(
                    template,
                    seq=seq,
                    at_us=61_000_000 + offset,
                    at_unix_ms=1796945459200 + offset // 1000,
                )
                body = dict(
                    request=1,
                    turn=1,
                    session_id="fixture",
                    event="finished",
                    state="resting",
                    accepting_input=True,
                    stamp=dict(
                        at_us=header["at_us"], sequence=seq, clock_id="fixture-clock"
                    ),
                )
                body.update(changes)
                return dict(
                    header=header,
                    payload_b64=base64.b64encode(json.dumps(body).encode()).decode(),
                )

            # End +25s is .305937; last source echo at .400 is outside.
            first = finish(2, 0)
            second = finish(3, 100_000)
            for last, accepted in (
                (finish(4, 200_000), True),
                (finish(5, 200_000), False),
                (finish(4, 800_000), False),
                (finish(4, 200_000, session_id="other"), False),
                (finish(4, 200_000, event="interrupted", state="listening"), False),
            ):
                timing.write_text(
                    "".join(
                        json.dumps(x) + "\n" for x in [*native_t, first, second, last]
                    )
                )
                if accepted:
                    self.assertEqual(report()["counts"], {"expected": 1})
                else:
                    with self.assertRaises(ValueError):
                        report()
            timing.write_bytes(original_timing)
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
            # Every supporting topic must come from its declared, typed native publisher.
            for topic in types:
                path = bus / f"voice_{topic}.jsonl"
                original = path.read_bytes()
                native = [json.loads(x) for x in original.splitlines()]

                def put(data):
                    path.write_text("".join(json.dumps(rec) + "\n" for rec in data))

                for field, value in (
                    ("source", "ears"),
                    ("kind", "unknown"),
                    ("type", "lamp_msgs/Audio"),
                    ("enc", "raw"),
                    ("seq", True),
                    ("at_us", True),
                ):
                    with self.subTest(topic=topic, field=field):
                        h = dict(native[1]["header"], **{field: value})
                        put([native[0], dict(native[1], header=h), *native[2:]])
                        with self.assertRaises(ValueError):
                            report()
                for invalid in (
                    native[1:],
                    [
                        dict(
                            native[0],
                            declaration=dict(native[0]["declaration"], version=True),
                        ),
                        *native[1:],
                    ],
                    [*native, native[-1]],
                ):
                    put(invalid)
                    with self.assertRaises(ValueError):
                        report()
                payload = json.loads(base64.b64decode(native[1]["payload_b64"]))
                for raw in (
                    json.dumps(dict(payload, request=True)),
                    '{"request":1,"request":1,' + json.dumps(payload)[1:],
                ):
                    put(
                        [
                            native[0],
                            dict(
                                native[1],
                                payload_b64=base64.b64encode(raw.encode()).decode(),
                            ),
                            *native[2:],
                        ]
                    )
                    with self.assertRaises(ValueError):
                        report()
                path.write_bytes(original)
            path = bus / "voice_said.jsonl"
            original = path.read_bytes()
            records_inside = [json.loads(x) for x in original.splitlines()]
            last = records_inside[-1]
            extra = dict(
                last,
                header=dict(
                    last["header"], seq=3, at_us=65_000_000, at_unix_ms=1796945465735
                ),
            )
            path.write_text(
                "".join(json.dumps(v) + "\n" for v in [*records_inside, extra])
            )
            with self.assertRaises(ValueError):
                report()
            path.write_bytes(original)
            for k in ("play", "request", "verdict_seq", "room_first_answer_us"):
                old = row[k]
                row[k] = True
                with self.assertRaises(ValueError):
                    report()
                row[k] = old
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
            records("said", pieces)
            row["direct"] = False
            self.assertEqual(report()["rows"], [])


if __name__ == "__main__":
    unittest.main()
