"""#9784: barge-in, yield, answer-cut and lamp-body turn lines are kept count-only and counted per run."""
import json
import unittest

import evaluation as ev
import interleave
import journal_counts
import score

BOOT = "a" * 32


def raw(t, unit, message, pid="42"):
    return json.dumps({"_SYSTEMD_UNIT": unit + ".service", "_PID": pid, "_BOOT_ID": BOOT,
                       "__REALTIME_TIMESTAMP": str(int(t * 1_000_000)), "MESSAGE": message}) + "\n"


# Sanitized copies of the product's own lines (origin/main), numbers only.
PRODUCT = [
    ("lamp-voice", "lamp-voice: a yield's words came: 3 words, not a stop phrase",
     "lamp-voice: a yield's words came"),
    ("lamp-voice", "lamp-voice: a yield ended before its words came",
     "lamp-voice: a yield ended before its words came"),
    ("lamp-voice", "lamp-voice second: request 4: 6 of its answer's 20 words were played, 1800 ms of it, before it "
     "was cut; request 5 is asked with only those as the lamp's",
     "lamp-voice second: request 4: 6 of its answer's 20 words were played, 1800 ms of it, before it was cut"),
    ("lamp-voice", "lamp-voice second: request 5: it began over the lamp's answer, and the model is told so (NOTE)",
     "lamp-voice second: request 5: it began over the lamp's answer"),
    ("lamp-name", "lamp-name: passed over a hearing that began while the lamp spoke: score=0.912 began_ms_ago=300"
     " after_speech_ms=120", "lamp-name: passed over a hearing that began while the lamp spoke"),
    ("lamp-body", "lamp-body: step 812 gesture called", "lamp-body: gesture called"),
    ("lamp-body", "lamp-body: a name hearing with no line within 1000 ms: not turned (LAMP_BODY_CALL_NEEDS_LINE)",
     "lamp-body: a name hearing with no line within 1000 ms: not turned (LAMP_BODY_CALL_NEEDS_LINE)"),
    # name_in.rs line_said (#9820 c80b650f4f): the B arm's perk-up delay must survive sanitize with its ms.
    ("lamp-body", "lamp-body: a name hearing taken as a call 420 ms after it, on the voice's line (LAMP_BODY_CALL_NEEDS_LINE)",
     "lamp-body: a name hearing taken as a call 420 ms after it, on the voice's line (LAMP_BODY_CALL_NEEDS_LINE)"),
    # The perk-up's call start (First, #7570): the wake keeps began_ms_ago, not its score.
    ("lamp-name", "lamp-name: heard its name: score=0.950 began_ms_ago=300",
     "lamp-name: accepted-wake counts-only began_ms_ago=300"),
    # Self-started skill runs (policy.rs:429; skills main.rs:2785): closed words and numbers; the skill and why dropped.
    ("lamp-policy", "lamp-policy: moment decision ask=42 about=moment act=reminder choice=wait hold=talking by=rule "
     "shadow=false after 3 alike", "lamp-policy: moment decision ask=42 about=moment act=reminder choice=wait "
     "hold=talking by=rule shadow=false after 3 alike"),
    ("lamp-skills", "lamp-skills: skill:stretch: say: dropped (the asker stopped)", "lamp-skills: skill:-: say: dropped"),
    # #9861 (second_provider.rs said_while_recalls + the round after): the recall line, its phrase not kept.
    ("lamp-voice", 'lamp-voice second: request 12: a recall is unanswered 1500 ms after the line with nothing said; '
     'said "Let me check." (LAMP_RECALL_CHECKING_LINE)', "lamp-voice second: request 12: a recall is unanswered 1500 ms "
     "after the line with nothing said; said the line (LAMP_RECALL_CHECKING_LINE)"),
    ("lamp-voice", 'lamp-voice second: request 13: chat round 2 after a recall had not begun 1500 ms after the line with '
     'nothing said; said "Let me think." (LAMP_RECALL_CHECKING_LINE)', "lamp-voice second: request 13: chat round 2 after "
     "a recall had not begun 1500 ms after the line with nothing said; said the line (LAMP_RECALL_CHECKING_LINE)"),
    # #9941 (ed7a2aa771 second_provider.rs): a bare name's wait (plain or the look) and the line said by it, the why dropped.
    ("lamp-voice", "lamp-voice second: request 12: only the lamp's name: its answer waits 1956 ms for the line after it "
     "(LAMP_SECOND_NAME_CARRIES, the stir's hold: the lamp only looks, LAMP_NAME_ALONE_LOOKS)",
     "lamp-voice second: request 12: only the lamp's name: its answer waits 1956 ms for the line after it "
     "(LAMP_SECOND_NAME_CARRIES, the stir's hold: the lamp only looks, LAMP_NAME_ALONE_LOOKS)"),
    ("lamp-voice", "lamp-voice second: request 14: only the lamp's name: its answer waits 2500 ms for the line after it "
     "(LAMP_SECOND_NAME_CARRIES)", "lamp-voice second: request 14: only the lamp's name: its answer waits 2500 ms for "
     "the line after it (LAMP_SECOND_NAME_CARRIES)"),
    ("lamp-voice", "lamp-voice second: request 13 is said by the name of request 12: no sign of a second person: "
     "PRIVATE_WHY (LAMP_SECOND_NAME_CARRIES)",
     "lamp-voice second: request 13 is said by the name of request 12 (LAMP_SECOND_NAME_CARRIES)"),
    # #10108 (Reviewer 3, 11 Dec): the one-face, room-not-quiet line the join leaves out, kept short.
    ("lamp-voice", "lamp-voice second: request 9 is not said by the name of request 8: no sign of a second person: 1 face "
     "in view at request 8's end, 1 face in view at request 9's, no other voice heard and no two faces seen speaking in "
     "the conversation, but not both in a quiet room; it is judged as its own (LAMP_SECOND_NAME_CARRIES)",
     "lamp-voice second: request 9 is not said by the name of request 8: one face in view at each, not both in a quiet "
     "room (LAMP_SECOND_NAME_CARRIES)"),
]


class SanitizeTests(unittest.TestCase):
    def test_both_call_messages_through_counts_and_scoring(self):
        for service, prefix in (("pai-voice", "PAI"), ("lamp-voice", "LAMP")):
            for why in ("said by a called name held with the look",
                        "after a called name held with the look, within the call's carry"):
                with self.subTest(service=service, why=why):
                    msg = f"{service} second: request 2: {why}: the call's line, let out ({prefix}_NAME_ALONE_LOOKS)"
                    line = f"1700000000.1 host {service}[1]: {msg}"
                    kept = journal_counts.sanitize(raw(1700000000.1, service, msg))
                    for entry in (line, kept):
                        q, = ev.requests(ev.parse([entry])).values()
                        self.assertEqual(q["verdicts"][0][1:], ("answered", "call"))
                    self.assertEqual(journal_counts.sanitize(kept), kept)
                    private = " PRIVATE_PAI_NAME_ALONE_LOOKS"
                    self.assertFalse(ev.requests(ev.parse([line + private])))
                    self.assertTrue(ev.parse([line + private])[0][-1].endswith(private))
                    self.assertNotIn("PRIVATE", journal_counts.sanitize(raw(1700000000.1, service, msg + private)))

    def test_current_and_recorded_services_give_identical_counts(self):
        for unit, message, _ in PRODUCT:
            current = raw(1796000000.25, unit, message).replace('lamp-', 'pai-').replace('LAMP_', 'PAI_')
            kept = journal_counts.sanitize(current)
            self.assertEqual(journal_counts.sanitize(kept), kept)
            self.assertEqual(kept.replace('PAI_', 'LAMP_'),
                             journal_counts.sanitize(raw(1796000000.25, unit, message)))
        line = "1796000000.250000 h pai-voice[42]: pai-voice second: request 7 heard 3 words"
        self.assertEqual(ev.parse([line]), ev.parse([line.replace('pai-', 'lamp-')]))
        tag = journal_counts.held_kept("PRIVATE_CANARY (PAI_EXAMPLE)")
        self.assertEqual(tag, "held (PAI_EXAMPLE)")
        self.assertEqual(ev.HELD_BY.search(tag)[1], "PAI_EXAMPLE")

    def test_product_lines_are_kept_count_only_and_idempotent(self):
        for unit, message, fixed in PRODUCT:
            with self.subTest(message=message):
                kept = journal_counts.sanitize(raw(1796000000.25, unit, message))
                self.assertEqual(kept, f"1796000000.250000 boot-{BOOT} {unit}[42]: {fixed}\n")
                self.assertEqual(journal_counts.sanitize(kept), kept)

    def test_extra_text_is_not_kept_as_an_event(self):
        for unit, message, _ in PRODUCT:
            with self.subTest(message=message):
                kept = journal_counts.sanitize(raw(1796000000.25, unit, message + " PRIVATE_CANARY"))
                if unit == "lamp-voice":
                    self.assertTrue(kept.endswith("lamp-voice second: continuity observation\n"))
                else:
                    self.assertIsNone(kept)

    def test_a_bare_name_looked_at_stays_held_and_is_counted(self):
        line = ("lamp-voice second: request 7: its answer is held back: only the lamp's name: the lamp looks and says "
                "nothing, and a line within 5 s is said by it (LAMP_NAME_ALONE_LOOKS)")
        kept = journal_counts.sanitize(raw(1796000000.25, "lamp-voice", line))
        self.assertTrue(kept.endswith("request 7: its answer is held back: only the lamp's name, looked at (LAMP_NAME_ALONE_LOOKS)\n"))
        self.assertEqual(journal_counts.sanitize(kept), kept)
        self.assertTrue(journal_counts.sanitize(raw(1796000000.25, "lamp-voice", line + " PRIVATE_CANARY")).endswith(
            "request 7: its answer is held back: held\n"))
        reqs = ev.requests(ev.parse([kept]))
        self.assertIsNotNone(next(iter(reqs.values()))["held"])

    def test_only_the_one_face_room_not_quiet_line_counts_as_not_joined(self):
        import score
        one_face = PRODUCT[-1][1]
        kept = journal_counts.sanitize(raw(1796000000.25, "lamp-voice", one_face))
        self.assertIsNotNone(score.RX["name_one_face_not_joined"].search(kept))
        # Other not-said reasons (a busy room, a room not known quiet with no face, two voices) are not this count.
        for why in ("no voice check, and no one face was seen speaking both; 1 face in view at request 8's end, 1 face "
                    "in view at request 9's, in a busy room",
                    "no voice check, and no eyes read; no face in view at request 8's end, no face in view at request "
                    "9's, in a room not known to be quiet",
                    "two voices (cosine 0.12)"):
            line = f"lamp-voice second: request 9 is not said by the name of request 8: {why}; it is judged as its own (LAMP_SECOND_NAME_CARRIES)"
            with self.subTest(why=why):
                kept = journal_counts.sanitize(raw(1796000000.25, "lamp-voice", line))
                self.assertIsNone(kept and score.RX["name_one_face_not_joined"].search(kept))

    def test_join_whys_and_let_out_lines_are_kept_whole(self):
        # Product lines (second_provider.rs said_by_the_name + the let-outs after heed): their whys are fixed phrases
        # and counts, so each is kept whole, idempotent, and a said-by line still counts as a carry.
        lines = [
            "lamp-voice second: request 196 is said by the name of request 195: no sign of a second person: 1 face in "
            "view at request 195's end, no face in view at request 196's, a quiet room, no other voice heard and no two "
            "faces seen speaking in the conversation (LAMP_SECOND_NAME_CARRIES)",
            "lamp-voice second: request 9 is said by the name of request 8: the same voice said both (LAMP_SECOND_NAME_CARRIES)",
            "lamp-voice second: request 200 is not said by the name of request 199: a voice print did not come in 1500 "
            "ms; request 200 has no voice print (too short, or begun over the lamp's sound), and no one face was seen "
            "speaking both; no face in view at request 199's end, 1 face in view at request 200's, in a room not known "
            "to be quiet; it is judged as its own (LAMP_SECOND_NAME_CARRIES)",
            "lamp-voice second: request 7 is not said by the name of request 6: two voices (cosine 0.12); it is judged "
            "as its own (LAMP_SECOND_NAME_CARRIES)",
            "lamp-voice second: request 196: said by a called name held with the look: the call's line, let out "
            "(LAMP_NAME_ALONE_LOOKS)",
            "lamp-voice second: request 200: after a called name held with the look, within the call's carry: the "
            "call's line, let out (LAMP_NAME_ALONE_LOOKS)",
        ]
        for line in lines:
            with self.subTest(line=line):
                kept = journal_counts.sanitize(raw(1796000000.25, "lamp-voice", line))
                self.assertEqual(kept, f"1796000000.250000 boot-{BOOT} lamp-voice[42]: {line}\n")
                self.assertEqual(journal_counts.sanitize(kept), kept)
        e = ev.parse([journal_counts.sanitize(raw(1796000000.25, "lamp-voice", lines[0]))])
        self.assertEqual(score.implicit(e, ev.requests(e), 1796000000, 1796000001)["name_carried"]["count"], 1)
        # A why outside the closed grammar is never kept: said-by falls back to its count, not-said is dropped.
        private = [lines[0].replace("a quiet room", "PRIVATE_WORDS"), lines[2].replace("in a room", "PRIVATE_WORDS")]
        for line in private:
            with self.subTest(line=line):
                self.assertNotIn("PRIVATE", journal_counts.sanitize(raw(1796000000.25, "lamp-voice", line)))

    def test_other_body_lines_are_dropped(self):
        self.assertIsNone(journal_counts.sanitize(raw(1796000000.25, "lamp-body", "lamp-body: step 9 gesture nod")))

    def test_follow_names_lamp_body(self):
        import run
        self.assertIn("lamp-body", run.UNITS)


def events(lines):
    return ev.parse([journal_counts.sanitize(raw(t, unit, message)) for t, unit, message in lines])


WAKE = "lamp-name: heard its name: score=0.900 began_ms_ago=200"
CALLED = "lamp-body: step 1 gesture called"


def heard(t, q, words):
    return (t, "lamp-voice", f"lamp-voice second: request {q} heard {words} words, the last 100 ms after the line ended")


class ImplicitTests(unittest.TestCase):
    def implicit(self, lines):
        e = events(lines)
        return score.implicit(e, ev.requests(e), 1796000000, 1796000100)

    def test_turns_and_stray_turns(self):
        t = 1796000010.0
        im = self.implicit([
            # A turn with words 2 s before the wake: heard, not stray.
            heard(t - 2, 1, 4), (t, "lamp-name", WAKE), (t + 0.8, "lamp-body", CALLED),
            # A turn with no words within 8 s: stray.
            (t + 20, "lamp-name", WAKE), (t + 21.2, "lamp-body", CALLED), heard(t + 29, 2, 3),
            # A turn with a 0-word request only: stray.
            (t + 40, "lamp-name", WAKE), (t + 40.5, "lamp-body", CALLED), heard(t + 42, 3, 0),
            # A gesture 2 s after a wake is not its turn; a not-turned line is counted.
            (t + 60, "lamp-name", WAKE), (t + 62, "lamp-body", CALLED),
            (t + 60.9, "lamp-body", "lamp-body: a name hearing with no line within 1000 ms: not turned "
             "(LAMP_BODY_CALL_NEEDS_LINE)"),
        ])
        self.assertEqual((im["wakes"]["count"], im["turns"]["count"], im["stray_turns"]["count"],
                          im["not_turned"]["count"]), (4, 3, 2, 1))

    def test_one_gesture_is_one_turn(self):
        t = 1796000010.0
        im = self.implicit([(t, "lamp-name", WAKE), (t + 0.5, "lamp-name", WAKE), (t + 1.0, "lamp-body", CALLED)])
        self.assertEqual(im["turns"]["count"], 1)

    def test_barge_in_counts(self):
        lines = [(1796000000 + i, unit, message) for i, (unit, message, _) in enumerate(PRODUCT)]
        im = self.implicit(lines)
        self.assertEqual((im["cut_ins"]["count"], im["yields"]["count"], im["began_over_answer"]["count"],
                          im["name_passed_over_while_speaking"]["count"]), (1, 2, 1, 1))


def voice(t, message):
    return t, ev.Unit("lamp-voice", "1"), message


class YieldTests(unittest.TestCase):
    def score(self, extra):
        e = [voice(90, "lamp-voice second: request 1: memory scope the room's: counts only"),
             voice(99.5, "lamp-voice second: request 1 piece 1 handed to the speaker: 5000 ms of audio"), *extra]
        return score.score_played(e, [{"scene": "A", "i": 0, "t0": 100, "t1": 103}], 0)

    def test_yield_within_three_seconds(self):
        out = self.score([voice(101.25, "lamp-voice: a yield's words came")])
        line = out["lines"][0]
        self.assertTrue(line["lamp_spoke_over_it"])
        self.assertEqual((line["lamp_yielded"], line["lamp_yield_ms"]), (True, 1250))
        self.assertEqual(out["rows"]["over_person_yielded"], 1)

    def test_talked_on(self):
        out = self.score([voice(104, "lamp-voice: a yield's words came")])
        self.assertEqual((out["lines"][0]["lamp_yielded"], out["lines"][0]["lamp_yield_ms"]), (False, None))
        self.assertEqual(out["rows"]["over_person_talked_on"], 1)
        self.assertIn("lamp yielded / talked on", score.table(out))


class RecallLineTests(unittest.TestCase):
    def test_recall_lines_are_counted_per_run(self):
        kept = [journal_counts.sanitize(raw(1796000000 + i, unit, message)) for i, (unit, message, _) in enumerate(PRODUCT)]
        events = score.parse(kept)
        self.assertEqual(score.implicit(events, ev.requests(events), 1796000000, 1796000100)["recall_lines"]["count"], 2)


class ReportTests(unittest.TestCase):
    def test_report_only_block_per_arm(self):
        row = {"observed_count": 0, "known_count": 0, "unknown_count": 0}
        block = lambda arm, implicit: {"arm": arm, "implicit": implicit,
                                       "score": {"rows": {name: row for name in interleave_rows()}}}
        counts = {name: {"count": 2} for name in interleave.REPORT_ONLY}
        aggregate = {"exposure_s": 1.0, "total_per_hour": None}
        value = {"blocks": [block("baseline", counts), block("new", None)],
                 "comparison": {"baseline": aggregate, "new": aggregate, "ratio": None, "status": "undefined",
                                "reason": "unknown_coverage"}}
        text = interleave.report(value)
        self.assertIn("stray_turns | 2 | unknown", text)


def interleave_rows():
    import bad_moments
    return bad_moments.ROWS


if __name__ == "__main__":
    unittest.main()
