"""reply_time reads every play of one recording, each from its own window."""
import json
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent / "friday-acoustic-pairs-9658"))
import reply_time as r  # noqa: E402
from test_event_playout import BOOT, MONO, WALL, play, records  # noqa: E402

BOOT["voice/exchange"] = "de" * 8
HEAD = "n\tid\tlast_word_ms\tplay_start_lamp\tplay_end_lamp\tflag"


class ReplyTime(unittest.TestCase):
    def test_each_play_is_timed_from_its_last_voiced_frame_and_a_silent_one_is_not(self):
        with tempfile.TemporaryDirectory() as tmp:
            kit = Path(tmp) / "kit"
            (kit / "s0/bus").mkdir(parents=True)
            records(kit, "voice/turn", [(MONO + 4_400_000, dict(request=1, verdict="answered")),
                                        (MONO + 64_400_000, dict(request=2, verdict="answered"))])
            records(kit, "voice/exchange", [(MONO + 4_500_000, dict(request=1, first_answer_audio_ms=1400, cue_ms=None)),
                                            (MONO + 64_500_000, dict(request=2, first_answer_audio_ms=1400, cue_ms=None))])
            records(kit, "voice/playout", [play(1, 1, 5_200_000, 0.2), play(2, 2, 65_700_000, 0.2)])
            records(kit, "voice/timing", [])
            start = WALL / 1000
            lines = [HEAD + "\n",
                     f"1\tq1\t2650\t{start:.3f}\t{start + 4:.3f}\tmatch\n",
                     f"2\tq1\t3000\t{start + 60:.3f}\t{start + 64:.3f}\tmatch\n",
                     f"3\tq2\t3000\t{start + 120:.3f}\t{start + 124:.3f}\tmissing\n"]
            got = r.read(kit / "s0", lines)
        self.assertEqual(got["plays"], 3)
        timed = [row.get("last_voiced_to_answer_start_ms") for row in got["rows"]]
        # 1.2 s after the play's end plus 1.35 s of tail; 1.7 s plus 1.0 s; none.
        self.assertEqual(timed, [2550, 2700, None])
        self.assertEqual(got["bases"]["no_answer"], 1)
        self.assertEqual(got["last_voiced_to_answer_start"]["timed"], 2)
        self.assertFalse(got["at_least_30"])

    def test_without_exchange_the_first_reply_sound_is_timed_and_labelled(self):
        with tempfile.TemporaryDirectory() as tmp:
            kit = Path(tmp) / "kit"
            (kit / "s0/bus").mkdir(parents=True)
            records(kit, "voice/turn", [(MONO + 4_400_000, dict(request=1, verdict="answered"))])
            records(kit, "voice/playout", [play(1, 1, 5_200_000, 0.2)])
            records(kit, "voice/timing", [])
            start = WALL / 1000
            got = r.read(kit / "s0", [HEAD + "\n", f"1\tq1\t2650\t{start:.3f}\t{start + 4:.3f}\tmatch\n"])
        self.assertEqual([row.get("last_voiced_to_answer_start_ms") for row in got["rows"]], [2550])
        # The decision 0.4 s after the play's end, plus the 1.35 s tail.
        self.assertEqual(got["rows"][0]["last_voiced_to_verdict_ms"], 1750)
        self.assertEqual(got["stages_on_timed"]["last voiced -> turn decision"]["timed"], 1)
        self.assertIn("cue included", got["measure"])

    def test_late_answer_topics_stay_in_their_run_and_a_restart_starts_a_new_one(self):
        """Reviewer 1's HOLD (c7573952981): voice/turn and voice/playout first
        publish at a first answer, long after voice/timing's heartbeat; only
        a new voice/timing boot is a restart."""
        def add(kit, topic, boot, payloads):
            path = kit / "s0/bus" / (topic.replace("/", "_") + ".jsonl")
            keep = path.read_text() if path.exists() else ""
            old = BOOT[topic]
            BOOT[topic] = boot
            try:
                records(kit, topic, payloads)
            finally:
                BOOT[topic] = old
            fresh = path.read_text().splitlines(keepends=True)
            path.write_text(keep + "".join(fresh[1:] if keep else fresh))

        beat = lambda t: (t, dict(request=0, event="state", state="listening", accepting_input=True))
        with tempfile.TemporaryDirectory() as tmp:
            kit = Path(tmp) / "kit"
            (kit / "s0/bus").mkdir(parents=True)
            # Run 1: heartbeats from the voice's start, a line held back at
            # 5 s (voice/turn's first record), and its first playout only at
            # 65 s (play 1, request 2), the second at 125 s (play 2, request 3).
            add(kit, "voice/timing", "cd" * 8, [beat(MONO), beat(MONO + 60_000_000)])
            add(kit, "voice/turn", "ab" * 8, [(MONO + 5_000_000, dict(request=1, verdict="held_back")),
                                              (MONO + 64_400_000, dict(request=2, verdict="answered")),
                                              (MONO + 124_400_000, dict(request=3, verdict="answered"))])
            add(kit, "voice/playout", "ef" * 8, [play(1, 2, 65_200_000, 0.2), play(2, 3, 125_200_000, 0.2)])
            # Run 2, after a restart at 180 s: new boots, request 1 again (play 3).
            add(kit, "voice/timing", "34" * 8, [beat(MONO + 180_000_000)])
            add(kit, "voice/turn", "12" * 8, [(MONO + 244_400_000, dict(request=1, verdict="answered"))])
            add(kit, "voice/playout", "56" * 8, [play(1, 1, 245_700_000, 0.2)])
            start = WALL / 1000
            got = r.read(kit / "s0", [HEAD + "\n",
                                      f"1\tA0\t2650\t{start + 60:.3f}\t{start + 64:.3f}\tmatch\n",
                                      f"2\tA1\t2650\t{start + 120:.3f}\t{start + 124:.3f}\tmatch\n",
                                      f"3\tA0\t2650\t{start + 240:.3f}\t{start + 244:.3f}\tmatch\n"])
        self.assertEqual([row.get("last_voiced_to_answer_start_ms") for row in got["rows"]], [2550, 2550, 3050])
        self.assertNotIn("repeated_verdict_request", got["bases"])

    def test_with_stages_the_answer_is_timed_after_its_cue_and_cued_plays_stay_in(self):
        """The first builder's 14:35: the answer's first sound, a wait sound skipped."""
        with tempfile.TemporaryDirectory() as tmp:
            kit = Path(tmp) / "kit"
            (kit / "s0/bus").mkdir(parents=True)
            records(kit, "voice/turn", [(MONO + 4_400_000, dict(request=1, verdict="answered")),
                                        (MONO + 64_400_000, dict(request=2, verdict="answered")),
                                        (MONO + 124_400_000, dict(request=3, verdict="answered"))])
            # Play 1: a wait sound at 5.0 s, the answer 600 ms later. Play 2: no cue. Play 3: no stage.
            records(kit, "voice/playout", [play(1, 1, 5_000_000, 0.3), play(2, 1, 5_600_000, 0.2),
                                           play(3, 2, 65_200_000, 0.2), play(4, 3, 125_200_000, 0.2)])
            records(kit, "voice/timing", [])
            start = WALL / 1000
            lines = [HEAD + "\n"] + [f"{n}\tq{n}\t2650\t{start + 60 * (n - 1):.3f}\t{start + 60 * (n - 1) + 4:.3f}\tmatch\n"
                                     for n in (1, 2, 3)]
            stages = r.stage_rows([
                json.dumps({"counts": {}}),
                json.dumps({"a": dict(turn=1, decided_at_us=MONO + 4_400_000, cue_ms=200, first_answer_audio_ms=800)}),
                json.dumps({"a": dict(turn=2, decided_at_us=MONO + 64_400_000, cue_ms=None, first_answer_audio_ms=1400)}),
                json.dumps({"b": dict(request=1, connection="reused")}),
            ])
            got = r.read(kit / "s0", lines, stages)
        rows = {row["play"]: row for row in got["rows"]}
        self.assertEqual((rows[1]["basis"], rows[1]["cued"]), ("cue_separated", True))
        self.assertEqual(rows[1]["last_voiced_to_answer_start_ms"] - rows[1]["last_voiced_to_first_sound_ms"], 600)
        self.assertEqual(rows[2]["last_voiced_to_answer_start_ms"], rows[2]["last_voiced_to_first_sound_ms"])
        self.assertEqual(rows[3]["basis"], "no_answer_stages")
        self.assertNotIn("last_voiced_to_answer_start_ms", rows[3])
        self.assertIsNotNone(rows[3]["last_voiced_to_first_sound_ms"])
        self.assertEqual((got["last_voiced_to_answer_start"]["timed"], got["last_voiced_to_first_sound"]["timed"], got["cued"]),
                         (2, 3, 1))
        self.assertIn("a wait sound skipped", got["measure"])

    def test_a_play_with_two_windows_or_a_folder_without_bus_is_refused(self):
        with self.assertRaises(ValueError):
            r.plays_of([HEAD + "\n", "1\tq\t1\t10.0\t14.0\tmatch\n", "1\tq\t1\t20.0\t24.0\tmatch\n"])
        with tempfile.TemporaryDirectory() as tmp, self.assertRaises(ValueError):
            r.read(Path(tmp), [HEAD + "\n"])


if __name__ == "__main__":
    unittest.main()
