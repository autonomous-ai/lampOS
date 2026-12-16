"""Synthetic, offline checks of producer grammar and conservative association."""
import itertools
import json
import unittest

import reminder_timing as timing


BOOT, STORE = "a" * 32, "b" * 32


class Unit(str):
    def __new__(cls, name, boot=BOOT, pid="42"):
        value = super().__new__(cls, name)
        value.boot, value.pid = boot, pid
        return value


def due(*, ident=1, delivery=1, due_ms=10000, found=10100, store=STORE,
        boot=BOOT, ts=None, why="new"):
    return (found / 1000 if ts is None else ts, Unit("lamp-schedule", boot, "5"),
            f"schedule: reminder due store={store} id={ident} delivery={delivery} "
            f"due_unix_ms={due_ms} found_unix_ms={found} why={why}")


def turn(*, ident=1, delivery=1, attempt=1, began=20000, ended=21000,
         outcome="said", store=STORE, boot=BOOT, pid="42", ts=None):
    return (ended / 1000 if ts is None else ts, Unit("lamp-voice", boot, pid),
            f"lamp-voice: reminder turn store={store} id={ident} delivery={delivery} "
            f"attempt={attempt} started_unix_ms={'none' if began is None else began} "
            f"ended_unix_ms={ended} outcome={outcome}")


def score(events, plays=(), **kwargs):
    options = dict(start=0, end=200, pause_start=15)
    options.update(kwargs)
    return timing.score(events, plays, options.pop("offset", 0), **options)


def continuity(**kwargs):
    result = dict(boot=BOOT, pid="42", start=0, end=200, complete=True)
    result.update(kwargs)
    return result


class GrammarTests(unittest.TestCase):
    def test_exact_grammar_and_provenance(self):
        for event in (due(), turn(), turn(began=None, outcome="dropped")):
            _, unit, message = event
            self.assertIsNotNone(timing.parse_event(unit, message))
            self.assertEqual(timing.canonical(unit, message), message)
            for altered in (message + " ", message + " text=private", message + "\n",
                            message.replace(" id=1", " id=01"), message.replace(STORE, STORE.upper())):
                self.assertIsNone(timing.parse_event(unit, altered))
                self.assertEqual(timing.canonical(unit, altered), timing.INVALID_TIMING[unit])
            self.assertIsNone(timing.parse_event("lamp-actions", message))
            self.assertIsNone(timing.parse_event(str(unit) + ".service", message))

    def test_invalid_markers_are_private_idempotent_and_require_provenance(self):
        for _, unit, message in (due(), turn()):
            malformed = message + " private reminder text"
            marker = timing.canonical(unit, malformed)
            self.assertEqual(marker, timing.INVALID_TIMING[unit])
            self.assertEqual(timing.canonical(unit, marker), marker)
            self.assertNotIn("private", marker)
            self.assertIsNone(timing.parse_event(unit, marker))
            for wrong_unit in ("lamp-actions", str(unit) + ".service",
                               "lamp-voice" if unit == "lamp-schedule" else "lamp-schedule"):
                self.assertIsNone(timing.canonical(wrong_unit, malformed))
                self.assertIsNone(timing.canonical(wrong_unit, marker))

    def test_integer_bounds(self):
        self.assertIsNotNone(timing.parse_event(*due(ident=timing.U64, due_ms=timing.I64_MIN,
                                                   found=timing.I64_MAX)[1:]))
        self.assertIsNotNone(timing.parse_event(*turn(began=timing.U64, ended=timing.U64)[1:]))
        self.assertIsNotNone(timing.parse_event(*due(ident=0, delivery=0)[1:]))
        for event in (due(ident=timing.U64 + 1), due(delivery=-1),
                      due(due_ms=timing.I64_MIN - 1), due(found=timing.I64_MAX + 1),
                      turn(attempt=timing.U64 + 1), turn(began=-1), turn(ended=timing.U64 + 1)):
            self.assertIsNone(timing.parse_event(*event[1:]))

    def test_ordering_and_audio_proof(self):
        for event in (due(found=9999), turn(began=22000), turn(began=None),
                      turn(began=None, outcome="rung"), turn(outcome="heard")):
            self.assertIsNone(timing.parse_event(*event[1:]))

    def test_legacy_is_fixed_and_unjoined(self):
        message = ("schedule: timer id 1 delivery 1 dropped, too late to mean anything "
                   "(late_by_ms 66240000); it is not said")
        self.assertEqual(timing.parse_event("lamp-schedule", message)["kind"], "legacy_drop")
        self.assertEqual(timing.canonical("lamp-schedule", message), message)
        result = score([due(), (30, Unit("lamp-schedule"), message)])
        self.assertGreater(result["unknown_count"], 0)
        self.assertIsNone(result["occurrences"][0]["bad"])
        self.assertIsNone(timing.canonical("lamp-schedule", message + " private"))


class AssociationTests(unittest.TestCase):
    def test_mixed_legacy_debug_and_timing_closes_but_legacy_alone_is_unknown(self):
        legacy = [(12, Unit("lamp-voice"),
                   "lamp-voice schedule-consumer: reminder id 1 delivery 1: "
                   "due, offered to the voice (attempt 1)"),
                  (21, Unit("lamp-voice"),
                   "lamp-voice schedule-consumer: reminder id 1 delivery 1: "
                   "said; its completion is kept, to be acknowledged")]
        self.assertEqual(score([due(), turn()] + legacy), score([due(), turn()]))
        self.assertFalse(score(legacy)["complete"])
        self.assertGreater(score(legacy)["unknown_count"], 0)

    def test_sanitized_invalid_timing_keeps_coverage_unknown(self):
        for _, unit, message in (due(), turn()):
            marker = timing.canonical(unit, message + " private reminder text")
            result = score([due(), turn(), (30, unit, marker)])
            self.assertFalse(result["complete"])
            self.assertEqual(result["unknown_count"], 1)
            self.assertIsNone(result["rate_per_hour"])
            self.assertNotIn("private", json.dumps(result))

    def test_empty_and_no_spoken_are_unknown(self):
        for events in ([], [due()], [turn()]):
            result = score(events)
            self.assertFalse(result["complete"])
            self.assertGreater(result["unknown_count"], 0)
            self.assertEqual(result["count"], 0)
            self.assertIsNone(result["rate_per_hour"])

    def test_on_time_and_late(self):
        result = score([due(), turn()])
        row = result["occurrences"][0]
        self.assertTrue(result["complete"])
        self.assertEqual(result["rate_per_hour"], 0)
        self.assertEqual((row["after_pause_s"], row["due_to_speech_s"]), (5, 10))
        self.assertIs(row["bad"], False)
        late = score([due(), turn(began=26000, ended=27000)])
        self.assertEqual(late["count"], 1)
        self.assertEqual(late["rate_per_hour"], 18)

    def test_all_non_said_outcomes_stay_pending(self):
        for outcome in ("dropped", "replaced", "rung"):
            result = score([due(), turn(outcome=outcome)], continuity=continuity())
            row = result["occurrences"][0]
            self.assertEqual(row["outcomes"]["said"], 0)
            self.assertIsNone(row["after_pause_s"])
            self.assertFalse(row["missed"])
            self.assertFalse(result["complete"])

    def test_retry_retains_all_audio(self):
        for outcome in ("replaced", "dropped", "rung"):
            events = [due(), turn(began=12000, ended=13000, outcome=outcome),
                      turn(attempt=2)]
            result = score(events, [{"t0": 12.1, "t1": 12.9}])
            row = result["occurrences"][0]
            self.assertEqual(row["attempt_count"], 2)
            self.assertTrue(row["over_talk"])
            self.assertEqual(row["after_pause_s"], 5)
            self.assertEqual(result["count"], 1)
            self.assertTrue(result["complete"])

    def test_retries_without_audio_and_shuffled_logs(self):
        events = [turn(attempt=2), turn(began=None, ended=13000, outcome="dropped"), due()]
        self.assertTrue(score(events)["complete"])

    def test_same_boot_pid_changes_do_not_split_settled_identity(self):
        events = [due(), turn(began=None, ended=13000, outcome="dropped", pid="41"), turn(attempt=2)]
        self.assertTrue(score(events)["complete"])

    def test_identity_mismatches_do_not_join(self):
        for kwargs in (dict(boot="c" * 32), dict(store="d" * 32), dict(delivery=2), dict(ident=2)):
            result = score([due(), turn(**kwargs)])
            self.assertEqual(len(result["occurrences"]), 2)
            self.assertFalse(result["complete"])
            self.assertEqual(result["count"], 0)

    def test_changed_boot_or_store_invalidates_even_separately_joined_pairs(self):
        for kwargs in (dict(boot="c" * 32), dict(store="d" * 32)):
            result = score([due(), turn(), due(ident=2, **kwargs), turn(ident=2, **kwargs)])
            self.assertTrue(all(row["bad"] is None for row in result["occurrences"]))

    def test_deliveries_are_separate_occurrences(self):
        result = score([due(), turn(), due(delivery=2), turn(delivery=2)])
        self.assertEqual(len(result["occurrences"]), 2)
        self.assertTrue(result["complete"])

    def test_missing_and_malformed_boot_never_join(self):
        for boot in (None, "private words", BOOT.upper()):
            result = score([due(boot=boot), turn(boot=boot)])
            self.assertFalse(result["complete"])
            self.assertIsNone(result["occurrences"][0]["boot"])

    def test_duplicates_dedup_and_conflicts_invalidate(self):
        duplicate = list(turn())
        duplicate[0] += .1
        result = score([due(), due(), turn(), tuple(duplicate)])
        self.assertTrue(result["complete"])
        self.assertEqual(result["occurrences"][0]["attempt_count"], 1)
        for extra in (due(found=10200), due(due_ms=9999), turn(ended=22000), turn(outcome="dropped")):
            result = score([due(), turn(), extra])
            self.assertFalse(result["complete"])
            self.assertEqual(result["occurrences"][0]["reason"], "conflicting_event")

    def test_anchor_is_exact(self):
        anchor = dict(id=1, delivery=1, due_unix_ms=10000)
        self.assertTrue(score([due(), turn()], expected=anchor)["complete"])
        for key in anchor:
            wrong = dict(anchor)
            wrong[key] += 1
            self.assertFalse(score([due(), turn()], expected=wrong)["complete"])

    def test_invalid_sequence_and_capture_boundary(self):
        examples = ([due(), turn(began=10000)],
                    [due(), turn(began=199000, ended=201000, ts=199.9)],
                    [due(), turn(), turn(attempt=2, began=19000, ended=22000)],
                    [due(due_ms=0), turn()],
                    [due(), turn(ended=200000)],
                    [due(found=201000, ts=20), turn()])
        for events in examples:
            self.assertFalse(score(events)["complete"])

    def test_incomplete_keeps_known_bad_lower_bound(self):
        self.assertFalse(score([due(), turn()], complete=False)["complete"])
        result = score([due(), turn(began=30000, ended=31000)], complete=False)
        self.assertEqual(result["count"], 1)
        self.assertFalse(result["complete"])
        self.assertIsNone(result["rate_per_hour"])

    def test_privacy(self):
        secret = "private reminder text"
        events = [due(), turn(), (30, Unit("lamp-voice"), turn()[2] + " " + secret),
                  (31, Unit("lamp-voice"), secret)]
        result = score(events)
        self.assertNotIn(secret, json.dumps(result, allow_nan=False))
        self.assertFalse(result["complete"])


class OccurrenceTests(unittest.TestCase):
    def test_all_why_values_are_exact(self):
        for why in ("new", "next", "start"):
            self.assertEqual(timing.parse_event(*due(why=why)[1:])["why"], why)
        for why in ("", "New", "restart", "new extra"):
            self.assertIsNone(timing.parse_event(*due(why=why)[1:]))

    def test_old_grammar_is_unknown_even_after_sanitizing(self):
        old = (11, Unit("lamp-schedule"),
               f"schedule: reminder due store={STORE} id=1 delivery=1 "
               "due_unix_ms=10000 published_unix_ms=10100")
        self.assertIsNone(timing.parse_event(*old[1:]))
        sanitized = (old[0], old[1], timing.canonical(*old[1:]))
        for record in (old, sanitized):
            result = score([due(), record], continuity=continuity())
            self.assertEqual(result["count"], 0)
            self.assertFalse(result["complete"])
            self.assertFalse(any(row["missed"] for row in result["occurrences"]))

    def test_repeated_start_is_one_occurrence_and_no_extra_obligation(self):
        events = [due(), due(why="start", found=12000),
                  due(why="start", found=18000), turn()]
        expected = score([due(), turn()])
        for records in itertools.permutations(events):
            self.assertEqual(score(records), expected)

    def test_future_start_does_not_change_older_turn_attribution(self):
        events = [due(), turn(), due(why="start", found=30000)]
        self.assertEqual(score(events), score([due(), turn()]))

    def test_repeated_start_cannot_reset_first_found_deadline(self):
        for why in ("new", "next"):
            events = [due(why=why), due(why="start", found=130000)]
            result = score(events, end=136, continuity=continuity())
            self.assertEqual(result["count"], 1)
            self.assertTrue(result["complete"])
            self.assertTrue(result["occurrences"][0]["missed"])

    def test_start_alone_can_close_said_but_cannot_prove_missing(self):
        self.assertTrue(score([due(why="start"), turn()])["complete"])
        for records in ([due(why="start")],
                        [due(why="start"), due(why="start", found=50000)]):
            result = score(records, continuity=continuity())
            self.assertEqual(len(result["occurrences"]), 1)
            self.assertEqual(result["unknown_count"], 1)
            self.assertEqual(result["count"], 0)
            self.assertEqual(result["occurrences"][0]["reason"], "unknown_prior_lifetime")

    def test_next_same_delivery_joins_turns_before_and_after(self):
        events = [due(), turn(), due(due_ms=30000, found=30100, why="next"),
                  turn(attempt=2, began=32000, ended=33000),
                  due(due_ms=30000, found=40000, why="start")]
        expected = score(events)
        self.assertTrue(expected["complete"])
        rows = expected["occurrences"]
        self.assertEqual([r["due_unix_ms"] for r in rows], [10000, 30000])
        self.assertEqual([r["due_to_speech_s"] for r in rows], [10, 2])
        self.assertEqual([r["attempt_count"] for r in rows], [1, 1])
        for records in itertools.permutations(events):
            self.assertEqual(score(records), expected)
        for due_ms in (10000, 30000):
            self.assertTrue(score(events, expected=dict(
                id=1, delivery=1, due_unix_ms=due_ms))["complete"])
        self.assertFalse(score(events, expected=dict(
            id=1, delivery=1, due_unix_ms=20000))["complete"])

    def test_start_boundary_wins_over_end_boundary_for_audio(self):
        events = [due(), due(due_ms=30000, found=30100, why="next"),
                  turn(began=29000, ended=32000)]
        rows = score(events)["occurrences"]
        self.assertEqual([r["attempt_count"] for r in rows], [1, 0])
        self.assertEqual(rows[0]["due_to_speech_s"], 19)

    def test_none_start_replaced_uses_ended_boundary_inclusive(self):
        for ended, counts in ((30099, [1, 0]), (30100, [0, 1]), (30101, [0, 1])):
            events = [due(), due(due_ms=30000, found=30100, why="next"),
                      turn(began=None, ended=ended, outcome="replaced")]
            result = score(events, end=150, continuity=continuity())
            self.assertEqual([r["attempt_count"] for r in result["occurrences"]], counts)
            self.assertEqual(result["count"], 0)
            self.assertFalse(result["complete"])

    def test_no_timestamp_nearest_join_or_false_miss(self):
        # The next due record is closer to this turn, but still in its future.
        events = [due(), due(due_ms=30000, found=30100, why="next"),
                  turn(began=30099, ended=32000)]
        self.assertEqual([r["attempt_count"] for r in score(events)["occurrences"]], [1, 0])
        # With no preceding due record, do not invent an association or a miss.
        events = [due(), turn(began=10099, ended=12000)]
        result = score(events, continuity=continuity())
        self.assertEqual(result["count"], 0)
        self.assertFalse(result["complete"])
        self.assertTrue(all(not r["missed"] for r in result["occurrences"]))

    def test_replaced_occurrence_never_becomes_false_missing(self):
        events = [due(), due(due_ms=30000, found=30100, why="next")]
        result = score(events, end=150, continuity=continuity())
        first = result["occurrences"][0]
        self.assertEqual((first["status"], first["reason"]), ("unknown", "replaced_by_next"))
        self.assertIsNone(first["bad"])
        self.assertEqual(result["count"], 0)
        # Only the current occurrence can exceed its own no-turn deadline.
        result = score(events, continuity=continuity())
        self.assertEqual([r["missed"] for r in result["occurrences"]], [False, True])
        self.assertEqual(result["count"], 1)
        self.assertFalse(result["complete"])

    def test_replacement_after_old_deadline_still_is_not_a_miss(self):
        events = [due(), due(due_ms=140000, found=140100, why="next")]
        result = score(events, continuity=continuity())
        self.assertEqual(result["count"], 0)
        self.assertEqual(result["occurrences"][0]["reason"], "replaced_by_next")

    def test_replaced_occurrence_keeps_attributable_said_or_definite_overlap(self):
        for outcome in ("said", "rung", "replaced", "dropped"):
            events = [due(), turn(outcome=outcome),
                      due(due_ms=30000, found=30100, why="next")]
            result = score(events, [{"t0": 20.2, "t1": 20.8}], end=150,
                           continuity=continuity())
            self.assertEqual(result["count"], 1)
            self.assertEqual(result["occurrences"][0]["reason"], "over_talk")
            self.assertFalse(result["occurrences"][0]["missed"])
        events = [due(), turn(began=26000, ended=27000),
                  due(due_ms=30000, found=30100, why="next")]
        self.assertEqual(score(events)["occurrences"][0]["reason"], "late_speech")

    def test_conflicting_why_order_and_times_remain_unknown(self):
        examples = [
            [due(), due(why="new", found=12000)],
            [due(), due(why="next", found=12000)],
            [due(why="start"), due(why="new", found=12000)],
            [due(), due(due_ms=30000, found=30100, why="new")],
            [due(), due(due_ms=9000, found=30100, why="next")],
            [due(), due(due_ms=10001, found=10100, why="next")],
            [due(), due(due_ms=30000, found=30100, why="next"),
             due(why="start", found=40000)],
        ]
        for events in examples:
            for records in (events, list(reversed(events))):
                result = score(records + [turn()], continuity=continuity())
                self.assertEqual(result["count"], 0)
                self.assertFalse(result["complete"])
                self.assertTrue(all(r["reason"] == "conflicting_event"
                                    for r in result["occurrences"]))

    def test_same_time_start_same_due_does_not_create_ambiguity(self):
        self.assertEqual(score([due(), due(why="start"), turn()]), score([due(), turn()]))

    def test_conflicting_attempt_cannot_be_counted_twice_across_occurrences(self):
        # prepare/retry consumes the ledger's monotonically increasing attempt;
        # two different settlements with the same attempt are contradictory.
        events = [due(), turn(), due(due_ms=30000, found=30100, why="next"),
                  turn(began=32000, ended=33000)]
        result = score(events)
        self.assertEqual(result["count"], 0)
        self.assertTrue(all(r["reason"] == "conflicting_event" for r in result["occurrences"]))

    def test_duplicate_next_and_turn_records_do_not_add_attempts(self):
        next_due = due(due_ms=30000, found=30100, why="next")
        next_turn = turn(attempt=2, began=32000, ended=33000)
        events = [due(), turn(), next_due, next_turn]
        self.assertEqual(score(events * 2 + [next_due, next_turn]), score(events))

    def test_conflicting_attempt_only_invalidates_its_occurrence(self):
        events = [due(), turn(), due(due_ms=30000, found=30100, why="next"),
                  turn(attempt=2, began=32000, ended=33000),
                  turn(attempt=2, began=32000, ended=34000)]
        rows = score(events)["occurrences"]
        self.assertEqual(rows[0]["status"], "ok")
        self.assertEqual(rows[1]["reason"], "conflicting_event")
        self.assertEqual([r["attempt_count"] for r in rows], [1, 1])

    def test_repeated_start_across_boots_is_unknown(self):
        events = [due(), turn(), due(why="start", found=30000, boot="c" * 32)]
        result = score(events, continuity=continuity())
        self.assertEqual(result["count"], 0)
        self.assertTrue(all(r["reason"] == "changed_boot_or_store" for r in result["occurrences"]))


class TimingTests(unittest.TestCase):
    def test_threshold_uncertainty(self):
        for began, bad in ((24998, False), (24999, None), (25000, None), (25001, None), (25002, True)):
            row = score([due(), turn(began=began, ended=27000)])["occurrences"][0]
            self.assertIs(row["bad"], bad)

    def test_overlap_uncertainty_and_offset(self):
        # Lamp audio begins at 20; Mac play endpoints translate by +10.
        for right, overlap in ((9.998, False), (9.999, None), (10, None), (10.001, None), (10.002, True)):
            row = score([due(), turn()], [{"t0": 9, "t1": right}], offset=10)["occurrences"][0]
            self.assertIs(row["over_talk"], overlap)
        row = score([due(), turn()], [{"t0": 20.5, "t1": 22}])["occurrences"][0]
        self.assertTrue(row["over_talk"])

    def test_first_said_and_delay_clamp(self):
        row = score([due(), turn(), turn(attempt=2, began=30000, ended=31000)],
                    pause_start=22)["occurrences"][0]
        self.assertEqual(row["after_pause_s"], 0)

    def test_zero_uncertainty_strict_threshold_still_boundary(self):
        self.assertIsNone(score([due(), turn(began=25000, ended=26000)], uncertainty=0)
                          ["occurrences"][0]["bad"])


class MissedTests(unittest.TestCase):
    def test_deadline_below_at_uncertainty_and_after(self):
        # First found 10.1 + cap 120 + evaluation margin 5 = 135.1.
        for end, missed in ((135.099, False), (135.1, False), (135.101, False), (135.102, True)):
            result = score([due()], end=end, continuity=continuity())
            row = result["occurrences"][0]
            self.assertIs(row["missed"], missed)
            self.assertEqual(result["count"], int(missed))
            self.assertEqual(result["complete"], missed)
            self.assertIsNone(row["after_pause_s"])
            self.assertIsNone(row["over_talk"])
            if missed:
                self.assertEqual(row["status"], "missed")

    def test_requires_complete_matching_continuity(self):
        for proof in (None, {"complete": False}, continuity(complete=False), continuity(start=11),
                      continuity(end=135), continuity(boot="c" * 32)):
            self.assertFalse(score([due()], continuity=proof)["occurrences"][0]["missed"])
        self.assertFalse(score([due()], continuity=continuity(), complete=False)
                         ["occurrences"][0]["missed"])

    def test_any_voice_pid_or_boot_change_blocks_miss(self):
        for unit in (Unit("lamp-voice", pid="43"), Unit("lamp-voice", boot="c" * 32),
                     Unit("lamp-voice", pid=None), Unit("lamp-voice", boot=None)):
            for ts in (10.1, 40, 135.1):
                events = [due(), (ts, unit, "unrelated diagnostic")]
                self.assertFalse(score(events, continuity=continuity())["occurrences"][0]["missed"])
            for ts in (5, 10.099, 135.101, 150):
                events = [due(), (ts, unit, "unrelated diagnostic")]
                self.assertTrue(score(events, continuity=continuity())["occurrences"][0]["missed"])
        self.assertTrue(score([due(), (40, Unit("lamp-voice"), "unrelated diagnostic")],
                              continuity=continuity())["occurrences"][0]["missed"])

    def test_found_not_due_controls_deadline(self):
        self.assertFalse(score([due(found=30000)], end=150, continuity=continuity())
                         ["occurrences"][0]["missed"])

    def test_malformed_turn_or_missing_anchor_cannot_prove_miss(self):
        malformed = (30, Unit("lamp-voice"), turn()[2] + " unexpected")
        self.assertFalse(score([due(), malformed], continuity=continuity())
                         ["occurrences"][0]["missed"])
        sanitized = (malformed[0], malformed[1], timing.canonical(*malformed[1:]))
        result = score([due(), sanitized], continuity=continuity())
        self.assertFalse(result["occurrences"][0]["missed"])
        self.assertEqual(result["count"], 0)
        self.assertFalse(result["complete"])
        result = score([due()], continuity=continuity(),
                       expected=dict(id=2, delivery=1, due_unix_ms=10000))
        self.assertFalse(result["occurrences"][0]["missed"])


class ConfigurationTests(unittest.TestCase):
    def test_bad_config_has_fixed_error(self):
        for kwargs in (dict(end=-1), dict(uncertainty=-1), dict(offset=float("nan")),
                       dict(pause_start=201), dict(complete=1), dict(expected={"secret": "private"}),
                       dict(continuity={"private": "secret"})):
            with self.assertRaises(ValueError) as error:
                score([], **kwargs)
            self.assertNotIn("private", str(error.exception))
        for plays in ([{}], [{"t0": 3, "t1": 2}], [{"t0": 0, "t1": float("inf")}]):
            with self.assertRaises(ValueError):
                score([], plays)


if __name__ == "__main__":
    unittest.main()
