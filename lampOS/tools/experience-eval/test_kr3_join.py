"""Ownership and clock-domain regressions for a synthetic played block."""

import copy
import unittest

from kr3_join import export, join

B = "a" * 32
I = "1" * 32
P = {"utterance_id": "u", "scored": True, "expect": "answer", "t0": 10, "t1": 12}
PLAYS = {
    "plays": [P],
    "play_schema": "experience-plays/2",
    "clock_offset_s": 0.125,
    "clock_uncertainty_s": 0.02,
}
RUN = dict(
    PLAYS,
    mode="played",
    scoring_version="experience-score/2",
    measurement={"complete": True},
    journal_capture_complete=True,
    journal_unmatched_lines=0,
    ownership=[{"owner": 0, "request_id": 1, "request_epoch": 0, "status": "owned"}],
    lines=[
        {
            "utterance_id": "u",
            "request_id": 1,
            "request_epoch": 0,
            "request_count": 1,
            "outcome": "answered",
            "direct": True,
            "acoustic": {
                "version": "kr3-acoustic/1",
                "reason": "measured",
                "origin_mac_s": 10,
                "rate": 16000,
                "ask_end": 32000,
                "answer_start": 64000,
            },
        }
    ],
)
HEARD = "request 1 heard 7 words, the last 50 ms after the line ended"
AUDIO = "request 1 first answer audio 1600 ms after the words were heard"
JOURNAL = "\n".join(
    f"{sec:.6f} boot-{B} lamp-voice[10]: lamp-voice second: {event}"
    for sec, event in [
        (11, "request 1: memory scope the room's: counts only"),
        (12.325, "request 1 heard 7 words"),
        (13.925, AUDIO),
        (14.5, "request 1 piece 1 handed to the speaker: 1000 ms of audio"),
    ]
)


def stages():
    rows = []
    for wall_us, event in [
        (12325000, HEARD),
        (13225000, "request 1 chat round 1 first event in 850 ms"),
        (
            13915000,
            "request 1 ElevenLabs piece 1: 40 chars, sent 1000 ms after the words were heard on a new connection; its first audio byte 300 ms after it went",
        ),
        (13925000, AUDIO),
        (
            15000000,
            "request 1 first answer audio 300 ms after the words were heard: its fixed line, private",
        ),
        (16000000, "request 1 heard private words"),
    ]:
        rows.append(
            {
                "_SYSTEMD_UNIT": "lamp-voice.service",
                "_SYSTEMD_INVOCATION_ID": I,
                "_BOOT_ID": B,
                "_PID": "10",
                "__REALTIME_TIMESTAMP": str(wall_us),
                "MESSAGE": "lamp-voice second: " + event,
            }
        )
    return list(export(rows))


class JoinTest(unittest.TestCase):
    def test_adjacent_legs_reconcile_on_the_same_turn(self):
        side = stages()
        self.assertEqual(
            [s["stage"] for s in side], ["heard", "first_event", "tts", "audio"]
        )
        self.assertNotIn("private", str(side))
        (row,) = join(RUN, JOURNAL, PLAYS, side)
        self.assertEqual(row["status"], "joined")
        legs = [
            row[k]
            for k in (
                "ask_end_to_finalize_start_estimate_ms",
                "finalize_elapsed_ms",
                "heard_to_first_event_ms",
                "first_event_to_audio_emit_ms",
                "audio_emit_to_answer_onset_ms",
            )
        ]
        self.assertEqual(legs, [150, 50, 900, 700, 200])
        self.assertEqual(sum(legs), row["acoustic_ms"])
        self.assertEqual(row["tts_send_to_first_byte_ms"], 300)

    def test_optional_round_marker_splits_time_before_first_event(self):
        rows = stages()
        (marker,) = export(
            [
                {
                    "_SYSTEMD_UNIT": "lamp-voice.service",
                    "_SYSTEMD_INVOCATION_ID": I,
                    "_BOOT_ID": B,
                    "_PID": "10",
                    "__REALTIME_TIMESTAMP": "12425000",
                    "MESSAGE": "lamp-voice second: request 1: round 1: task_offered=y make_offered=n forced=none make_ask=n sentences=1 ask_in=none opening=name",
                }
            ]
        )
        (row,) = join(RUN, JOURNAL, PLAYS, [*rows, marker])
        self.assertEqual(
            (row["heard_to_round_marker_ms"], row["round_marker_to_first_event_ms"]),
            (100, 800),
        )

    def test_ambiguous_or_missing_stage_records_do_not_supply_backend_times(self):
        for mutate in (
            lambda s: [],
            lambda s: s + [s[1]],
            lambda s: s[:3],
            lambda s: [dict(s[0], invocation="2" * 32), *s[1:]],
            lambda s: [dict(s[0], wall_us=12325001), *s[1:]],
            lambda s: [s[0], s[2], s[3]],
        ):
            (row,) = join(RUN, JOURNAL, PLAYS, mutate(stages()))
            self.assertEqual(row["acoustic_ms"], 2000)
            self.assertNotIn("first_event_to_audio_emit_ms", row)

    def test_reused_request_different_boot_or_duplicate_start(self):
        for extra in (
            JOURNAL.replace(B, "b" * 32),
            JOURNAL.replace("[10]", "[22]"),
            JOURNAL.splitlines()[0],
        ):
            (row,) = join(RUN, JOURNAL + "\n" + extra, PLAYS, stages())
            self.assertNotIn("acoustic_ms", row)

    def test_play_mismatch_and_missing_line(self):
        with self.assertRaises(ValueError):
            list(join(RUN, JOURNAL, dict(PLAYS, clock_offset_s=0), []))
        (missing,) = join(dict(RUN, lines=[]), JOURNAL, PLAYS, [])
        self.assertEqual(missing["status"], "missing_scored_line")
        duplicate = copy.deepcopy(RUN)
        duplicate["lines"] *= 2
        self.assertTrue(
            all("acoustic_ms" not in r for r in join(duplicate, JOURNAL, PLAYS, []))
        )
