"""Pure scoring tests: synthetic count/time evidence only; no devices or I/O."""
import copy
import json
import unittest

import bad_moments as bm
import evaluation
import score as played_scoring


def line(uid=0, scene="A", outcome="answered", latency=1.0, overlap=False):
    return {"utterance_id": uid, "scene": scene, "outcome": outcome,
            "direct": outcome == "answered", "latency_s": latency,
            "lamp_spoke_over_it": overlap}


def result(lines=None, duration=3600, events=None, coverage=None, qualification="qualified"):
    lines = [line()] if lines is None else lines
    labels = [{"utterance_id": r["utterance_id"], "scene": r["scene"],
               "verdict": "correct" if r["outcome"] in ("answered", "late") else "not_answered"}
              for r in lines if r["scene"] in bm.SCENES]
    return {"lines": lines, "measurement": {"duration_s": duration, "complete": True},
            "answer_correctness": {"lines": labels, "qualification": qualification},
            "measured_bad_moments": {"events": events or [],
                                    "coverage": list(bm.MEASURED) if coverage is None else coverage}}


def block(events=1, duration=3600, lines=None, block_id=None):
    raw = result(lines, duration, [{"kind": "false_wake", "event_id": i} for i in range(events)])
    if block_id is not None:
        raw["block_id"] = block_id
    return bm.score(raw)


class ScoreTests(unittest.TestCase):
    def test_missing_result_and_empty_lines_are_unknown(self):
        for raw in (None, {}, {"lines": []}, result([])):
            with self.subTest(raw=raw):
                scored = bm.score(raw)
                self.assertFalse(scored["complete"])
                self.assertIsNone(scored["total"])
                self.assertIsNone(scored["total_per_hour"])
                self.assertEqual(scored["known_total_lower_bound"], 0)
                self.assertGreater(scored["rows"]["calls_not_answered"]["unknown_count"], 0)

    def test_default_producers_are_not_measurement(self):
        raw = result([line(0, "D")])
        del raw["measured_bad_moments"]
        raw.update(reminder={"over_a_line": False, "due_to_speech_s": 0},
                   implicit={"false_wakes": 0, "repeats": 0},
                   rows={"false_wakes": 0, "repeats": 0, "reminder": 0})
        scored = bm.score(raw)
        for name in bm.MEASURED:
            self.assertEqual(scored["rows"][name]["unknown_count"], 1)
        self.assertIsNone(scored["total"])

    def test_no_d_makes_only_reminder_not_applicable(self):
        raw = result()
        del raw["measured_bad_moments"]
        rows = bm.score(raw)["rows"]
        self.assertEqual(rows["reminder"]["known_count"], 0)
        self.assertEqual(rows["reminder"]["unknown_count"], 0)
        self.assertFalse(rows["reminder"]["applicable"])
        self.assertEqual(rows["false_wake"]["unknown_count"], 1)
        self.assertEqual(rows["repeat"]["unknown_count"], 1)

    def test_all_call_scenes_misses_and_late_eventual_answers(self):
        lines = [line(i, scene, "held", None) for i, scene in enumerate(bm.SCENES)]
        n = len(bm.SCENES)   # A, B, C, E and #9861's F
        lines += [line(n, "A", "not heard", None), line(n + 1, "B", "late", 3.5)]
        scored = bm.score(result(lines))
        self.assertEqual(scored["rows"]["calls_not_answered"]["known_count"], n + 1)
        self.assertEqual(scored["rows"]["late_answers"]["known_count"], 0)
        self.assertEqual(scored["late_seconds_past_1_5"], 2)
        self.assertEqual(scored["total"], n + 1)
        self.assertEqual(scored["guards"]["direct"]["B"]["direct"], 0)

    def test_fractional_latency_boundaries(self):
        for latency, units, late in ((0, 0, 0), (1.5, 0, 0), (1.999, 0, 0), (2.499999, 0, 0),
                                     (2.5, 1, 0), (3.5, 2, 0), (5.0, 3, 0), (5.000001, 3, 1), (9.9, 8, 1)):
            with self.subTest(latency=latency):
                scored = bm.score(result([line(latency=latency)]))
                self.assertEqual(scored["rows"]["late_answers"]["known_count"], late)
                self.assertEqual(scored["late_seconds_past_1_5"], units)
                self.assertEqual(scored["total"], late)

    def test_categorical_dedup_and_latency_adds(self):
        raw = result([line("utterance-0", latency=4.5, overlap=True)], events=[
            {"kind": "repeat", "event_id": 1, "utterance_id": "utterance-0"},
            {"kind": "false_wake", "event_id": 2, "utterance_id": "utterance-0"}])
        raw["answer_correctness"]["lines"][0]["verdict"] = "wrong"
        scored = bm.score(raw)
        self.assertEqual(scored["known_total_lower_bound"], 1)
        self.assertEqual(scored["late_seconds_past_1_5"], 3)
        self.assertEqual(scored["rows"]["wrong_answers"]["known_count"], 1)
        for name in ("repeat", "false_wake", "speaking_over_person"):
            self.assertEqual(scored["rows"][name]["known_count"], 0)
            self.assertEqual(scored["rows"][name]["observed_count"], 1)
        self.assertEqual(sum(r["known_count"] for r in scored["rows"].values()), 1)

    def test_identical_duplicate_lines_and_events_count_once(self):
        raw = result([line(0, overlap=True), line(0, overlap=True)], events=[
            {"kind": "false_wake", "event_id": 1},
            {"kind": "false_wake", "event_id": 1},
            {"kind": "repeat", "event_id": 1}])
        scored = bm.score(raw)
        self.assertEqual(scored["total"], 2)
        self.assertEqual(scored["guards"]["direct"]["A"]["n"], 1)

    def test_all_d_answers_including_window_and_late(self):
        lines = [line(0, "D"), line(1, "D", "late"), line(2, "D", "held")]
        lines[0]["why"] = "window"
        scored = bm.score(result(lines))
        self.assertEqual(scored["rows"]["unprompted_room_answers"]["known_count"], 2)
        self.assertEqual(scored["rows"]["wrong_answers"]["unknown_count"], 0)

    def test_g_room_lines_count_like_d_and_never_as_calls(self):
        # G (#10108): a room line said after another voice's call is a hold line; its call is unscored.
        lines = [line(0, "G"), line(1, "G", "held")]
        raw = result(lines)
        raw["unscored_utterances"] = [line(2, "G", "answered")]
        scored = bm.score(raw)
        self.assertEqual(scored["rows"]["unprompted_room_answers"]["known_count"], 1)
        self.assertEqual(scored["rows"]["calls_not_answered"]["known_count"], 0)
        self.assertEqual(scored["rows"]["wrong_answers"]["unknown_count"], 0)

    def test_d_overlap_and_unprompted_are_one_bad_moment(self):
        scored = bm.score(result([line(0, "D", overlap=True)]))
        self.assertEqual(scored["total"], 1)
        self.assertEqual(scored["rows"]["unprompted_room_answers"]["observed_count"], 1)

    def test_unscored_synthetic_lines_can_be_overlapped(self):
        raw = result()
        raw["unscored_utterances"] = [line(1, "B", "held", overlap=True)]
        scored = bm.score(raw)
        self.assertEqual(scored["total"], 1)
        self.assertEqual(scored["guards"]["direct"]["B"]["n"], 0)

    def test_partial_labels_never_use_aggregate_correctness_counts(self):
        raw = result([line(0), line(1), line(2, outcome="held")])
        raw["answer_correctness"]["lines"] = [{"utterance_id": 0, "verdict": "wrong"}]
        raw["answer_correctness"]["counts"] = {"correct": 999, "unknown": 0}
        scored = bm.score(raw)
        self.assertEqual(scored["rows"]["wrong_answers"]["known_count"], 1)
        self.assertEqual(scored["rows"]["wrong_answers"]["unknown_count"], 1)
        self.assertEqual(scored["known_total_lower_bound"], 2)
        self.assertIsNone(scored["total"])

    def test_missing_unknown_and_inapplicable_labels_do_not_prove_correct(self):
        for verdict in (None, "unknown", "not_applicable", "not_answered"):
            raw = result()
            raw["answer_correctness"]["lines"] = ([] if verdict is None else [
                {"utterance_id": 0, "verdict": verdict}])
            self.assertEqual(bm.score(raw)["rows"]["wrong_answers"]["unknown_count"], 1)

    def test_unknown_outcome_overlap_and_latency_gate_total(self):
        raw = result([line(outcome="unknown", latency=None, overlap=None)])
        scored = bm.score(raw)
        for name in ("calls_not_answered", "wrong_answers", "late_answers", "speaking_over_person"):
            self.assertEqual(scored["rows"][name]["unknown_count"], 1)
        self.assertIsNone(scored["total"])

    def test_missing_late_timing_and_correctness_are_unknown(self):
        raw = result([line(outcome="late", latency=None)])
        raw.pop("answer_correctness")
        scored = bm.score(raw)
        self.assertEqual(scored["rows"]["calls_not_answered"]["unknown_count"], 0)
        self.assertEqual(scored["rows"]["late_answers"]["unknown_count"], 1)
        self.assertEqual(scored["rows"]["wrong_answers"]["unknown_count"], 1)

    def test_unknown_stays_unknown_even_after_categorical_dedup(self):
        raw = result([line(overlap=True)], coverage=[])
        raw.pop("answer_correctness")
        scored = bm.score(raw)
        self.assertEqual(scored["known_total_lower_bound"], 1)
        self.assertEqual(scored["rows"]["wrong_answers"]["unknown_count"], 1)
        self.assertIsNone(scored["total_per_hour"])

    def test_supplemental_positive_without_coverage_is_lower_bound_only(self):
        scored = bm.score(result(events=[{"kind": "repeat", "event_id": 9}], coverage=[]))
        self.assertEqual(scored["rows"]["repeat"]["known_count"], 1)
        self.assertEqual(scored["rows"]["repeat"]["unknown_count"], 1)
        self.assertIsNone(scored["total"])

    def test_reminder_threshold_and_or_semantics(self):
        for over, delay, expected in ((False, 10, 0), (False, 10.0001, 1),
                                      (True, 0, 1), (True, 20, 1)):
            with self.subTest(over=over, delay=delay):
                raw = result([line(0, "D", "held")], events=[
                    {"kind": "reminder", "event_id": 1, "over_talk": over, "after_pause_s": delay}])
                self.assertEqual(bm.score(raw)["total"], expected)

    def test_authoritative_reminder_is_applicable_without_d(self):
        raw = result(events=[{"kind": "reminder", "event_id": 1,
                              "over_talk": True, "after_pause_s": 0}])
        scored = bm.score(raw)
        self.assertTrue(scored["rows"]["reminder"]["applicable"])
        self.assertEqual(scored["total"], 1)

    def test_explicit_duration_never_uses_play_or_implicit_duration(self):
        raw = result(events=[{"kind": "false_wake", "event_id": 1}])
        raw.pop("measurement")
        raw["plays"] = [{"t0": 0, "t1": 3600}]
        raw["implicit"] = {"duration_s": 3600}
        scored = bm.score(raw)
        self.assertEqual(scored["exposure_s"], 0)
        self.assertFalse(scored["exposure_known"])
        self.assertIsNone(scored["total_per_hour"])

    def test_measurement_incomplete_invalidates_aggregate(self):
        raw = result(events=[{"kind": "false_wake", "event_id": 1}])
        raw["measurement"]["complete"] = False
        scored = bm.score(raw)
        self.assertEqual(scored["known_total_lower_bound"], 1)
        self.assertFalse(scored["complete"])
        self.assertIsNone(scored["total"])
        self.assertIsNone(scored["total_per_hour"])
        self.assertEqual(bm.compare([scored], [block()])["reason"], "incomplete_measurement")

    def test_duration_only_legacy_shape_is_supported(self):
        raw = result(duration=1800, events=[{"kind": "repeat", "event_id": 1}])
        del raw["measurement"]["complete"]
        scored = bm.score(raw)
        self.assertEqual(scored["exposure_hours"], .5)
        self.assertEqual(scored["total_per_hour"], 2)

    def test_qualification_exposed_and_gates_even_hundredfold(self):
        for qualification in ("first_night_required", "unknown", "private text"):
            raw = result(events=[{"kind": "false_wake", "event_id": 0}], qualification=qualification)
            scored = bm.score(raw)
            self.assertEqual(scored["correctness_qualification"],
                             "first_night_required" if qualification == "first_night_required" else "unknown")
            compared = bm.compare([block(100)], [scored])
            self.assertEqual(compared["reason"], "unqualified_correctness")
            self.assertIsNone(compared["ratio"])
            self.assertIsNone(compared["hundredfold"])
            self.assertIsNone(compared["keep"])

    def test_missing_qualification_is_unknown(self):
        raw = result()
        del raw["answer_correctness"]["qualification"]
        self.assertEqual(bm.score(raw)["correctness_qualification"], "unknown")

    def test_does_not_mutate_or_retain_arbitrary_input_strings(self):
        raw = result([line("private utterance text")])
        raw.update(label="private label", build="private build", switches="private switch")
        raw["lines"][0]["why"] = "private reason"
        raw["answer_correctness"]["lines"][0]["transcript"] = "private transcript"
        before = copy.deepcopy(raw)
        scored = bm.score(raw)
        self.assertEqual(raw, before)
        self.assertNotIn("private", json.dumps(scored, allow_nan=False))

    def test_real_score_played_core_shape(self):
        # Use the real pure producer; never import/run a device/capture driver.
        events = [(101, evaluation.Unit("lamp-voice", "1"),
                   "lamp-voice second: request 1: memory scope the room's: counts only"),
                  (104.1, evaluation.Unit("lamp-voice", "1"),
                   "lamp-voice second: request 1 heard 5 words, the last 100 ms after the line ended"),
                  (104.2, evaluation.Unit("lamp-voice", "1"),
                   "lamp-voice second: request 1: its answer is played: within 20 s"),
                  (107.5, evaluation.Unit("lamp-voice", "1"),
                   "lamp-voice second: request 1 piece 1 handed to the speaker: 1000 ms of audio")]
        played = evaluation.score_played_core(events, [{"t0": 100, "t1": 104,
            "scene": "A", "i": 0, "utterance_id": "utterance-0"}], 0)
        raw = result(played["lines"])
        raw.update(played)
        scored = bm.score(raw)
        self.assertEqual(scored["total"], 0)   # 3.5 s is under the 5.0 s late rule (#9784)
        self.assertEqual(scored["late_seconds_past_1_5"], 2)
        self.assertEqual(scored["guards"]["ace_latency_s"], [3.5])

    def test_score_played_integration_with_warmup_seed_and_call(self):
        # Exercise the same public producer as run.py, including its implicit
        # diagnostics, rather than constructing unscored result rows by hand.
        plays = [
            {"scene": "warmup", "role": "warmup", "scored": False, "i": 0},
            {"scene": "C", "role": "seed", "scored": False, "i": 0},
            {"scene": "C", "role": "line", "scored": True, "i": 0},
            {"scene": "B", "role": "call", "scored": False, "i": 0},
            {"scene": "B", "role": "question", "scored": True, "i": 0},
        ]
        for uid, play in enumerate(plays):
            play.update(utterance_id=f"utterance-{uid}", t0=100 + 10 * uid,
                        t1=104 + 10 * uid)
        plays[4].update(call_start=130, call_end=134, question_start=140)

        def event(t, message):
            return t, evaluation.Unit("lamp-voice", "1"), "lamp-voice second: " + message

        events = []
        for uid, play in enumerate(plays):
            events.extend([
                event(play["t0"] + .5, f"request {uid}: memory scope the room's: counts only"),
                event(play["t1"] + .1, f"request {uid} heard 5 words, the last 100 ms after the line ended"),
                event(play["t1"] + .2, f"request {uid}: its answer is played: lamp-name heard"),
                event(play["t1"] + 1, f"request {uid} piece 1 handed to the speaker: 1000 ms of audio"),
            ])
        for overlap_uids in ((0,), (1,), (3,), (0, 1, 3)):
            with self.subTest(overlap_uids=overlap_uids):
                # Other output is heard during the synthetic unscored prompts.
                overlapping = [event(plays[uid]["t0"] + 1,
                    f"request {900 + uid} piece 1 handed to the speaker: 1000 ms of audio")
                    for uid in overlap_uids]
                played = played_scoring.score_played(sorted(events + overlapping), plays, 0)
                self.assertEqual([(r["scene"], r["role"]) for r in played["unscored_utterances"]],
                                 [("warmup", "warmup"), ("C", "seed"), ("B", "call")])
                self.assertEqual([r["scene"] for r in played["lines"]], ["C", "B"])
                self.assertEqual(sum(r["lamp_spoke_over_it"] for r in played["unscored_utterances"]),
                                 len(overlap_uids))
                in_exposure = [uid for uid in overlap_uids if uid != 0]
                raw = result(played["lines"], events=[
                    {"kind": "repeat", "event_id": uid, "utterance_id": f"utterance-{uid}"}
                    for uid in in_exposure])
                raw.update(played)
                scored = bm.score(raw)
                self.assertTrue(scored["complete"])
                self.assertEqual(scored["total"], len(in_exposure))
                self.assertEqual(scored["rows"]["speaking_over_person"]["known_count"], len(in_exposure))
                self.assertEqual(scored["rows"]["repeat"]["observed_count"], len(in_exposure))
                for category in ("calls_not_answered", "wrong_answers", "late_answers"):
                    self.assertEqual(scored["rows"][category]["known_count"], 0)
                    self.assertEqual(scored["rows"][category]["unknown_count"], 0)
                self.assertEqual(scored["guards"]["ace_latency_s"], [1.0])
                for scene in ("B", "C"):
                    self.assertEqual(scored["guards"]["direct"][scene],
                                     {"n": 1, "direct": 1, "unknown_count": 0})


class ValidationTests(unittest.TestCase):
    def test_warmup_is_accepted_only_in_unscored_utterances(self):
        raw = result([line(0, "warmup")])
        raw["lines"][0]["scored"] = False
        with self.assertRaises(ValueError):
            bm.score(raw)
        raw = result()
        raw["unscored_utterances"] = [line(1, "warmup", overlap=None)]
        self.assertEqual(bm.score(raw)["rows"]["speaking_over_person"]["unknown_count"], 0)
        self.assertTrue(bm.score(raw)["complete"])
        raw["unscored_utterances"][0]["scene"] = "unexpected"
        with self.assertRaises(ValueError):
            bm.score(raw)

    def test_supplemental_events_cannot_associate_with_warmup(self):
        for kind in bm.MEASURED:
            event = {"kind": kind, "event_id": 1, "utterance_id": "warmup-0"}
            if kind == "reminder":
                event.update(over_talk=True, after_pause_s=0)
            raw = result(events=[event])
            raw["unscored_utterances"] = [line("warmup-0", "warmup", overlap=True)]
            with self.subTest(kind=kind), self.assertRaisesRegex(ValueError, "unmatched_event_utterance"):
                bm.score(raw)

    def test_closed_measured_envelope(self):
        for payload in (None, [], {}, {"events": [], "coverage": [], "text": "secret"},
                        {"events": [], "coverage": "repeat"},
                        {"events": [], "coverage": ["repeat", "repeat"]},
                        {"events": [], "coverage": ["anything"]},
                        {"events": {}, "coverage": []}):
            with self.subTest(payload=payload):
                raw = result()
                raw["measured_bad_moments"] = payload
                with self.assertRaises(ValueError):
                    bm.score(raw)

    def test_closed_events_and_strict_types(self):
        bad_events = [
            {"kind": "other", "event_id": 1},
            {"kind": "repeat", "event_id": True},
            {"kind": "repeat", "event_id": 1.0},
            {"kind": "repeat", "event_id": -1},
            {"kind": "repeat", "event_id": "1"},
            {"kind": "repeat", "event_id": 1, "text": "secret"},
            {"kind": "repeat", "event_id": 1, "utterance_id": 999},
            {"kind": "repeat", "event_id": 1, "utterance_id": False},
            {"kind": "repeat", "event_id": 1, "utterance_id": None},
            {"kind": "reminder", "event_id": 1},
            {"kind": "reminder", "event_id": 1, "over_talk": 1, "after_pause_s": 0},
            {"kind": "reminder", "event_id": 1, "over_talk": False, "after_pause_s": True},
            {"kind": "reminder", "event_id": 1, "over_talk": False, "after_pause_s": float("nan")},
            {"kind": "reminder", "event_id": 1, "over_talk": False, "after_pause_s": -1},
        ]
        for event in bad_events:
            with self.subTest(event=event), self.assertRaises(ValueError):
                bm.score(result(events=[event]))

    def test_conflicting_event_associations_rejected(self):
        raw = result(events=[{"kind": "repeat", "event_id": 0},
                             {"kind": "false_wake", "event_id": 0, "utterance_id": 0}])
        with self.assertRaises(ValueError):
            bm.score(raw)

    def test_conflicting_repeated_measurement_rejected(self):
        raw = result(events=[{"kind": "reminder", "event_id": 0, "over_talk": False, "after_pause_s": 0},
                             {"kind": "reminder", "event_id": 0, "over_talk": False, "after_pause_s": 20}])
        with self.assertRaises(ValueError):
            bm.score(raw)

    def test_conflicting_lines_or_labels_rejected(self):
        with self.assertRaises(ValueError):
            bm.score(result([line(0), line(0, outcome="held")]))
        raw = result()
        raw["answer_correctness"]["lines"].append({"utterance_id": 0, "verdict": "wrong"})
        with self.assertRaises(ValueError):
            bm.score(raw)

    def test_invalid_exposure_and_measurement_complete_rejected(self):
        for duration in (-1, True, "3600", float("nan"), float("inf")):
            with self.subTest(duration=duration), self.assertRaises(ValueError):
                bm.score(result(duration=duration))
        for complete in (1, None, "true"):
            raw = result()
            raw["measurement"]["complete"] = complete
            with self.assertRaises(ValueError):
                bm.score(raw)

    def test_invalid_line_types_are_not_coerced(self):
        for field, value in (("latency_s", True), ("latency_s", -1), ("latency_s", float("inf")),
                             ("lamp_spoke_over_it", 0), ("direct", 1), ("scene", "secret")):
            raw = result()
            raw["lines"][0][field] = value
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                bm.score(raw)


class CompareTests(unittest.TestCase):
    def test_complete_positive_hundredfold_and_keep(self):
        compared = bm.compare([block(100)], [block(1)])
        self.assertEqual(compared["status"], "defined")
        self.assertEqual(compared["ratio"], 100)
        self.assertTrue(compared["hundredfold"])
        self.assertTrue(compared["keep"])

    def test_zero_denominators_need_exposure(self):
        for base, new in ((0, 1), (1, 0), (0, 0)):
            compared = bm.compare([block(base)], [block(new)])
            self.assertEqual(compared["status"], "needs_exposure")
            self.assertEqual(compared["reason"], "zero_events")
            self.assertIsNone(compared["ratio"])
            self.assertIsNone(compared["hundredfold"])
        # #9784: none in the new arm gives a lower bound on the ratio, never a ratio
        compared = bm.compare([block(24)], [block(0)])
        base_rate = compared["baseline"]["total_per_hour"]
        self.assertAlmostEqual(compared["ratio_at_least"], base_rate / (bm.ZERO_UPPER * 3600 / compared["new"]["exposure_s"]))
        self.assertAlmostEqual(compared["hours_for_hundredfold"], 100 * bm.ZERO_UPPER / base_rate)
        self.assertNotIn("ratio_at_least", bm.compare([block(0)], [block(1)]))
        for duration in (0, 0.0):
            compared = bm.compare([block(100)], [block(1, duration)])
            self.assertEqual(compared["reason"], "missing_exposure")
            self.assertIsNone(compared["ratio"])

    def test_missing_exposure_and_zero_block_not_hidden_by_positive_other_block(self):
        raw = result(events=[{"kind": "repeat", "event_id": 1}])
        del raw["measurement"]
        compared = bm.compare([block(), block()], [bm.score(raw), block()])
        self.assertEqual(compared["reason"], "missing_exposure")
        compared = bm.compare([block(), block()], [block(duration=0), block()])
        self.assertEqual(compared["reason"], "missing_exposure")

    def test_unknown_blocks_never_get_dropped(self):
        unknown = bm.score(result(coverage=[]))
        compared = bm.compare([block(100), block(100)], [block(), unknown])
        self.assertEqual(compared["reason"], "unknown_coverage")
        self.assertIsNone(compared["ratio"])
        self.assertIsNone(compared["new"]["total"])

    def test_unmatched_blocks_missing_and_duplicate_ids(self):
        cases = [([], []), ([block()], []), ([block(), block()], [block()]),
                 ([block(block_id=1)], [block(block_id=2)]),
                 ([block(block_id=1)], [block()]),
                 ([block(block_id=1), block(block_id=1)], [block(block_id=1), block(block_id=1)]),
                 ([block(block_id=1), block(block_id=2)], [block(block_id=2), block(block_id=1)])]
        for base, new in cases:
            with self.subTest(base=len(base), new=len(new)):
                compared = bm.compare(base, new)
                self.assertEqual(compared["reason"], "unmatched_blocks")
                self.assertIsNone(compared["hundredfold"])

    def test_matching_explicit_block_ids(self):
        compared = bm.compare([block(10, block_id=7), block(10, block_id=8)],
                              [block(1, block_id=7), block(1, block_id=8)])
        self.assertEqual(compared["ratio"], 10)

    def test_exposure_weighting_not_mean_of_rates_or_ratios(self):
        compared = bm.compare([block(10, 3600), block(90, 360)],
                              [block(5, 360), block(5, 7200)])
        expected = (100 / 3960) / (10 / 7560)
        self.assertAlmostEqual(compared["ratio"], expected)
        self.assertAlmostEqual(compared["baseline"]["total_per_hour"], 100 * 3600 / 3960)
        self.assertAlmostEqual(compared["new"]["total_per_hour"], 10 * 3600 / 7560)

    def test_direct_rate_guard_each_scene_blocks_keep(self):
        for scene in bm.SCENES:
            base = [line(i, scene) for i in range(20)]
            new = [line(i, scene, "held" if i < 2 else "answered") for i in range(20)]
            compared = bm.compare([block(1000, lines=base)], [block(1, lines=new)])
            with self.subTest(scene=scene):
                self.assertEqual(compared["reason"], "regression")
                self.assertTrue(compared["hundredfold"])
                self.assertFalse(compared["keep"])
                self.assertTrue(compared["guards"]["direct"][scene]["regression"])

    def test_exact_five_percentage_points_is_allowed(self):
        base = [line(i) for i in range(20)]
        new = [line(i, outcome="held" if i == 0 else "answered") for i in range(20)]
        compared = bm.compare([block(100, lines=base)], [block(1, lines=new)])
        self.assertTrue(compared["keep"])
        self.assertFalse(compared["guards"]["direct"]["A"]["regression"])

    def test_latency_p50_guard_threshold(self):
        for latency, blocked in ((1.2, False), (1.2000000000001, True), (1.2001, True)):
            compared = bm.compare([block(100)], [block(1, lines=[line(latency=latency)])])
            self.assertEqual(compared["keep"], not blocked)
            self.assertEqual(compared["guards"]["ace_p50"]["regression"], blocked)

    def test_guard_uses_pooled_samples_not_medians_or_percentages(self):
        base = [block(100, lines=[line(0, latency=0)]),
                block(100, lines=[line(i, latency=1) for i in range(9)])]
        new = [block(1, lines=[line(0, latency=2)]),
               block(1, lines=[line(i, latency=1) for i in range(9)])]
        compared = bm.compare(base, new)
        self.assertEqual(compared["guards"]["ace_p50"]["increase_s"], 0)
        self.assertTrue(compared["keep"])

    def test_direct_guards_pool_counts_across_unequal_blocks(self):
        many = [line(i) for i in range(99)]
        base = [block(100), block(100, lines=many)]
        new = [block(1, lines=[line(outcome="held")]), block(1, lines=many)]
        compared = bm.compare(base, new)
        self.assertAlmostEqual(compared["guards"]["direct"]["A"]["loss_pp"], 1)
        self.assertTrue(compared["keep"])

    def test_regression_does_not_hide_another_unknown_guard(self):
        # B regresses, but neither arm has an ACE latency sample to establish
        # the latency guard, despite matching scored opportunity counts.
        base = [line(i, "B") for i in range(10)] + [line(10, "A", outcome="held")]
        new = [line(i, "B", outcome="held" if i == 0 else "answered") for i in range(10)]
        new.append(line(10, "A", outcome="held"))
        compared = bm.compare([block(1000, lines=base)], [block(1, lines=new)])
        self.assertEqual(compared["reason"], "unknown_guard")
        self.assertTrue(compared["guards"]["direct"]["B"]["regression"])
        self.assertIsNone(compared["hundredfold"])
        self.assertIsNone(compared["keep"])

    def test_missing_guard_scene_has_unmatched_opportunities(self):
        compared = bm.compare([block(lines=[line(0, "A")])], [block(lines=[line(0, "B")])])
        self.assertEqual(compared["reason"], "unmatched_opportunities")
        self.assertIsNone(compared["keep"])
        self.assertIsNone(compared["ratio"])

    def test_skipped_chain_c10_vs_c5_withholds_comparison(self):
        for scene in ("C", "A", "B", "E"):
            base = block(100, lines=[line(i, scene) for i in range(10)])
            new = block(1, lines=[line(i, scene) for i in range(5)])
            with self.subTest(scene=scene):
                self.assertTrue(base["complete"] and new["complete"])
                self.assertEqual(base["guards"]["direct"][scene]["direct"], 10)
                self.assertEqual(new["guards"]["direct"][scene]["direct"], 5)
                compared = bm.compare([base], [new])
                self.assertEqual(compared["status"], "undefined")
                self.assertEqual(compared["reason"], "unmatched_opportunities")
                for key in ("ratio", "hundredfold", "keep"):
                    self.assertIsNone(compared[key])

    def test_opportunity_counts_must_match_each_pair_not_just_pooled(self):
        ten = [line(i, "C") for i in range(10)]
        five = [line(i, "C") for i in range(5)]
        compared = bm.compare([block(100, lines=ten), block(100, lines=five)],
                              [block(1, lines=five), block(1, lines=ten)])
        self.assertEqual(compared["reason"], "unmatched_opportunities")
        self.assertIsNone(compared["hundredfold"])
        self.assertIsNone(compared["keep"])

    def test_equal_or_worse_rate_is_not_kept(self):
        for count in (1, 2):
            compared = bm.compare([block(1)], [block(count)])
            self.assertFalse(compared["keep"])
            self.assertFalse(compared["hundredfold"])


if __name__ == "__main__":
    unittest.main()
