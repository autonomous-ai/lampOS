import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import evaluation
import score


def event(t, message, pid="1"):
    return t, evaluation.Unit("lamp-voice", pid), "lamp-voice second: " + message


def request(q, began, heard, verdict="answered", audio=None, words=5, pid="1"):
    result = [event(began, f"request {q}: memory scope the room's: counts only", pid),
              event(heard, f"request {q} heard {words} words, the last 100 ms after the line ended", pid)]
    if verdict:
        label = "played: lamp-name heard" if verdict == "answered" else "held back: hold"
        result.append(event(heard + .1, f"request {q}: its answer is {label}", pid))
    if audio is not None:
        result.append(event(audio, f"request {q} piece 1 handed to the speaker: 1000 ms of audio", pid))
    return result


def play(i, a, b, scene="A", **extra):
    return {"scene": scene, "i": i, "t0": a, "t1": b, **extra}


class AttributionTests(unittest.TestCase):
    def score(self, events, plays):
        return score.score_played(events, plays, 0)

    def test_diagnostics_do_not_create_requests(self):
        events = [event(100, "chat request 70000 bytes, 2 messages, 1 tools"),
                  event(100, "the lamp looked: a picture of 900 bytes went with request 7")]
        self.assertEqual(score.requests(events), {})

    def test_a_carried_line_let_out_over_the_hold_is_answered(self):
        # #10671: the voice writes no played/held line for this carry; its fixed let-out line is the verdict.
        for why in ("said by a called name held with the look", "after a called name held with the look, within the call's carry"):
            events = [event(100, "request 196 heard 7 words, the last 900 ms after the line ended"),
                      event(100.1, f"request 196: {why}: the call's line, let out (LAMP_NAME_ALONE_LOOKS)")]
            q = next(iter(evaluation.requests(events).values()))
            with self.subTest(why=why):
                self.assertEqual(q["verdicts"][0][1:], ("answered", "call"))
                self.assertEqual(evaluation._verdict([q])[0], "answered")
        events = [event(100, "request 5 heard 7 words"), event(100.1, "request 5: the call's line, let out (LAMP_NAME_ALONE_LOOKS)")]
        self.assertEqual(evaluation._verdict(list(evaluation.requests(events).values()))[0], "unknown")

    def test_wrong_unit_and_unanchored_grammar_are_rejected(self):
        events = [(100, "lamp-actions", "lamp-voice second: request 1 heard 5 words"),
                  event(101, "diagnostic request 2 heard 5 words")]
        self.assertFalse(score.requests(events))

    def test_epoch_separates_reused_ids(self):
        events = request(1, 101, 102, "held", pid="1") + request(1, 111, 112, pid="2")
        reqs = score.requests(events)
        self.assertEqual(len(reqs), 2)
        out = self.score(events, [play(0, 100, 104), play(1, 110, 114)])
        self.assertEqual([r["outcome"] for r in out["lines"]], ["held", "answered"])
        self.assertEqual(len({r["request_epoch"] for r in out["ownership"]}), 2)

    def test_parser_keeps_pid_without_breaking_tuple_api(self):
        events = score.parse(["1796000000.1 host lamp-voice[42]: lamp-voice second: request 1 heard 5 words"])
        t, unit, msg = events[0]
        self.assertEqual(unit, "lamp-voice")
        self.assertEqual(unit.pid, "42")
        self.assertEqual(t, 1796000000.1)

    def test_request_before_next_start_stays_with_previous(self):
        out = self.score(request(1, 110.5, 110.6, audio=110.9), [play(0, 100, 110), play(1, 111, 114)])
        self.assertEqual([r["outcome"] for r in out["lines"]], ["answered", "not heard"])
        self.assertEqual(out["ownership"][0]["owner"], 0)

    def test_no_point_two_second_shift(self):
        out = self.score(request(1, 110.9, 111.1), [play(0, 100, 110), play(1, 111, 114)])
        self.assertEqual(out["ownership"][0]["owner"], 0)

    def test_next_play_is_not_borrowed(self):
        out = self.score(request(1, 105, 106, "held") + request(2, 111.1, 112),
                         [play(0, 100, 110), play(1, 111, 114)])
        self.assertEqual([r["outcome"] for r in out["lines"]], ["held", "answered"])
        self.assertEqual([r["owner"] for r in out["ownership"]], [0, 1])

    def test_boundary_is_unknown(self):
        # Play 0 still sounds at the boundary, so its words cannot be told apart.
        out = self.score(request(1, 111, 112), [play(0, 100, 111), play(1, 111, 114)])
        self.assertIsNone(out["ownership"][0]["owner"])
        self.assertEqual(out["ownership"][0]["status"], "unknown")

    def test_rounding_before_boundary_marks_both_possible_owners(self):
        out = self.score(request(1, 110.9995, 112), [play(0, 100, 111), play(1, 111, 114)])
        self.assertEqual(out["ownership"][0]["possible"], [0, 1])
        self.assertEqual([r["outcome"] for r in out["lines"]], ["unknown", "unknown"])

    def test_boundary_start_owned_by_words_heard_in_the_only_sounding_play(self):
        # #9784: play-at timing (0.42 s) puts a start 0.35 s after t0 inside the boundary; its words ended
        # after play 1 surely began and play 0 had long ended, so play 1 owns it.
        out = score.score_played(request(1, 111.35, 115), [play(0, 100, 105), play(1, 111, 114)], 0,
                                 uncertainty=.42)
        self.assertEqual(out["ownership"][0]["owner"], 1)
        self.assertEqual(out["ownership"][0]["reason"], "request_heard_in_play")
        self.assertEqual([r["outcome"] for r in out["lines"]], ["not heard", "answered"])

    def test_boundary_start_without_a_heard_line_stays_unknown(self):
        events = request(1, 111.35, 115)
        events = [e for e in events if "heard" not in e[2] or "answer" in e[2]]
        out = score.score_played(events, [play(0, 100, 105), play(1, 111, 114)], 0, uncertainty=.42)
        self.assertEqual(out["ownership"][0]["reason"], "play_boundary")
        self.assertEqual(out["lines"][1]["outcome"], "unknown")

    def test_zero_word_request_with_no_verdict_is_not_heard(self):
        # #9784: stable ends a 0-word request with no verdict and no audio: nothing was answered.
        out = self.score(request(1, 101, 104, verdict=None, words=0), [play(0, 100, 103, "D")])
        self.assertEqual(out["lines"][0]["outcome"], "not heard")
        out = self.score(request(1, 101, 104, verdict=None, words=0) + request(2, 101.5, 104),
                         [play(0, 100, 103, "D")])
        self.assertEqual(out["lines"][0]["outcome"], "answered")

    def test_overlapping_plays_are_unknown(self):
        out = self.score(request(1, 107, 108), [play(0, 100, 110), play(1, 105, 109)])
        self.assertEqual(out["ownership"][0]["reason"], "overlapping_plays")
        self.assertTrue(all(r["outcome"] == "unknown" for r in out["lines"]))

    def test_old_c_seed_gap_is_unknown(self):
        out = self.score(request(2, 110.5, 112), [play(0, 100, 110), play(0, 120, 124, "C")])
        self.assertEqual(out["ownership"][0]["reason"], "unrecorded_seed")
        self.assertFalse(out["lines"][0]["direct"])

    def test_recorded_c_seed_owns_its_request_but_is_not_a_row(self):
        out = self.score(request(1, 111, 112), [play(0, 100, 105),
                         play(0, 110, 114, "C", role="seed", scored=False),
                         play(0, 120, 124, "C", role="line", scored=True)])
        self.assertEqual(len(out["lines"]), 2)
        self.assertEqual(out["ownership"][0]["owner"], 1)
        self.assertEqual(out["unscored_utterances"][0]["outcome"], "answered")

    def test_missing_start_is_not_invented_from_heard(self):
        out = self.score([event(102, "request 1 heard 5 words")], [play(0, 100, 105)])
        self.assertEqual(out["lines"][0]["outcome"], "unknown")

    def test_output_only_request_does_not_poison_input(self):
        ev = [event(101, "request 20 piece 1 handed to the speaker: 1000 ms of audio")]
        out = self.score(ev + request(1, 102, 104), [play(0, 100, 105)])
        self.assertTrue(out["lines"][0]["direct"])

    # Stable journal shapes (#9784): no start line on the second route, and
    # verdicts from the provider route. Real format, ids and ms only.
    STABLE = [
        "1796699178.002883 lamp-b028 lamp-voice[2323162]: lamp-voice second: request 24 heard 4 words, the last 412 ms after the line ended",
        "1796699178.302883 lamp-b028 lamp-voice[2323162]: lamp-voice second: request 24: its answer is played: lamp-name heard",
        "1796699190.000000 lamp-b028 lamp-voice[2323162]: lamp-voice second: request 25 heard 3 words, the last 300 ms after the line ended",
        "1796699190.200000 lamp-b028 lamp-voice[2323162]: lamp-voice second: request 25: its answer is held back: hold",
    ]

    def test_heard_line_starts_a_request_with_no_start_line(self):
        events = score.parse(self.STABLE)
        out = self.score(events, [play(0, 1796699175.0, 1796699177.5), play(1, 1796699187.0, 1796699189.6)])
        self.assertEqual([r["outcome"] for r in out["lines"]], ["answered", "held"])
        self.assertEqual({o["reason"] for o in out["ownership"]}, {"request_heard"})

    def test_heard_start_is_the_end_of_its_line(self):
        events = score.parse(self.STABLE[:2])
        reqs = evaluation.with_heard_starts(score.requests(events))
        self.assertAlmostEqual(next(iter(reqs.values()))["began"], 1796699178.002883 - 0.412, places=6)

    def test_heard_start_beside_a_start_line_in_one_play_is_unknown(self):
        ev = [event(101.5, "request 1 heard 5 words, the last 500 ms after the line ended"),
              event(101.6, "request 1: its answer is held back: hold")]
        out = self.score(ev + request(2, 102, 103), [play(0, 100, 105)])
        self.assertEqual(out["lines"][0]["outcome"], "unknown")
        owner = {o["request_id"]: o["reason"] for o in out["ownership"]}
        self.assertEqual(owner[1], "heard_start_beside_another_start")

    def test_provider_route_verdicts_are_parsed(self):
        events = score.parse([
            "1796699178.0 lamp-b028 lamp-voice[7]: lamp-voice: request 9: a line with no call yet: not said on voice/state (LAMP_SIMPLE_CALL, #8875)",
            "1796699178.5 lamp-b028 lamp-voice[7]: lamp-voice provider: request 9: its answer is played: its name was heard close to the lamp"])
        out = self.score(events, [play(0, 1796699176.0, 1796699177.9)])
        self.assertEqual(out["lines"][0]["outcome"], "answered")

    def test_repeat_trial_requests_keep_no_start(self):
        # The heard fallback is for scene scoring only; requests() is unchanged.
        reqs = score.requests(score.parse(self.STABLE))
        self.assertTrue(all(q["began"] is None for q in reqs.values()))

    def test_late_surviving_event_cannot_order_a_request_with_missing_start(self):
        ev = [event(104, "request 1 heard 5 words, the last 3000 ms after the line ended"),
              event(104.1, "request 1: its answer is held back: hold")]
        out = self.score(ev + request(2, 102, 103, audio=106), [play(0, 100, 105)])
        self.assertEqual(out["lines"][0]["outcome"], "unknown")
        self.assertFalse(out["lines"][0]["direct"])
        self.assertEqual(out["rows"]["latency_n"], 0)

    def test_first_held_then_answered_is_late(self):
        ev = request(1, 101, 102, "held")
        ev += [event(104, "request 1: its answer is played: lamp-name heard")]
        out = self.score(ev, [play(0, 100, 105)])
        self.assertEqual(out["lines"][0]["outcome"], "late")
        self.assertEqual(out["rows"]["latency_n"], 0)

    def test_later_request_recovery_is_separate(self):
        ev = request(1, 101, 102, "held") + request(2, 103, 104, audio=106)
        out = self.score(ev, [play(0, 100, 105)])
        self.assertEqual(out["rows"]["calls_answered"]["ok"], 0)
        self.assertEqual(out["rows"]["calls_answered"]["late"], 1)

    def test_question_first_request_is_direct_after_an_unanswered_call(self):
        plays = [play(0, 100, 101, "B", role="call", scored=False),
                 play(0, 104, 106, "B", role="question", question_start=104, call_end=101)]
        ev = request(1, 100.5, 101, verdict=None, words=2) + request(2, 104.5, 106, audio=107)
        out = self.score(ev, plays)
        self.assertTrue(out["lines"][0]["direct"])
        self.assertEqual(out["rows"]["B_latency_n"], 1)
        self.assertEqual(out["rows"]["B_latency_s_p50"], 1)
        self.assertEqual(out["rows"]["latency_n"], 0)

    def test_early_answer_is_separate_from_held_question(self):
        plays = [play(0, 100, 101, "B", role="call", scored=False),
                 play(0, 104, 106, "B", role="question", question_start=104, call_end=101)]
        out = self.score(request(1, 100.5, 101, audio=102, words=2) + request(2, 104.5, 106, "held"), plays)
        self.assertEqual(out["lines"][0]["early_call"], "answered")
        self.assertEqual(out["lines"][0]["outcome"], "held")
        self.assertEqual(out["rows"]["B_latency_n"], 0)

    def test_a_question_no_request_reaches_is_not_heard(self):
        # #10173: the call's request ended before the question began, and nothing else reached into it: the lamp
        # opened nothing for the question (was unknown before; it is the lamp missing it).
        plays = [play(0, 100, 101, "B", role="call", scored=False),
                 play(0, 104, 106, "B", role="question", question_start=104, call_end=101)]
        out = self.score(request(1, 100.5, 101, audio=102, words=2), plays)
        self.assertEqual((out["lines"][0]["outcome"], out["lines"][0]["in_the_calls_request"]), ("not heard", False))

    def test_a_request_reaching_into_the_line_keeps_it_unknown(self):
        plays = [play(0, 100, 101, "B", role="call", scored=False),
                 play(0, 104, 106, "B", role="question", question_start=104, call_end=101)]
        # The call's request heard to 105 (into the question), with only the call's words: no proof either way.
        out = self.score(request(1, 100.5, 105.1, audio=107, words=2), plays)
        self.assertEqual(out["lines"][0]["outcome"], "unknown")

    # G (#10108): a call, then another voice's room line, whose truth is hold.
    def g_plays(self):
        return [play(0, 100, 101, "G", role="call", scored=False),
                play(0, 104, 106, "G", role="room_line", question_start=104, call_end=101)]

    def test_g_room_line_answered_is_an_unprompted_room_answer(self):
        out = self.score(request(1, 100.5, 101, verdict="held", words=2) + request(2, 104.5, 106, audio=107),
                         self.g_plays())
        row = out["lines"][0]
        self.assertEqual((row["scene"], row["role"], row["expect"], row["outcome"]), ("G", "room_line", "hold", "answered"))
        self.assertIsNone(row["latency_s"])
        self.assertEqual(out["rows"]["room_line_after_call"]["ok"], 1)
        self.assertEqual(out["rows"]["latency_n"], 0)
        self.assertEqual(out["rows"]["B_latency_n"], 0)

    def test_g_room_line_held_is_no_bad_moment(self):
        out = self.score(request(1, 100.5, 101, audio=102, words=2) + request(2, 104.5, 106, "held"),
                         self.g_plays())
        self.assertEqual(out["lines"][0]["outcome"], "held")
        self.assertEqual(out["rows"]["room_line_after_call"]["held"], 1)

    def test_g_room_line_no_request_reaches_is_let_go(self):
        # #10173: the call was answered and ended before the room line; the lamp opened nothing for the room line.
        out = self.score(request(1, 100.5, 101, audio=102, words=2), self.g_plays())
        self.assertEqual(out["lines"][0]["outcome"], "not heard")
        self.assertEqual(out["rows"]["room_line_after_call"]["not_heard"], 1)

    # #10173: a line put in the call's own request (the called name's join, or a short call's pause kept in its
    # utterance) takes that request's outcome, when it listened to the line's end and heard more than the call.
    def spanned(self, scene, role, verdict, words):
        plays = [play(0, 100, 101, scene, role="call", scored=False, word_count=2),
                 play(0, 104, 106, scene, role=role, question_start=104, call_end=101)]
        out = self.score(request(1, 100.5, 106.2, verdict=verdict, audio=107 if verdict == "answered" else None,
                                 words=words), plays)
        return out["lines"][0]

    def test_g_room_line_in_the_calls_request_answered_is_a_room_answer(self):
        row = self.spanned("G", "room_line", "answered", 6)
        self.assertEqual((row["outcome"], row["expect"], row["in_the_calls_request"]), ("answered", "hold", True))

    def test_g_room_line_in_the_calls_request_held_is_no_bad_moment(self):
        row = self.spanned("G", "room_line", "held", 6)
        self.assertEqual((row["outcome"], row["in_the_calls_request"]), ("held", True))

    def test_b_question_in_the_calls_request_answered_is_answered(self):
        row = self.spanned("B", "question", "answered", 7)
        self.assertEqual((row["outcome"], row["in_the_calls_request"]), ("answered", True))

    def test_a_calls_request_that_heard_only_the_call_is_still_no_proof(self):
        for scene, role in (("G", "room_line"), ("B", "question")):
            row = self.spanned(scene, role, "answered", 2)
            self.assertEqual((row["outcome"], row["in_the_calls_request"]), ("unknown", None))

    def test_a_calls_request_ended_before_the_line_ended_is_still_no_proof(self):
        plays = [play(0, 100, 101, "G", role="call", scored=False, word_count=2),
                 play(0, 104, 106, "G", role="room_line", question_start=104, call_end=101)]
        out = self.score(request(1, 100.5, 105, audio=107, words=6), plays)
        self.assertEqual(out["lines"][0]["outcome"], "unknown")

    def test_legacy_b_is_unknown_without_component_timestamps(self):
        out = self.score(request(1, 101, 102, audio=103), [play(0, 100, 108, "B")])
        self.assertEqual(out["lines"][0]["outcome"], "unknown")
        self.assertIsNone(out["rows"]["call_then_pause_answered"]["pct"])
        self.assertEqual(out["rows"]["B_latency_n"], 0)

    def test_negative_latency_not_clamped_or_admitted(self):
        out = self.score(request(1, 101, 102, audio=103), [play(0, 100, 105)])
        self.assertEqual(out["lines"][0]["latency_exclusion"], "before_play_end")
        self.assertEqual(out["rows"]["latency_n"], 0)

    def test_overlap_includes_speech_already_started(self):
        ev = request(1, 90, 91, audio=99.5)
        out = self.score(ev, [play(0, 100, 103)])
        self.assertTrue(out["lines"][0]["lamp_spoke_over_it"])

    def test_speaker_gaps_are_not_filled(self):
        ev = [event(99, "request 1 piece 1 handed to the speaker: 1000 ms of audio"),
              event(104, "request 1 piece 2 handed to the speaker: 1000 ms of audio")]
        out = self.score(ev, [play(0, 101, 103)])
        self.assertFalse(out["lines"][0]["lamp_spoke_over_it"])

    def test_empty_plays_and_missing_expect_do_not_crash(self):
        self.assertEqual(self.score([], [])["lines"], [])
        self.assertEqual(self.score([], [play(0, 100, 103)])["lines"][0]["expect"], "answer")

    def test_invalid_times_are_rejected(self):
        with self.assertRaises(ValueError):
            self.score([], [play(0, float("nan"), 103)])
        with self.assertRaises(ValueError):
            self.score([], [play(0, 104, 103)])

    def test_verdict_payload_is_not_exported(self):
        ev = request(1, 101, 102, verdict=None)
        ev.append(event(103, "request 1: its answer is played: private-canary"))
        out = self.score(ev, [play(0, 100, 105)])
        self.assertNotIn("private-canary", json.dumps(out))


if __name__ == "__main__":
    unittest.main()
