"""The dry run puts each frozen attempt on its clip's play in one pulled recording."""
import sys
import tempfile
import unittest
from pathlib import Path

BASE = Path(__file__).resolve().parent
sys.path.insert(0, str(BASE))
import dry_run_scorer as d  # noqa: E402
from test_event_playout import BOOT, MONO, WALL, play, records  # noqa: E402

BOOT["voice/exchange"] = "de" * 8
HEAD = ("n\tid\tlast_word_ms\tplay_start_lamp\tplay_end_lamp\tk\tsession\tat_us\tat_lamp\tms_after_last_word\t"
        "includes_silence_wait_ms\tbasis\tprobability\tsilence_ms\tspeech_ms\tlast_block_host_read_us\towner_turn\tflag")


class DryRun(unittest.TestCase):
    def test_one_real_play_serves_its_clips_three_arms_and_the_post_renders(self):
        with tempfile.TemporaryDirectory() as tmp:
            pulled = Path(tmp) / "kit"
            (pulled / "s0/bus").mkdir(parents=True)
            records(pulled, "voice/turn", [(MONO + 4_400_000, dict(request=1, verdict="answered"))])
            records(pulled, "voice/exchange", [(MONO + 4_500_000, dict(request=1, first_answer_audio_ms=1400, cue_ms=None))])
            records(pulled, "voice/playout", [play(1, 1, 5_200_000, 0.2)])
            records(pulled, "voice/timing", [])
            (pulled / "s0/audio1").mkdir()
            start = WALL / 1000
            eps = Path(tmp) / "e.tsv"
            eps.write_text("\n".join([
                "# merge", HEAD,
                f"1\t0410\t2650\t{start:.3f}\t{start + 4:.3f}\t1\tabcd1234\t1\t1\t700\t400\tmodel_complete\t0.9\t400\t900\t1\t1\tmatch",
                f"2\t9999\t900\t{start + 60:.3f}\t{start + 64:.3f}\t-\t-\t-\t-\t-\t-\t-\t-\t-\t-\t-\t-\tmissing",
            ]) + "\n")
            r = d.dry_run(pulled / "s0", eps)
        self.assertEqual(r["scheduled"], 159)
        self.assertEqual(r["played"], {"off": 1, "end": 1, "pause": 1})
        for arm in ("off", "end", "pause"):
            got = r["arms"][arm]["last_voiced_to_answer_start"]
            self.assertEqual((got["timed"], got["median_ms"]), (1, 2550), arm)
            self.assertEqual(r["arms"][arm]["endpoint_tiers_timed"], {"complete": 1})
        self.assertEqual(r["bases"]["not_reached"], 156)
        self.assertIn("MISSED", r["post_first_line"])
        self.assertIn("on 1 replies", r["post_first_line"])

    def test_a_clip_played_twice_or_a_folder_without_bus_is_refused(self):
        with self.assertRaises(ValueError):
            d.plays_of([HEAD + "\n",
                        "1\t0410\t1\t10.0\t14.0\t" + "-\t" * 12 + "missing\n",
                        "2\t0410\t1\t20.0\t24.0\t" + "-\t" * 12 + "missing\n"])
        with tempfile.TemporaryDirectory() as tmp, self.assertRaises(ValueError):
            d.build(Path(tmp), [HEAD + "\n"], Path(tmp) / "run")


if __name__ == "__main__":
    unittest.main()
