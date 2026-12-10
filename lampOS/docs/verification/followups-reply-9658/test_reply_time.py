"""reply_time reads every play of one recording, each from its own window."""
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

    def test_two_voice_runs_that_both_number_request_1_are_each_timed(self):
        with tempfile.TemporaryDirectory() as tmp:
            kit = Path(tmp) / "kit"
            (kit / "s0/bus").mkdir(parents=True)
            later = 120_000_000  # the second run's records, 120 s on, under new boots
            records(kit, "voice/turn", [(MONO + 4_400_000, dict(request=1, verdict="answered"))])
            records(kit, "voice/playout", [play(1, 1, 5_200_000, 0.2)])
            records(kit, "voice/timing", [])
            for topic, extra in (("voice/turn", [(MONO + later + 4_400_000, dict(request=1, verdict="answered"))]),
                                 ("voice/playout", [play(1, 1, later + 5_700_000, 0.2)])):
                old = BOOT[topic]
                BOOT[topic] = "12" * 8
                try:
                    path = kit / "s0/bus" / (topic.replace("/", "_") + ".jsonl")
                    keep = path.read_text()
                    records(kit, topic, extra)
                    fresh = path.read_text().splitlines(keepends=True)[1:]  # without its declaration
                    path.write_text(keep + "".join(fresh))
                finally:
                    BOOT[topic] = old
            start = WALL / 1000
            got = r.read(kit / "s0", [HEAD + "\n",
                                      f"1\tA0\t2650\t{start:.3f}\t{start + 4:.3f}\tmatch\n",
                                      f"2\tA0\t2650\t{start + 120:.3f}\t{start + 124:.3f}\tmatch\n"])
        self.assertEqual([row.get("last_voiced_to_answer_start_ms") for row in got["rows"]], [2550, 3050])
        self.assertNotIn("repeated_verdict_request", got["bases"])
        self.assertEqual(got["last_voiced_to_answer_start"]["timed"], 2)

    def test_a_play_with_two_windows_or_a_folder_without_bus_is_refused(self):
        with self.assertRaises(ValueError):
            r.plays_of([HEAD + "\n", "1\tq\t1\t10.0\t14.0\tmatch\n", "1\tq\t1\t20.0\t24.0\tmatch\n"])
        with tempfile.TemporaryDirectory() as tmp, self.assertRaises(ValueError):
            r.read(Path(tmp), [HEAD + "\n"])


if __name__ == "__main__":
    unittest.main()
