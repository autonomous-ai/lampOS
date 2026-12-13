import argparse
from contextlib import ExitStack
import json
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

import reporting
import run as runner
import score
import rescore_all
import voice_continuity


class RecordingTests(unittest.TestCase):
    def setUp(self):
        self.checkpoint = patch.object(runner, "PLAYS_PATH", None)
        self.checkpoint.start()
        self.addCleanup(self.checkpoint.stop)

    def test_records_have_compatibility_fields_without_content(self):
        records = []
        runner.record_play(records, "A", 0, "private-canary", 100, 102)
        runner.record_play(records, "D", 1, "private-canary", 103, 105)
        self.assertEqual([r["expect"] for r in records], ["answer", "hold"])
        self.assertEqual(len({r["utterance_id"] for r in records}), 2)
        self.assertNotIn("private-canary", json.dumps(records))
        score.score_played([], records, 0)

    def test_a_play_names_the_kits_voice_that_said_it_and_never_its_words(self):
        records = []
        with patch.object(runner, "PLAY_AT", None), patch.object(runner.subprocess, "run"), \
                patch.object(runner, "now", side_effect=[100.0, 102.0, 103.0, 105.0]):
            t0, t1 = runner.say("private-canary", "Samantha")
            runner.record_play(records, "A", 0, "private-canary", t0, t1)
            t0, t1 = runner.say("other words", "Fred")
            runner.record_play(records, "A", 1, "a different line", t0, t1)   # not the line said last: no voice
        self.assertEqual(records[0]["voice"], "Samantha")
        self.assertNotIn("voice", records[1])
        self.assertNotIn("private-canary", json.dumps(records))

    def test_b_keeps_both_component_boundaries(self):
        records = []
        with ExitStack() as stack:
            for name in ("quiet_gap", "mark", "log"):
                stack.enter_context(patch.object(runner, name))
            stack.enter_context(patch.object(runner.time, "sleep"))
            stack.enter_context(patch.object(runner.scenes, "VOICES", ["voice-canary"]))
            stack.enter_context(patch.object(runner.scenes, "PAUSE_CALLS", [("one two", "three four five")]))
            stack.enter_context(patch.object(runner, "say", side_effect=[(100, 101), (104, 106)]))
            stack.enter_context(patch.object(runner, "outcome_after", return_value=None))
            runner.play(argparse.Namespace(scenes="B", pause=3), 0, records)
        self.assertEqual([r["role"] for r in records], ["call", "question"])
        self.assertEqual([r["scored"] for r in records], [False, True])
        self.assertEqual(records[1]["call_start"], 100)
        self.assertEqual(records[1]["call_end"], 101)
        self.assertEqual(records[1]["question_start"], 104)
        self.assertEqual([r["word_count"] for r in records], [2, 3])
        self.assertNotIn("voice-canary", json.dumps(records))
        self.assertEqual(len(score.score_played([], records, 0)["lines"]), 1)

    def test_b_pauses_cycle_by_index_unless_one_is_given(self):
        # #10173 (the PM's point 5): B's pauses straddle 2.5 s, the same by index in both arms; G keeps 2.0 s.
        for given, want in ((None, [1.5, 2.5, 3.5, 4.5, 1.5]), (3.0, [3.0] * 5)):
            records = []
            with ExitStack() as stack:
                for name in ("quiet_gap", "mark", "log"):
                    stack.enter_context(patch.object(runner, name))
                sleep = stack.enter_context(patch.object(runner.time, "sleep"))
                stack.enter_context(patch.object(runner.scenes, "PAUSE_CALLS", [("Hey Lamp.", "What is one plus one?")] * 5))
                stack.enter_context(patch.object(runner, "say", side_effect=[(i, i + 1) for i in range(10)]))
                stack.enter_context(patch.object(runner, "outcome_after", return_value=None))
                runner.play(argparse.Namespace(scenes="B", pause=given), 0, records)
            with self.subTest(given=given):
                self.assertEqual([c.args[0] for c in sleep.call_args_list], want)
                self.assertEqual([r["pause_s"] for r in records if r["role"] == "question"], want)

    def test_c_plays_every_follow_up_and_scores_its_seeds(self):
        # Core Loop, 11 Dec (#10173): C is 12 a block by design. A seed not answered no longer skips its chain; the
        # follow-up after a miss is a fresh call with the name, and the seeds are scored opportunities.
        records = []
        with ExitStack() as stack:
            for name in ("quiet_gap", "mark", "log"):
                stack.enter_context(patch.object(runner, name))
            stack.enter_context(patch.object(runner.time, "sleep"))
            stack.enter_context(patch.object(runner, "now", return_value=1000))
            stack.enter_context(patch.object(runner.scenes, "VOICES", ["voice-canary"]))
            stack.enter_context(patch.object(runner.scenes, "FOLLOW_CHAINS", [("seed", ["Follow"]), ("seed", ["Follow"])]))
            stack.enter_context(patch.object(runner.scenes, "FOLLOW_NAMED", [["Hey Lamp, whole follow?"], ["Hey Lamp, other?"]]))
            said = stack.enter_context(patch.object(runner, "say", side_effect=[(100, 101), (110, 111), (120, 121), (130, 131)]))
            stack.enter_context(patch.object(runner, "outcome_after", side_effect=[
                None, (112, "lamp-voice", "played"), (122, "lamp-voice", "played"), (132, "lamp-voice", "played")]))
            stack.enter_context(patch.object(runner, "speech_end_after", side_effect=[113, 123, 133]))
            runner.play(argparse.Namespace(scenes="C", pause=3), 0, records)
        self.assertEqual([r["role"] for r in records], ["seed", "line", "seed", "line"])
        self.assertEqual([r["i"] for r in records], [0, 0, 1, 5])
        self.assertTrue(all(r["scored"] for r in records))
        # Chain 0's seed was missed: its follow-up is its whole named question (FOLLOW_NAMED). Chain 1's was answered:
        # as written. Only the named one is marked.
        self.assertEqual([c.args[0] for c in said.call_args_list], ["seed", "Hey Lamp, whole follow?", "seed", "Follow"])
        self.assertEqual([r.get("named", False) for r in records], [False, True, False, False])
        self.assertEqual(len(score.score_played([], records, 0)["lines"]), 4)

    def test_every_named_follow_up_is_a_whole_question_with_the_name(self):
        # Reviewer 3's P2 on #9784 (c7622409008): "And of Portugal?" alone asks nothing after a miss.
        self.assertEqual([len(n) for n in runner.scenes.FOLLOW_NAMED], [len(f) for _, f in runner.scenes.FOLLOW_CHAINS])
        for named in runner.scenes.FOLLOW_NAMED:
            for line in named:
                self.assertTrue(line.startswith("Hey Lamp, what is ") and line.endswith("?"), line)

    def test_checkpoint_is_written_before_later_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            destination = Path(directory) / "run.plays.json"
            with patch.object(runner, "PLAYS_PATH", str(destination)), patch.object(runner, "PLAY_CLOCK_OFFSET", .4):
                runner.record_play([], "A", 0, "private-canary", 100, 101)
            d = json.loads(destination.read_text())
            self.assertEqual(d["clock_offset_s"], .4)
            self.assertEqual(d["plays"][0]["expect"], "answer")
            self.assertNotIn("private-canary", destination.read_text())
            self.assertFalse(Path(str(destination) + ".tmp").exists())

    def main_in_temp(self, directory, fail_score=False):
        with ExitStack() as stack:
            stack.enter_context(patch.object(voice_continuity, 'capture', return_value=None))
            stack.enter_context(patch.object(runner, "HERE", directory))
            stack.enter_context(patch.object(runner, "lines", []))
            stack.enter_context(patch.object(runner.sys, "argv", ["run.py", "--no-day-zone"]))
            stack.enter_context(patch.object(runner.subprocess, "run", side_effect=AssertionError("unmocked I/O")))
            stack.enter_context(patch.object(runner, "lamp", side_effect=["17042", "0"]))
            scripts = stack.enter_context(patch.object(runner, "lamp_script", return_value="ok"))
            stack.enter_context(patch.object(runner, "clock_offset", return_value=.4))
            stack.enter_context(patch.object(runner.threading, "Thread"))
            stack.enter_context(patch.object(runner.time, "sleep"))
            stack.enter_context(patch.object(runner, "say", return_value=(100, 101)))
            stack.enter_context(patch.object(runner, "wait_for", return_value=(None, None)))
            stack.enter_context(patch("builtins.print"))
            if fail_score:
                stack.enter_context(patch.object(runner.score, "score_played", side_effect=RuntimeError("scoring failure")))
                with self.assertRaisesRegex(RuntimeError, "scoring failure"):
                    runner.main()
            else:
                self.assertEqual(runner.main(), 2)
            self.assertIn(unittest.mock.call("restore.sh"), scripts.call_args_list)

    def test_failed_warmup_still_saves_record_and_restores(self):
        with tempfile.TemporaryDirectory() as directory:
            self.main_in_temp(directory)
            files = list((Path(directory) / "results").glob("*.plays.json"))
            self.assertEqual(len(files), 1)
            record = json.loads(files[0].read_text())["plays"][0]
            self.assertEqual(record["role"], "warmup")
            self.assertFalse(record["scored"])
            self.assertEqual(record["expect"], "answer")

    def test_scoring_failure_keeps_original_play_json(self):
        with tempfile.TemporaryDirectory() as directory:
            self.main_in_temp(directory, fail_score=True)
            files = [p for p in (Path(directory) / "results").glob("*.json") if not p.name.endswith(".plays.json")]
            self.assertEqual(len(files), 1)
            self.assertEqual(json.loads(files[0].read_text())["plays"][0]["role"], "warmup")

    def test_journal_only_run_is_not_given_guessed_play_counts(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory) / "R5"
            base.with_suffix(".journal").write_text("1796000000.1 h lamp-voice[1]: lamp-voice second: request 1 heard 5 words\n")
            result = reporting.rescore(base)
            self.assertEqual(result["status"], "journal_only")
            self.assertNotIn("rows", result)
            self.assertIn("JOURNAL ONLY", reporting.corrected_table([result]))

    def test_partial_checkpoint_can_be_rescored(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory) / "partial"
            base.with_suffix(".journal").write_text("")
            Path(str(base) + ".plays.json").write_text(json.dumps({"clock_offset_s": 0, "plays": [
                {"scene": "A", "i": 0, "role": "line", "scored": True, "t0": 100, "t1": 101}]}))
            result = reporting.rescore(base)
            self.assertEqual(result["status"], "checkpoint_rescored")
            self.assertEqual(result["rows"]["calls_answered"]["n"], 1)

    def test_rescore_refuses_to_overwrite_an_unselected_original(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory) / "selected"
            base.with_suffix(".journal").write_text("")
            protected = Path(directory) / "other.json"
            protected.write_text("original-canary")
            with patch("sys.stderr", io.StringIO()), self.assertRaises(SystemExit) as caught:
                rescore_all.main([str(base), "--results", directory, "--output", str(protected)])
            self.assertEqual(caught.exception.code, 2)
            self.assertEqual(protected.read_text(), "original-canary")

    def test_failed_json_write_keeps_previous_checkpoint(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "checkpoint.json"
            path.write_text('{"preserved":true}\n')
            with self.assertRaises(TypeError):
                runner.write_json(str(path), {"bad": object()})
            self.assertEqual(json.loads(path.read_text()), {"preserved": True})

    def test_nearby_speech_is_not_proof_of_a_reminder_answer(self):
        evidence = runner.reminder_evidence({"due_mac": 100, "offered_lamp": 102, "spoken_lamp": 104}, .5)
        self.assertEqual(evidence["due_lamp_s"], 100.5)
        self.assertEqual(evidence["output_association"], "unknown")
        self.assertIsNone(evidence["due_to_speech_s"])
        self.assertIsNone(evidence["over_a_line"])


if __name__ == "__main__":
    unittest.main()
