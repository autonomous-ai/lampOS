"""Offline controls for the isolated verdict-stage reader."""

import base64
import hashlib
import json
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from verdict_stage import TYPES, extract, play_windows


def declaration(topic):
    return json.dumps(
        {
            "topic": topic,
            "declaration": {"type": TYPES[topic], "kind": "event", "version": 1},
        }
    )


def record(topic, at, seq=4, boot="0000000000000001", request=6, wall=1001, **payload):
    return json.dumps(
        {
            "header": {
                "topic": topic,
                "source": "voice",
                "kind": "event",
                "type": TYPES.get(topic, "lamp_msgs/Speech"),
                "enc": "json",
                "boot": boot,
                "seq": seq,
                "at_us": at,
                "at_unix_ms": wall,
            },
            "payload_b64": base64.b64encode(
                json.dumps({"request": request, **payload}).encode()
            ).decode(),
        }
    )


def turn(at=3100, **header):
    return record("voice/turn", at, verdict="answered", **header)


def source_exchange(**changes):
    props = {
        "words_ms": 2,
        "chat_first_ms": 3,
        "first_answer_audio_ms": 5,
        "calls": [{"name": "private_tool_canary"}],
    }
    props.update(changes)
    return record("voice/exchange", 7000, boot="0000000000000002", **props)


class VerdictTest(unittest.TestCase):
    def setUp(self):
        self.times = "n\tlamp_minus_mac_ns\tstart_ns\tend_ns\n3\t1000000\t999000000\t1001000000\n4\t0\t2000000000\t2001000000"
        self.windows = play_windows(self.times.splitlines())
        self.keys = {"play": 3, "request": 6, "verdict_seq": 4}
        self.row = dict(
            **self.keys,
            session="session1",
            boot="0000000000000001",
            warnings=[],
            marks_us={"endpoint": 1000, "answer_packet": 6100},
            route_offsets_ms={
                "words_ms": 2,
                "cue_ms": None,
                "chat_first_ms": 3,
                "first_answer_audio_ms": 5,
            },
        )
        self.ledger = {
            "segment": "s0",
            "room_export_present": True,
            "replies": [self.row],
        }
        self.phrase = dict(
            **self.keys,
            reason="observed",
            first_output_phrase_us=5000,
            decision_to_phrase_us=4000,
            phrase_to_packet_us=1100,
        )
        self.phrases = {"segment": "s0", "rows": [self.phrase]}

    def read(self, turns=None, exchanges=None):
        return extract(
            [declaration("voice/turn"), *([turn()] if turns is None else turns)],
            self.ledger,
            self.phrases,
            self.windows,
            [
                declaration("voice/exchange"),
                *([source_exchange()] if exchanges is None else exchanges),
            ],
        )["rows"][0]

    def test_native_files_and_private_payload(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name, data in [
                ("turn", declaration("voice/turn") + "\n" + turn()),
                ("plays", self.times),
                ("exchange", declaration("voice/exchange") + "\n" + source_exchange()),
                ("ledger", json.dumps(self.ledger)),
                ("phrase", json.dumps(self.phrases)),
            ]:
                (root / name).write_text(data + "\n")
            raw = subprocess.check_output(
                [
                    sys.executable,
                    "-I",
                    Path(__file__).with_name("verdict_stage.py"),
                    root / "turn",
                    root / "ledger",
                    root / "phrase",
                    "--plays",
                    root / "plays",
                    "--exchange",
                    root / "exchange",
                ]
            )
            self.assertNotIn(b"private_tool_canary", raw)
            self.assertNotIn(b"0000000000000001", raw)
            j = json.loads(raw)
            self.assertEqual(
                j["joined_sha256"],
                hashlib.sha256((root / "ledger").read_bytes()).hexdigest(),
            )
            self.assertEqual(
                j["phrases_sha256"],
                hashlib.sha256((root / "phrase").read_bytes()).hexdigest(),
            )
            r = j["rows"][0]
            self.assertEqual(
                (
                    r["decision_to_verdict_us"],
                    r["verdict_to_phrase_us"],
                    r["phrase_to_packet_us"],
                    r["listed_calls"],
                ),
                (2100, 1900, 1100, 1),
            )
            self.assertEqual(
                r["verdict_to_packet_us"],
                r["verdict_to_phrase_us"] + r["phrase_to_packet_us"],
            )

    def test_typed_publisher_recording(self):
        fixture = Path(__file__).with_name("fixtures") / "verdict-stage"
        turns, exchanges = [
            (fixture / name).read_bytes().splitlines()
            for name in ("voice_turn.jsonl", "voice_exchange.jsonl")
        ]
        turn_header, exchange_header = [
            json.loads(rows[1])["header"] for rows in (turns, exchanges)
        ]
        self.assertNotEqual(turn_header["boot"], exchange_header["boot"])
        self.assertEqual((turn_header["seq"], exchange_header["seq"]), (1, 1))
        self.row.update(boot=turn_header["boot"], verdict_seq=1)
        self.phrase.update(verdict_seq=1)
        start = turn_header["at_unix_ms"] * 1000
        end = exchange_header["at_unix_ms"] * 1000 + 1
        windows = {3: range(start, end)}

        def join(t, e):
            return extract(t, self.ledger, self.phrases, windows, e)["rows"][0]

        row = join(turns, exchanges)
        self.assertEqual(
            (
                row["decision_to_verdict_us"],
                row["verdict_to_phrase_us"],
                row["phrase_to_packet_us"],
                row["listed_calls"],
            ),
            (2100, 1900, 1100, 1),
        )
        for t, e in ((turns[1:], exchanges), (turns, exchanges[1:])):
            with self.assertRaises(ValueError):
                join(t, e)

    def test_archived_ten_play_bus(self):
        path = Path(__file__).with_name("fixtures") / "synthetic-room.zip"
        with zipfile.ZipFile(path) as z:
            ledger = json.loads(z.read("joined.json"))
            phrases = []
            for r in ledger["replies"]:
                p = {k: r[k] for k in self.keys}
                p["reason"] = "missing_keyed_output_phrase"
                phrases.append(p)

            def typed(topic, boot):
                out = [declaration(topic)]
                for line in z.read(
                    "kit/s0/bus/" + topic.replace("/", "_") + ".jsonl"
                ).splitlines():
                    rec = json.loads(line)
                    rec["header"].update(
                        boot=boot,
                        source="voice",
                        kind="event",
                        type=TYPES[topic],
                        enc="json",
                    )
                    out.append(json.dumps(rec))
                return out

            for r in ledger["replies"]:
                r["boot"] = "0000000000000001"
            result = extract(
                typed("voice/turn", "0000000000000001"),
                ledger,
                {"segment": "s0", "rows": phrases},
                play_windows(z.read("kit/plays-s0.tsv").decode().splitlines()),
                typed("voice/exchange", "0000000000000002"),
            )
        self.assertEqual(result["reasons"], {"observed": 10})
        for r in result["rows"]:
            self.assertEqual(
                (
                    r["decision_to_verdict_us"],
                    r["verdict_to_packet_us"],
                    r["listed_calls"],
                ),
                (900000, 0, 0),
            )

    def test_play_window_and_offset(self):
        for wall in (999, 2000):
            self.assertEqual(self.read([turn(wall=wall)])["reason"], "missing_verdict")
            self.assertNotIn(
                "listed_calls", self.read(exchanges=[source_exchange(wall=wall)])
            )
        self.assertEqual(self.read([turn(wall=1000)])["reason"], "observed")

    def test_order(self):
        for at in (0, 999, 6101):
            self.assertEqual(
                self.read([turn(at)])["reason"], "verdict_outside_decision_to_packet"
            )
        r = self.read([turn(5500)])
        self.assertEqual(r["phrase_to_verdict_us"], 500)
        self.assertNotIn("verdict_to_phrase_us", r)
        self.assertEqual(self.read([turn(5000)])["verdict_to_phrase_us"], 0)
        self.phrase["reason"] = "missing_keyed_output_phrase"
        self.assertEqual(self.read()["phrase_order"], "missing")
        self.assertEqual(self.read()["verdict_to_packet_us"], 3000)

    def test_unique_native_identity(self):
        self.assertEqual(self.read([])["reason"], "missing_verdict")
        with self.assertRaises(ValueError):
            self.read([turn(boot="0000000000000002")])
        self.assertEqual(
            self.read([turn(), turn(boot="0000000000000003")])["reason"],
            "incomplete_native_verdict_window",
        )
        for records in (
            [turn(), turn()],
            [turn(request=7)],
            [record("voice/turn", 3100, verdict="held_back")],
            [record("voice/said", 3100, verdict="answered")],
            [turn(at=True)],
        ):
            with self.assertRaises(ValueError):
                self.read(records)
        for name, val in (
            ("session", None),
            ("warnings", ["conflicting_endpoint"]),
            ("reason", "multiple_verdicts"),
        ):
            original = self.row.get(name)
            self.row[name] = val
            self.assertEqual(self.read()["reason"], "unverified_identity")
            self.row[name] = original

    def test_native_completeness(self):
        for verdict in ("answered", "held_back"):
            self.assertEqual(
                self.read(
                    [
                        turn(),
                        record("voice/turn", 4000, seq=5, request=7, verdict=verdict),
                    ]
                )["reason"],
                "multiple_verdicts_in_native_play",
            )
            self.assertEqual(
                self.read(
                    [
                        turn(),
                        record(
                            "voice/turn",
                            4000,
                            seq=5,
                            request=7,
                            verdict=verdict,
                            wall=2000,
                        ),
                    ]
                )["reason"],
                "observed",
            )
        self.assertEqual(
            self.read([turn(), turn(seq=6, request=7, wall=2000)])["reason"],
            "incomplete_native_verdict_window",
        )
        r = self.read(
            exchanges=[source_exchange(), source_exchange(seq=6, request=7, wall=2000)]
        )
        self.assertEqual(r["call_count_reason"], "incomplete_native_exchange_window")

    def test_envelope_and_duplicate_keys(self):
        for topic, original in (
            ("voice/turn", turn()),
            ("voice/exchange", source_exchange()),
        ):
            for k, value in (
                ("source", "other"),
                ("kind", "latest"),
                ("type", "wrong"),
                ("enc", "bytes"),
                ("boot", "unknown"),
                ("seq", 0),
            ):
                rec = json.loads(original)
                rec["header"][k] = value
                with self.subTest(topic=topic, field=k), self.assertRaises(ValueError):
                    if topic == "voice/turn":
                        self.read([json.dumps(rec)])
                    else:
                        self.read(exchanges=[json.dumps(rec)])
        for k, value in (
            ("version", True),
            ("version", 2),
            ("type", "wrong"),
            ("kind", "latest"),
        ):
            dec = json.loads(declaration("voice/turn"))
            dec["declaration"][k] = value
            with self.assertRaises(ValueError):
                self.read([json.dumps(dec), turn()])
        rec = json.loads(turn())
        rec["payload_b64"] = base64.b64encode(
            b'{"request":0,"request":6,"verdict":"answered"}'
        ).decode()
        for t in (json.dumps(rec), turn().replace('"seq": 4', '"seq": 2,"seq": 4')):
            with self.assertRaises(ValueError):
                self.read([t])
        for bad in ("BAD", "bad name", "x" * 41):
            with self.assertRaises(ValueError):
                self.read(exchanges=[source_exchange(calls=[{"name": bad}])])

    def test_phrase_evidence(self):
        self.phrase["decision_to_phrase_us"] += 1
        with self.assertRaises(ValueError):
            self.read()
        self.phrases["rows"] = []
        with self.assertRaises(ValueError):
            self.read()

    def test_call_count_can_remain_unknown(self):
        self.assertEqual(
            self.read(exchanges=[source_exchange(calls=[])])["listed_calls"], 0
        )
        for es in (
            [],
            [source_exchange(), source_exchange(seq=5)],
            [source_exchange(words_ms=1)],
            [source_exchange(request=7)],
        ):
            r = self.read(exchanges=es)
            self.assertNotIn("listed_calls", r)
            self.assertIn("call_count_reason", r)
            self.assertEqual(r["verdict_to_phrase_us"], 1900)
        for es in (
            [source_exchange(), source_exchange()],
            [source_exchange(calls="bad")],
            [source_exchange(calls=[{"name": ""}])],
            [source_exchange(calls=[{"name": "a"}] * 17)],
        ):
            with self.assertRaises(ValueError):
                self.read(exchanges=es)


if __name__ == "__main__":
    unittest.main()
