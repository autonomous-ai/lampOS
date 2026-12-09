import base64
import copy
import json
import tempfile
import unittest
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from event_playout import read_plays, read_references, report
from whole_answer import TOPICS, CADENCE

BOOT = {"voice/turn": "ab" * 8, "voice/timing": "cd" * 8, "voice/playout": "ef" * 8}
WALL = 1_800_000_000_000
MONO = 30_000_000


def records(kit, topic, payloads):
    kind, mode = TOPICS[topic]
    declaration = dict(type=kind, kind=mode, version=1, **CADENCE.get(topic, {}))
    result = [dict(topic=topic, declaration=declaration)]
    for seq, (t, body) in enumerate(payloads, 1):
        head = dict(
            boot=BOOT[topic],
            topic=topic,
            source="voice",
            enc="json",
            kind=mode,
            type=kind,
            at_us=t,
            at_unix_ms=WALL + (t - MONO) // 1000,
            seq=seq,
        )
        if topic != "voice/turn":
            body = dict(
                stamp=dict(at_us=t, clock_id="clock", sequence=seq),
                session_id="session",
                turn=body["request"],
                **body,
            )
        result.append(
            dict(
                header=head,
                payload_b64=base64.b64encode(json.dumps(body).encode()).decode(),
            )
        )
    path = kit / "s0/bus" / (topic.replace("/", "_") + ".jsonl")
    path.write_text("\n".join(map(json.dumps, result)) + "\n")
    return path


def play(n, req, stamp, level):
    return (
        MONO + stamp - 40000,
        dict(
            request=req, start_us=MONO + stamp, end_us=MONO + stamp + 20000, level=level
        ),
    )


def verdict(n, req=7):
    return dict(
        play=1,
        request=req,
        boot=BOOT["voice/turn"],
        verdict_seq=n,
        session="session",
        receipt="complete_question",
        qualified=True,
        cue_status="reported_absent",
        route_offsets_ms={"cue_ms": None, "first_answer_audio_ms": 800},
        marks_us=dict(
            answer_packet=MONO + 2800000,
            speaker_write=MONO + 2810000,
            last_input=MONO + 1400000,
            heard=MONO + 3300000,
        ),
    )


class EventTimes(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.kit = Path(temp.name)
        (self.kit / "s0/bus").mkdir(parents=True)
        self.offset = 123_456_789
        origin = WALL * 1_000_000 - self.offset
        (self.kit / "plays-s0.tsv").write_text(
            "n\tid\tstart_ns\tend_ns\tlamp_minus_mac_ns\tended\n"
            + f"1\t0001\t{origin}\t{origin + 2000000000}\t{self.offset}\twhole\n"
        )
        records(
            self.kit,
            "voice/turn",
            [(MONO + 2200000, dict(request=7, verdict="answered"))],
        )
        records(self.kit, "voice/timing", [])
        self.chunks = [play(1, 7, 3000000, 0), play(2, 7, 3020000, 0.4)]
        self.path = records(self.kit, "voice/playout", self.chunks)
        self.ledger = dict(segment="s0", room_export_present=True, replies=[verdict(1)])

    def run_report(self):
        return report(self.kit, self.ledger)

    def row(self):
        return self.run_report()["rows"][0]

    def test_signed_offset_positive_interval_and_room_check(self):
        row = self.row()
        self.assertEqual(
            (row["basis"], row["answer_start_ms"], row["answer_end_ms"]),
            ("cue_free", 1020, 1040),
        )
        self.assertEqual(
            (row["room_total_ms"], row["event_minus_room_total_ms"]), (1900, -880)
        )
        self.assertEqual(
            (row["play_end_to_room_input_ms"], row["output_start_minus_heard_ms"]),
            (-600, -280),
        )
        self.assertEqual(row["trace_speaker_write_ms"], 810)
        self.assertEqual(
            self.run_report()["all_replies"]["answer_start_ms"]["timed"], 1
        )
        # Preserve a negative elapsed interval when the reply overlaps the file.
        records(self.kit, "voice/playout", [play(1, 7, 1500000, 0.3)])
        self.assertEqual(self.row()["answer_start_ms"], -500)

    def test_separate_wait_cue_and_ambiguous_case(self):
        self.ledger["replies"][0].update(
            cue_status="present",
            route_offsets_ms={"cue_ms": 200, "first_answer_audio_ms": 800},
        )
        records(
            self.kit,
            "voice/playout",
            [play(1, 7, 3000000, 0.3), play(2, 7, 3600000, 0.2)],
        )
        row = self.row()
        self.assertEqual(
            (row["any_output_start_ms"], row["answer_start_ms"], row["basis"]),
            (1000, 1600, "cue_separated"),
        )
        records(
            self.kit,
            "voice/playout",
            [play(1, 7, 3000000, 0.5), play(2, 7, 3020000, 0.2)],
        )
        self.assertEqual(self.row()["basis"], "unresolved_cue")
        self.assertNotIn("answer_start_ms", self.row())

    def test_keep_all_answered_even_with_held_or_missing_playout(self):
        records(
            self.kit,
            "voice/turn",
            [
                (MONO + 2100000, dict(request=6, verdict="held_back")),
                (MONO + 2200000, dict(request=7, verdict="answered")),
                (MONO + 2300000, dict(request=8, verdict="answered")),
            ],
        )
        self.ledger["replies"] = [verdict(2), verdict(3, 8)]
        rows = self.run_report()["rows"]
        self.assertEqual(
            [r["basis"] for r in rows], ["cue_free", "missing_request_playout"]
        )
        self.assertIn("trace_answer_packet_ms", rows[1])
        self.ledger["replies"].pop()
        with self.assertRaises(ValueError):
            self.run_report()

    def test_session_gap_interruption_and_zero_level(self):
        self.ledger["replies"][0]["session"] = "different"
        self.assertEqual(self.row()["basis"], "playout_identity_mismatch")
        self.ledger["replies"][0]["session"] = "session"
        lines = list(map(json.loads, self.path.read_text().splitlines()))
        lines[-1]["header"]["seq"] += 1
        self.path.write_text("\n".join(map(json.dumps, lines)))
        self.assertEqual(self.row()["basis"], "native_sequence_gap")
        records(self.kit, "voice/playout", [play(1, 7, 3020000, 0)])
        self.assertEqual(self.row()["basis"], "no_positive_level")
        records(self.kit, "voice/playout", self.chunks)
        records(
            self.kit,
            "voice/timing",
            [
                (
                    MONO + 3010000,
                    dict(
                        request=7,
                        event="cancelled",
                        state="resting",
                        accepting_input=True,
                    ),
                )
            ],
        )
        self.assertEqual(self.row()["basis"], "cancelled_before_confirmed_interval")

    def test_repeated_endpoint_reference_and_clock_guards(self):
        p = self.kit / "refs.tsv"
        header = "n\tid\tlast_word_ms\tplay_start_lamp\tplay_end_lamp\n"
        line = "1\t0001\t1500\t1800000000\t1800000002\n"
        p.write_text("# fixture\n" + header + line + line)
        row = report(self.kit, self.ledger, p)["rows"][0]
        self.assertEqual(
            (row["file_end_minus_reference_ms"], row["reference_to_answer_start_ms"]),
            (500, 1520),
        )
        for other in (
            line.replace("1500", "1600"),
            line.replace("00000002", "00000003"),
        ):
            p.write_text(header + line + other)
            with self.assertRaises(ValueError):
                read_references(p, read_plays(self.kit / "plays-s0.tsv"))

    def test_publisher_identity_and_source_are_required(self):
        lines = list(map(json.loads, self.path.read_text().splitlines()))
        for key, value in (("source", "other"), ("seq", True), ("boot", "untyped")):
            altered = copy.deepcopy(lines)
            altered[-1]["header"][key] = value
            self.path.write_text("\n".join(map(json.dumps, altered)))
            with self.assertRaises(ValueError):
                self.run_report()
        self.path.write_text("\n".join(map(json.dumps, lines[1:])))
        with self.assertRaises(ValueError):
            self.run_report()


if __name__ == "__main__":
    unittest.main()
