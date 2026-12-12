"""Friday cases read one segment at a time, with synthetic native voice records."""
import json
import os
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

BASE = Path(__file__).resolve().parent
sys.path.insert(0, str(BASE))
import friday_cases as fc  # noqa: E402
from test_event_playout import BOOT, MONO, WALL, play, records  # noqa: E402

BOOT["voice/exchange"] = "de" * 8
ORDER = json.loads((BASE / "friday-three-order.json").read_bytes())


class Cases(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.run_dir = Path(tmp.name) / "run"
        (self.run_dir / "segments").mkdir(parents=True)
        self.clip = ORDER[0]["clip"]
        # the first clip's three cases, one per arm; answer 1.2 / 1.0 / 0.9 s after play end
        self.mine = [c for c in ORDER if c["clip"] == self.clip]
        rows = []
        for c in ORDER:
            if c in self.mine:
                after = {"off": 1_200_000, "end": 1_000_000, "pause": 900_000}[c["arm"]]
                self.segment(c["attempt"], after)
                rows.append(dict(c, played=True, reason=None, play_start_ns=WALL * 1_000_000,
                                 play_end_ns=WALL * 1_000_000 + 4_000_000_000,
                                 endpoint_quiet_ms={"off": [400], "end": [400, 1200], "pause": [2000]}[c["arm"]]))
            else:
                rows.append(dict(c, played=False, reason="not_reached"))
        (self.run_dir / "ledger.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))

    def segment(self, attempt, after_end_us):
        root = self.run_dir / f"kit-{attempt}"
        (root / "s0/bus").mkdir(parents=True)
        records(root, "voice/turn", [(MONO + 4_400_000, dict(request=1, verdict="answered"))])
        records(root, "voice/exchange", [(MONO + 4_500_000, dict(request=1, first_answer_audio_ms=1400, cue_ms=None))])
        records(root, "voice/playout", [play(1, 1, 4_000_000 + after_end_us, 0.2)])
        records(root, "voice/timing", [])
        (root / "s0/lamp_minus_mac_ns").write_text("0\n")
        os.symlink(root / "s0", self.run_dir / "segments" / f"{attempt:03d}")

    def test_each_arm_is_timed_from_its_own_segment_and_paired_by_clip(self):
        r = fc.report(self.run_dir, BASE)
        # bank play 2 (clip 0410) ends its last word at 2650 ms of a 4 s play
        got = {a: r["arms"][a]["last_voiced_to_answer_start"]["median_ms"] for a in fc.ARMS}
        self.assertEqual(got, {"off": 2550, "end": 2350, "pause": 2250})
        self.assertEqual(r["paired_saving"]["off_minus_end"], dict(clips=1, p50_ms=200, p90_ms=200))
        self.assertEqual(r["paired_saving"]["end_minus_pause"]["p50_ms"], 100)
        self.assertEqual(r["arms"]["end"]["scheduled"], 61)
        self.assertFalse(r["arms"]["end"]["at_least_30"])
        self.assertEqual({a: r["arms"][a]["endpoint_tiers_timed"] for a in fc.ARMS},
                         {"off": {"complete": 1}, "end": {"uncertain": 1}, "pause": {"held": 1}})

    def without_exchange(self, stages_of):
        """Remove voice_exchange from this clip's segments and give each case's ledger
        row the answer_stages `stages_of(case)` returns."""
        rows = [json.loads(l) for l in (self.run_dir / "ledger.jsonl").read_text().splitlines()]
        for r in rows:
            if r["played"]:
                r["answer_stages"] = stages_of(r)
                (self.run_dir / "segments" / f"{r['attempt']:03d}" / "bus" / "voice_exchange.jsonl").unlink()
        (self.run_dir / "ledger.jsonl").write_text("".join(json.dumps(r) + "\n" for r in rows))

    def test_without_exchange_the_answer_is_timed_from_its_stages(self):
        stage = lambda r: [dict(turn=1, decided_at_us=MONO + 4_400_000, cue_ms=None, first_answer_audio_ms=1400)]
        self.without_exchange(stage)
        r = fc.report(self.run_dir, BASE)
        self.assertEqual(r["measure"], fc.FROM_STAGES)
        got = {a: r["arms"][a]["last_voiced_to_answer_start"]["median_ms"] for a in fc.ARMS}
        self.assertEqual(got, {"off": 2550, "end": 2350, "pause": 2250})
        sound = {a: r["arms"][a]["last_voiced_to_first_sound"]["median_ms"] for a in fc.ARMS}
        self.assertEqual(sound, got)

    def test_a_cued_case_is_timed_to_the_answer_after_its_cue_and_stays_in(self):
        off = next(c for c in self.mine if c["arm"] == "off")
        # The off case: a wait sound at 1.0 s after the play's end, the answer 600 ms after it.
        root = self.run_dir / f"kit-{off['attempt']}"
        records(root, "voice/playout", [play(1, 1, 5_000_000, 0.3), play(2, 1, 5_600_000, 0.2)])
        cued = dict(turn=1, decided_at_us=MONO + 4_400_000, cue_ms=200, first_answer_audio_ms=800)
        plain = dict(turn=1, decided_at_us=MONO + 4_400_000, cue_ms=None, first_answer_audio_ms=1400)
        self.without_exchange(lambda r: [cued] if r["attempt"] == off["attempt"] else [plain])
        r = fc.report(self.run_dir, BASE)
        row = next(x for x in r["rows"] if x["attempt"] == off["attempt"])
        self.assertEqual((row["basis"], row["cued"]), ("cue_separated", True))
        self.assertEqual(row["last_voiced_to_answer_start_ms"] - row["last_voiced_to_first_sound_ms"], 600)
        self.assertEqual(r["arms"]["off"]["cued"], 1)
        self.assertEqual(r["arms"]["off"]["last_voiced_to_answer_start"]["timed"], 1)

    def test_a_case_without_its_stage_is_untimed_for_the_goal_but_keeps_its_first_sound(self):
        self.without_exchange(lambda r: [])
        r = fc.report(self.run_dir, BASE)
        mine = [x for x in r["rows"] if x["clip"] == self.clip]
        self.assertTrue(all(x["basis"] == "no_answer_stages" for x in mine))
        self.assertEqual(r["arms"]["end"]["last_voiced_to_answer_start"]["timed"], 0)
        self.assertEqual(r["arms"]["end"]["last_voiced_to_first_sound"]["median_ms"], 2350)

    def test_stages_read_again_after_the_run_time_the_cases_the_per_case_read_left_empty(self):
        """12 Dec: friday_run writes stages-after.jsonl once the voice's session files
        are on disk. A case takes its stages from there over the ledger's, and keeps only
        its own record from its block's list."""
        self.without_exchange(lambda r: [])
        mine = dict(turn=1, decided_at_us=MONO + 4_400_000, cue_ms=None, first_answer_audio_ms=1400)
        other = dict(turn=2, decided_at_us=MONO + 9_000_000, cue_ms=None, first_answer_audio_ms=700)
        rows = [json.loads(l) for l in (self.run_dir / "ledger.jsonl").read_text().splitlines()]
        (self.run_dir / "stages-after.jsonl").write_text("".join(
            json.dumps(dict(attempt=r["attempt"], answer_stages=[other, mine])) + "\n" for r in rows if r["played"]))
        r = fc.report(self.run_dir, BASE)
        got = {a: r["arms"][a]["last_voiced_to_answer_start"]["median_ms"] for a in fc.ARMS}
        self.assertEqual(got, {"off": 2550, "end": 2350, "pause": 2250})

    def test_a_stage_decided_before_the_bus_verdict_on_a_real_lamp_is_joined_on_its_turn(self):
        """12 Dec: on lamp-dbda the stage's decided_at_us (the line-end decision) came
        0.27-1.72 s before the bus verdict (the final words' wait), so a 2 ms window timed
        1 of 159. A stage on the verdict's turn, decided up to 5 s before it, joins;
        one decided earlier, or two on the turn, don't."""
        for decided_ms, extra, timed in [(870, None, True), (1720, None, True), (0, None, True),
                                         (6000, None, False), (870, 300, False)]:
            with self.subTest(decided_ms=decided_ms, extra=extra):
                stages = [dict(turn=1, decided_at_us=MONO + 4_400_000 - decided_ms * 1000,
                               cue_ms=None, first_answer_audio_ms=1400)]
                if extra is not None:
                    stages.append(dict(turn=1, decided_at_us=MONO + 4_400_000 - extra * 1000,
                                       cue_ms=None, first_answer_audio_ms=900))
                self.setUp()
                self.without_exchange(lambda r: stages)
                r = fc.report(self.run_dir, BASE)
                got = {a: r["arms"][a]["last_voiced_to_answer_start"]["median_ms"] for a in fc.ARMS}
                if timed:
                    self.assertEqual(got, {"off": 2550, "end": 2350, "pause": 2250})
                else:
                    self.assertEqual(got, {"off": None, "end": None, "pause": None})

    def test_a_timed_case_splits_at_the_line_end_on_the_lamps_clock(self):
        """12 Dec (the PM's c7641533823): the goal's clock less the stages' sum. A timed
        case splits at its stage's line-end decision: the last voiced frame to it, and it
        to the answer's playout start; beside them the stage's own first answer audio."""
        stage = lambda r: [dict(turn=1, decided_at_us=MONO + 4_400_000 - 870_000, cue_ms=None,
                                first_answer_audio_ms=1400)]
        self.without_exchange(stage)
        r = fc.report(self.run_dir, BASE)
        rows = [x for x in r["rows"] if x.get("last_voiced_to_answer_start_ms") is not None]
        self.assertTrue(rows)
        for x in rows:
            self.assertAlmostEqual(x["last_voiced_to_line_end_ms"] + x["line_end_to_answer_start_ms"],
                                   x["last_voiced_to_answer_start_ms"], places=3)
            self.assertEqual(x["stage_first_answer_audio_ms"], 1400)
        for a in fc.ARMS:
            self.assertIn("line_end_to_answer_start", r["arms"][a])
            self.assertIn("last_voiced_to_line_end", r["arms"][a])

    def test_one_segment_missing_exchange_is_missing_not_another_measure(self):
        # Pipeline's HOLD: a run whose other segments have voice_exchange
        # never mixes a first-sound case into the same medians.
        off = next(c for c in self.mine if c["arm"] == "off")
        (self.run_dir / "segments" / f"{off['attempt']:03d}" / "bus" / "voice_exchange.jsonl").unlink()
        r = fc.report(self.run_dir, BASE)
        self.assertEqual(r["measure"], fc.FIRST_ANSWER)
        row = next(row for row in r["rows"] if row["attempt"] == off["attempt"])
        self.assertEqual(row["basis"], "missing_segment")
        self.assertEqual(r["arms"]["off"]["last_voiced_to_answer_start"]["timed"], 0)
        self.assertEqual(r["arms"]["end"]["last_voiced_to_answer_start"]["median_ms"], 2350)

    def test_missing_segment_and_changed_ledger_are_reported_or_refused(self):
        os.unlink(self.run_dir / "segments" / f"{self.mine[1]['attempt']:03d}")
        r = fc.report(self.run_dir, BASE)
        row = next(x for x in r["rows"] if x["attempt"] == self.mine[1]["attempt"])
        self.assertEqual(row["basis"], "missing_segment")
        lines = (self.run_dir / "ledger.jsonl").read_text().splitlines()
        first = json.loads(lines[0])
        first["arm"] = "pause" if first["arm"] != "pause" else "off"
        (self.run_dir / "ledger.jsonl").write_text("\n".join([json.dumps(first), *lines[1:]]) + "\n")
        with self.assertRaises(ValueError):
            fc.report(self.run_dir, BASE)


if __name__ == "__main__":
    unittest.main()
