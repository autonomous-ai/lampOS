import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import event_questions as c
from test_event_playout import BOOT, MONO, WALL, play, records

BOOT["voice/exchange"] = "de" * 8


class RetainedC(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.kit = Path(self.tmp.name)
        # The fixture writer uses the s0 path; retain precisely the same native envelopes in c.
        (self.kit / "c/bus").mkdir(parents=True)
        (self.kit / "s0").symlink_to(self.kit / "c", target_is_directory=True)
        self.playfile = self.kit / "plays-c.tsv"
        self.playfile.write_text(
            "n\tid\tstart_ns\tend_ns\tlamp_minus_mac_ns\tended\n"
            + f"1\t0010\t{WALL * 1000000}\t{WALL * 1000000 + 2000000000}\t0\twhole\n"
        )
        self.refs = {1: ("0010", 1200)}
        self.q = {1: "0010"}
        self.turns([(MONO + 2400000, dict(request=1, verdict="answered"))])
        self.x = (
            MONO + 4000000,
            dict(request=1, first_answer_audio_ms=1400, cue_ms=None),
        )
        records(self.kit, "voice/exchange", [self.x])
        records(self.kit, "voice/playout", [play(1, 1, 3200000, 0.2)])
        records(self.kit, "voice/timing", [])

    def turns(self, rows):
        records(self.kit, "voice/turn", rows)

    def run_c(self):
        return c.report(self.kit, self.q, self.refs, (1, 1, 1, 1))

    def test_signed_origin_and_private_output(self):
        r = self.run_c()
        self.assertEqual(r["player_end_to_answer_start"]["median_ms"], 1200)
        self.assertEqual(r["last_voiced_to_answer_start"]["median_ms"], 2000)
        self.assertEqual(r["last_voiced_to_answer_start"]["within_2200"], 1)
        self.assertFalse(r["at_least_30"])
        body = dict(
            self.x[1],
            sent=dict(text="private test question"),
            reply=dict(text="private test words"),
        )
        records(self.kit, "voice/exchange", [(self.x[0], body)])
        self.assertNotIn("private", json.dumps(self.run_c()))

    def test_ambiguity_missing_cue_and_partial(self):
        records(self.kit, "voice/exchange", [self.x, self.x])
        self.assertEqual(self.run_c()["reasons"], {"unresolved_exchange": 1})
        records(self.kit, "voice/exchange", [(self.x[0], dict(self.x[1], cue_ms=700))])
        self.assertEqual(self.run_c()["reasons"], {"unresolved_cue": 1})
        self.assertEqual(self.run_c()["timed_whole_questions"], 0)
        records(self.kit, "voice/exchange", [self.x])
        self.playfile.write_text(self.playfile.read_text().replace("whole", "stopped"))
        self.assertEqual(self.run_c()["timed_whole_questions"], 0)
        self.turns(
            [
                (MONO + 2200000, dict(request=4, verdict="held_back")),
                (MONO + 2400000, dict(request=1, verdict="answered")),
            ]
        )
        self.assertEqual(self.run_c()["reasons"], {"multiple_verdicts": 1})

    def test_input_identity_census_and_reference(self):
        for args in (
            ({1: "9999"}, self.refs, (1, 1, 1, 1)),
            (self.q, {1: ("0000", 8)}, (1, 1, 1, 1)),
            (self.q, self.refs, (1, 1, 1, 2)),
        ):
            with self.assertRaises(ValueError):
                c.report(self.kit, *args)
        self.refs[1] = ("0010", None)
        result = self.run_c()
        self.assertEqual(result["timed_whole_questions"], 1)
        self.assertEqual(result["last_voiced_to_answer_start"]["timed"], 0)

    def test_frozen_bank_and_even_median(self):
        base = Path(c.__file__).parent
        bank = c.pinned_table(base / "c-last-word-ms-400.tsv", c.REFERENCE_SHA)
        q = c.pinned_table(base / "question-plays.tsv", c.QUESTIONS)
        self.assertEqual((len(bank), len(q)), (400, 163))
        self.assertEqual(len({r["n"] for r in bank}), 400)
        self.assertEqual(
            c.stats([1100, 2300, 2500, 3100]),
            dict(
                timed=4,
                median_ms=2400,
                nearest_rank_p50_ms=2300,
                p90_ms=3100,
                within_2200=1,
            ),
        )


if __name__ == "__main__":
    unittest.main()
