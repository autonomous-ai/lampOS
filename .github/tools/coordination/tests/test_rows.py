# Tests for rows.py (14 Nov, the lead: "a PR's lamp row comes before its train"): plain python3, no dependencies.
# Run from the repo root: python3 -I -m pytest -q .github/tools/coordination/tests
import json, os, subprocess, sys, tempfile, unittest
sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, HERE)
from rows import rows, missing

HEAD = "e2b57f1f48c0ffee00112233445566778899aabb"
EARLIER = "abcdef0123456789abcdef0123456789abcdef01"
OTHER = "0123456789abcdef0123456789abcdef01234567"
W = {"writer-a", "writer-b"}


def c(login, body):
    return {"login": login, "body": body, "created_at": "2026-11-14T02:00:00Z"}


# 14 Nov 15:40 (the lead): a row names the lamp and the build in its first 400 characters, and quotes the journal.
J = "\n```\nlamp-52e6 lamp-voice[812]: listening_ready\nlamp-52e6 lamp-voice[812]: heard \"set a timer\"\n```"
WHOLE = " on lamp-52e6 build 12701: PASS 3/3" + J


class Row(unittest.TestCase):
    def test_a_row_first_line_counts(self):
        self.assertEqual(rows([c("writer-a", "ROW 7016 %s on lamp-52e6 build 12701: PASS" % HEAD[:10] + J)], HEAD, W, "7016"), "row")

    def test_a_bold_row_counts(self):
        self.assertEqual(rows([c("writer-a", "**ROW** 7016" + WHOLE)], HEAD, W, "7016"), "row")
        self.assertEqual(rows([c("writer-a", "  **ROW 7016 on lamp-52e6 build 12701**" + J)], HEAD, W, "7016"), "row")

    def test_a_row_names_its_pr(self):
        # 14 Nov (the readers' P3s on #7034).
        for body in ("ROW #7016", "**ROW** #7016", "ROW **7016**", "ROW 7016:"):
            self.assertEqual(rows([c("writer-a", body + WHOLE)], HEAD, W, "7016"), "row", body)
        for body in ("ROW 7017", "ROW 70160", "ROW #701", "ROW %s" % HEAD[:10], "ROW"):
            self.assertEqual(rows([c("writer-a", body + WHOLE)], HEAD, W, "7016"), "none", body)

    def test_a_code_head_never_carries_a_row_or_no_row_needed(self):
        # 18 Nov: "code:<sha>" heads (lib.sh's code_patch_of) are for reads only.
        row = c("writer-a", "ROW 7016 %s on lamp-52e6 build 12701: PASS" % EARLIER[:10] + J)
        none = c("writer-a", "READ-OK %s\nno row needed: tests only" % EARLIER)
        self.assertEqual(rows([none], [HEAD, "code:" + EARLIER], W, "7016"), "none")
        self.assertEqual(rows([none], [HEAD, EARLIER], W, "7016"), "no-row-needed")
        self.assertEqual(rows([row], [HEAD, "code:" + EARLIER], W, "7016", switch_on=True), "row-stale " + EARLIER[:10])

    def test_without_pr_a_row_never_counts(self):
        self.assertEqual(rows([c("writer-a", "ROW 7016" + WHOLE)], HEAD, W, None), "none")

    def test_a_failed_row_is_no_row(self):
        for body in ("ROW 7016 on lamp-52e6 build 12701: FAIL, the journal line" + J, "ROW 7016 on lamp-52e6 build 12701: VOID (wrong kit)" + J,
                     "Fifth, 09:51 GMT+7: lamp row for #7016 on lamp-52e6 build 12701: FAIL" + J):
            self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7016"), "none", body)
        for body in ("ROW 7016 on lamp-52e6 build 12701: PASS, the earlier FAIL was the kit" + J,
                     "ROW 7016 on lamp-52e6 build 12701: VOID then PASS on a rerun" + J,
                     "ROW 7016 on lamp-52e6 build 12701: no failure, fail-first test kept" + J,
                     "ROW 7016 on lamp-52e6 build 12701 " + "x" * 300 + " FAIL" + J):
            self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7016"), "row", body)

    def test_a_not_a_pass_row_is_no_row(self):
        # 1 Dec (train 1373): #8880's only row said NOT A PASS, with no FAIL or VOID, and it was cut into a train.
        for body in ("ROW #8880 %s on lamp-75c9 build 16406: NOT A PASS (lease kept, but not untouched; the Hey Lamp "
                     "case is still owed)" % HEAD,
                     "ROW #8880 on lamp-75c9 build 16406: NOT PASSED, leg 2 owed",
                     "ROW #8880 on lamp-75c9 build 16406: NOT A FULL PASS",
                     "ROW #8880 on lamp-75c9 build 16406: NO PASS yet",
                     "Fifth, 09:51 GMT+7: lamp row for #8880 on lamp-52e6 build 12701: NOT A PASS"):
            self.assertEqual(rows([c("writer-a", body + J)], HEAD, W, "8880"), "none", body)
        # Lower case is no verdict, as for FAIL, and a verdict-first PASS still decides alone.
        for body in ("ROW #8880 on lamp-75c9 build 16406: PASS, not a pass on the first try",
                     "ROW PASS: #8880 %s on lamp-75c9 build 16406, the dry run was NOT A PASS" % HEAD):
            self.assertEqual(rows([c("writer-a", body + J)], HEAD, W, "8880"), "row", body)
        # Only the row's own line counts: a NOT A PASS below a PASS row line is another leg's note.
        body = "ROW #8880 on lamp-75c9 build 16406: PASS\n\nThe earlier kit run was NOT A PASS." + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "8880"), "row")

    def test_a_fail_row_line_is_no_row_whatever_the_lines_below_say(self):
        # 22 Nov (#8180, train 1162): the row line said FAIL, and a check's "`VERIFY PASS`" in the next paragraph was
        # read as its verdict, so the PR was cut into a train.
        body = ("ROW #8180 %s on lamp-e82d build 15510: FAIL\n\nMigrate, 14:38 GMT+7, to **Twelve**: the re-run. "
                "`VERIFY PASS` (all five), `READY`, `MUTE OFF OK`. E, N and F pass." % HEAD) + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "8180"), "none")
        # The same row line saying PASS still counts, whatever FAILs the lines below name.
        body = ("ROW #8180 %s on lamp-e82d build 15510: PASS\n\nLeg A was a FAIL on the kit; its rerun passed." % HEAD) + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "8180"), "row")

    def test_a_mid_post_lamp_row_is_read_from_its_own_line(self):
        # The Reviewer-lead's P2 on #8293: an earlier line naming a kit ("row-8053r") or saying PASS can't clear a
        # mid-post "lamp row for #N: FAIL", and an earlier FAIL can't sink a mid-post PASS.
        body = ("Sixth, 08:0x: kit row-8053r DRY PASS, then the real run.\n\n"
                "lamp row for #8218 on lamp-52e6 build 12701: FAIL on leg 2") + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "8218"), "none")
        body = ("Sixth, 08:0x: the DRY run was a FAIL on the kit.\n\n"
                "lamp row for #8218 on lamp-52e6 build 12701: PASS") + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "8218"), "row")

    def test_a_quoted_earlier_lamp_row_does_not_clear_a_real_fail(self):
        # SubDarren's P3 on #8293: a blockquoted old "lamp row … PASS" above a real "lamp row …: FAIL" is no row. This
        # pins row_line's quoted() check: with it dropped, the quoted PASS line is taken as the row line.
        body = ("Re-run notes.\n> lamp row for #8218 on lamp-52e6 build 12701: PASS (yesterday)\n\n"
                "lamp row for #8218 on lamp-52e6 build 12701: FAIL on leg 2") + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "8218"), "none")

    def test_verdict_first_row_lines_count(self):
        # 23 Nov: three passed PRs (#8306, #8314, #8302) missed gate A because the bot read none of these as a row.
        for body in ("ROW PASS: #8306 %s (kit-8306b), lamp-52e6, build 15543 e1f55d813a, 03:21-03:26." % HEAD,
                     "ROW PASS #8306 %s on lamp-52e6 build 15543" % HEAD[:10],
                     "**ROW PASS**: #8306 on lamp-52e6 build 15543",
                     "ROW #8294 via #8306 (head %s) on lamp-52e6 build 15543 (e1f55d813a): PASS" % HEAD[:10],
                     "ROW PASS %s\nSeventh, 01:06 GMT+7 (lamp-52e6 on 15543 e1f55d813a)" % HEAD,
                     "ROW PASS %s\nSeventh (lamp-52e6 on 15543)" % EARLIER):
            self.assertEqual(rows([c("writer-a", body + J)], [HEAD, EARLIER], W, "8306"), "row", body)

    def test_a_verdict_first_row_line_still_names_this_pr(self):
        for body in ("ROW PASS: #8307 %s on lamp-52e6 build 15543" % HEAD,
                     "ROW #8294 via #8307 on lamp-52e6 build 15543: PASS",
                     "ROW PASS %s on lamp-52e6 build 15543" % OTHER,
                     "ROW PASS on lamp-52e6 build 15543",
                     "ROW %s on lamp-52e6 build 15543: PASS" % HEAD[:10]):
            self.assertEqual(rows([c("writer-a", body + J)], HEAD, W, "8306"), "none", body)

    def test_a_verdict_first_fail_or_void_is_no_row(self):
        for body in ("ROW FAIL %s on lamp-52e6 build 15543" % HEAD,
                     "ROW FAIL: #8306 %s on lamp-52e6 build 15543 (leg B)" % HEAD,
                     "ROW VOID: #8306 on lamp-52e6 build 15543, nothing judged",
                     "ROW FAILED #8306 on lamp-52e6 build 15543"):
            self.assertEqual(rows([c("writer-a", body + J)], HEAD, W, "8306"), "none", body)

    def test_a_verdict_first_line_s_own_word_decides_whatever_counts_follow(self):
        # SubDarren's P2 on #8333: runners add per-leg counts after the verdict, so a PASS among them must not clear
        # the FAIL or VOID the line opens with, and a FAIL among them must not sink the PASS it opens with.
        for body in ("ROW FAIL: #8306 %s on lamp-52e6 build 15543, legs 1-3 PASS, leg 4 timed out" % HEAD,
                     "ROW VOID: #8306 on lamp-52e6 build 15543 (leg A PASS, B not judged)",
                     "ROW FAIL %s on lamp-52e6 build 15543, 2/3 PASS" % HEAD,
                     "**ROW FAIL**: #8306 on lamp-52e6 build 15543, leg 1 PASS"):
            self.assertEqual(rows([c("writer-a", body + J)], HEAD, W, "8306"), "none", body)
        body = "ROW PASS: #8306 %s on lamp-52e6 build 15543, leg 4 FAIL then PASS on its rerun" % HEAD + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "8306"), "row")

    def test_a_verdict_first_number_is_this_pr_s_whole_number(self):
        # SubDarren's P3 on #8333: pins the (?!\d) guards, after the verdict and after "via".
        for body in ("ROW PASS: #83061 %s on lamp-52e6 build 15543" % HEAD,
                     "ROW #8294 via #83061 (head %s) on lamp-52e6 build 15543: PASS" % HEAD[:10]):
            self.assertEqual(rows([c("writer-a", body + J)], HEAD, W, "8306"), "none", body)

    def test_another_pr_s_numberless_row_can_t_clear_a_mid_post_fail(self):
        # The Reviewer-lead's P3 on #8333: line 1 is this PR's row line only when opens_row holds, heads and all, so
        # "ROW PASS <another PR's sha>" above an unquoted "lamp row for #N …: FAIL" is no row.
        body = ("ROW PASS %s, the earlier PR's run.\n\nlamp row for #8306 on lamp-52e6 build 15543: FAIL on leg 2" % OTHER) + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "8306"), "none")

    def test_a_verdict_first_switch_on_row_at_another_patch_is_stale(self):
        body = "ROW PASS: #8306 %s on lamp-52e6 build 15543" % EARLIER + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "8306", switch_on=True), "row-stale " + EARLIER[:10])
        self.assertEqual(rows([c("writer-a", body)], [HEAD, EARLIER], W, "8306", switch_on=True), "row")
        # The Reviewer-lead's P2 on #8333: Sixth's via shape names its head in brackets, "(head <sha>".
        body = "ROW #8294 via #8306 (head %s, staged lamp-update) on lamp-52e6 build 15543: PASS" % EARLIER[:10] + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "8306", switch_on=True), "row-stale " + EARLIER[:10])
        self.assertEqual(rows([c("writer-a", body)], [HEAD, EARLIER], W, "8306", switch_on=True), "row")

    def test_failed_voided_and_fails_are_no_row(self):
        # 14 Nov (the second reader's P2 on #7041).
        for body in ("ROW #7041 abc FAILED on build 5", "ROW #7041 abc VOIDED", "ROW #7041 abc: FAILS the timer line",
                     "ROW #7041 abc: VOIDS the earlier run"):
            self.assertEqual(rows([c("writer-a", body + WHOLE.replace(": PASS 3/3", ""))], HEAD, W, "7041"), "none", body)
        for body in ("ROW #7041 abc: FAILOVER kept the voice up", "ROW #7041 abc: FAILED then PASS on a rerun"):
            self.assertEqual(rows([c("writer-a", body + WHOLE)], HEAD, W, "7041"), "row", body)

    def test_switch_on_needs_a_real_row(self):
        ok = c("writer-a", "READ-OK %s\n\nSixth, 10:02: no row needed." % HEAD)
        self.assertEqual(rows([ok], HEAD, W, "7016", switch_on=True), "none")
        self.assertEqual(rows([ok, c("writer-b", "ROW 7016" + WHOLE)], HEAD, W, "7016", switch_on=True), "row")

    def test_row_must_be_the_word_opening_the_comment(self):
        for body in ("ROWS for later", "row 7016", "Fifth: ROW 7016", "Here is the line.\nROW 7016"):
            self.assertEqual(rows([c("writer-a", body + WHOLE)], HEAD, W, "7016"), "none", body)

    def test_a_quoted_or_fenced_row_does_not_count(self):
        for body in ("> ROW 7016" + WHOLE, "```\nROW 7016 on lamp-52e6 build 12701\n```", "```ROW 7016" + WHOLE):
            self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7016"), "none", body)

    def test_lamp_row_for_this_pr_counts(self):
        body = "Fifth, 09:51 GMT+7: lamp row for #6907 on lamp-52e6 at build 12690, the journal line below." + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "6907"), "row")
        self.assertEqual(rows([c("writer-a", body.replace("lamp row", "Lamp Row"))], HEAD, W, "6907"), "row")

    def test_lamp_row_for_another_pr_does_not(self):
        body = "Fifth, 09:51 GMT+7: lamp row for #6907 on lamp-52e6 build 12690." + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "690"), "none")
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "6908"), "none")
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, None), "none")

    def test_lamp_row_past_300_characters_or_quoted_does_not(self):
        self.assertEqual(rows([c("writer-a", "x" * 300 + " lamp row for #6907" + WHOLE)], HEAD, W, "6907"), "none")
        self.assertEqual(rows([c("writer-a", "Thanks.\n> lamp row for #6907 on lamp-52e6 build 12690")], HEAD, W, "6907"), "none")


# A journal block that names no lamp (a lamp named in the block's first 400 characters names the row's lamp).
JN = "\n```\nlamp-voice[90]: listening_ready\n```"


class Parts(unittest.TestCase):
    """14 Nov 15:40 (the lead): a ROW missing the lamp, the build or the journal lines doesn't count."""
    def test_the_example_counts(self):
        body = "ROW #7031 0a997fa7f3 on lamp-c0a4 build 13031: PASS 3/3\n```\nlamp-c0a4 lamp-voice[90]: said \"done\"\n```"
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7031"), "row")

    def test_the_fifth_row_shape_counts(self):
        body = ("Fifth, 09:51 GMT+7: lamp row for #6907 on lamp-52e6, installed **12987** (lamp-voice `70474a2102`, its "
                "ARM64 run's own build), kit timers-3, slot 10:00.\n\n```\nVERDICT PASS 3/3\nline 1 heard \"set a timer\"\n```")
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "6907"), "row")

    def test_todays_short_forms_do_not(self):
        self.assertEqual(rows([c("writer-a", "ROW #7031 350a59035d")], HEAD, W, "7031"), "row-incomplete lamp,build,journal")
        self.assertEqual(rows([c("writer-a", "ROW 7031 0a997fa7f3a341c25dc17f81d3e80aab095c0982 on a test lamp (Orange Pi, build 13007)")],
                              HEAD, W, "7031"), "row-incomplete lamp,journal")

    def test_each_missing_part(self):
        for body, want in (("ROW #7031 on build 13031: PASS" + JN, "lamp"),
                           ("ROW #7031 on lamp-c0a4: PASS" + JN, "build"),
                           ("ROW #7031 on lamp-c0a4 build 13031: PASS, all three lines heard", "journal")):
            self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7031"), "row-incomplete " + want, body)

    def test_what_names_a_lamp(self):
        # 14 Nov (both readers' P2 on #7062): the fleet's lamps count; a part's name doesn't.
        # 28 Nov: dbda, the one lamp with no digit, is named in rows.py; other all-letter words (face, abcd, dbdb) still don't.
        fleet = ("c0a4", "52e6", "06c1", "4ace", "75c9", "cb94", "9adf", "a0ae", "0c89", "dbda")
        parts = ("body", "eyes", "ears", "seen", "peek", "keep", "name", "test", "face", "abcd", "dbdb", "adbd")
        for lamp, ok in ([("lamp-" + x, True) for x in fleet] + [("lamp-" + x, False) for x in parts]
                         + [("lamp-voice", False), ("lamp-52E6", False), ("lamp-52e", False), ("xlamp-52e6", False),
                            ("lamp-52e6x", False), ("lamp-52g6", False)]):
            body = "ROW #7031 on %s build 13031: PASS" % lamp + JN
            self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7031"), "row" if ok else "row-incomplete lamp", lamp)

    def test_what_names_a_build(self):
        # 14 Nov (the Reviewer-lead's P3 on #7062): five digits count after build, installed or on.
        for build, ok in (("build 13031", True), ("installed **12987**", True), ("on 13000", True), ("Build `13031`", True),
                          ("build 70474a2102", True), ("build `70474a2102`", True), ("**13031**", False), ("20000 counts", False),
                          ("12345 ms", False), ("build 1303", False), ("build 130310", False), ("#13031", False),
                          ("build 70474a", False), ("run 43561597", False), ("on #13031", False)):
            body = "ROW #7031 on lamp-c0a4, %s: PASS" % build + JN
            self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7031"), "row" if ok else "row-incomplete build", build)

    def test_a_part_name_is_no_lamp(self):
        self.assertEqual(missing("ROW #1 abc1234 on build 13031, lamp-body moved: PASS\n```\nx\n```"), ["lamp"])

    def test_lamp_and_build_past_400_characters_do_not(self):
        body = "ROW #7031: PASS " + "x" * 400 + " on lamp-c0a4 build 13031" + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7031"), "row-incomplete lamp,build")

    def test_what_quotes_the_journal(self):
        for tail, ok in (("\n~~~\njournal line\n~~~", True), ("\n```\nunclosed journal line", True),
                         ("\n> lamp-c0a4 lamp-voice[9]: listening_ready", True), ("\n```\n\n   \n```", False),
                         ("\n> a quote with no lamp", False), ("\n    indented, not fenced", False)):
            body = "ROW #7031 on lamp-c0a4 build 13031: PASS" + tail
            self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7031"), "row" if ok else "row-incomplete journal", tail)

    def test_a_whole_row_or_no_row_needed_beats_an_incomplete_one(self):
        short = c("writer-a", "ROW #7031 350a59035d")
        self.assertEqual(rows([short, c("writer-b", "ROW #7031 on lamp-c0a4 build 13031: PASS" + J)], HEAD, W, "7031"), "row")
        self.assertEqual(rows([short, c("writer-b", "READ-OK %s no row needed" % HEAD)], HEAD, W, "7031"), "no-row-needed")
        self.assertEqual(rows([short, c("writer-b", "READ-OK %s no row needed" % HEAD)], HEAD, W, "7031", switch_on=True),
                         "row-incomplete lamp,build,journal")


class NoRowNeeded(unittest.TestCase):
    def test_a_quoted_no_row_needed_is_mentioned_not_said(self):
        # 20 Nov (#8066): the Reviewer-lead's READ-OK said it would rather not call it "no row needed".
        for q in ('"no row needed"', "“no row needed”", "'no row needed'", "`no row needed`"):
            body = "READ-OK %s\n\nI'd rather not call it %s. The probe counts are its row." % (HEAD, q)
            self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7016"), "none", q)
        bold = "READ-OK %s\n\nSixth, 10:02: docs only, **no row needed**." % HEAD
        self.assertEqual(rows([c("writer-a", bold)], HEAD, W, "7016"), "no-row-needed")

    def test_in_a_read_ok_on_the_head(self):
        body = "READ-OK %s\n\nSixth, 10:02: docs only, no row needed." % HEAD
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7016"), "no-row-needed")
        # Either sha may be the shorter.
        self.assertEqual(rows([c("writer-a", "READ-OK %s No row needed." % HEAD[:10])], HEAD, W, "7016"), "no-row-needed")
        self.assertEqual(rows([c("writer-a", "READ-OK %s no row needed" % HEAD)], HEAD[:12], W, "7016"), "no-row-needed")

    def test_on_an_earlier_head_given_with_the_same_patch(self):
        body = "**READ-OK** `%s`\n\nSixth, 10:02: tests only, no row needed." % EARLIER
        self.assertEqual(rows([c("writer-a", body)], [HEAD, EARLIER], W, "7016"), "no-row-needed")

    def test_on_another_head_does_not(self):
        body = "READ-OK %s\n\nSixth, 10:02: no row needed." % OTHER
        self.assertEqual(rows([c("writer-a", body)], [HEAD, EARLIER], W, "7016"), "none")

    def test_a_read_ok_with_no_sha_does_not(self):
        self.assertEqual(rows([c("writer-a", "READ-OK, no row needed.")], HEAD, W, "7016"), "none")

    def test_outside_a_read_ok_does_not(self):
        for body in ("Sixth, 10:02: on %s, no row needed." % HEAD,
                     "HOLD %s: no row needed, but a P2" % HEAD,
                     # A marker later in the comment is not a first-line READ-OK.
                     "Sixth, 10:02, READ-OK %s: no row needed." % HEAD):
            self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7016"), "none", body)

    def test_quoted_or_fenced_does_not(self):
        for tail in ("\n> no row needed", "\n```\nno row needed\n```"):
            body = "READ-OK %s\n\nSixth, 10:02: read." % HEAD + tail
            self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7016"), "none", body)

    def test_a_row_is_preferred(self):
        cs = [c("writer-a", "READ-OK %s no row needed" % HEAD), c("writer-b", "ROW 7016" + WHOLE)]
        self.assertEqual(rows(cs, HEAD, W, "7016"), "row")


class Writers(unittest.TestCase):
    def test_a_non_writer_never_counts(self):
        for body in ("ROW 7016" + WHOLE, "lamp row for #7016" + WHOLE, "READ-OK %s no row needed" % HEAD):
            self.assertEqual(rows([c("stranger", body)], HEAD, W, "7016"), "none", body)

    def test_no_writers_fails_closed(self):
        self.assertEqual(rows([c("writer-a", "ROW 7016" + WHOLE)], HEAD, set(), "7016"), "none")

    def test_the_pr_body_never_counts(self):
        self.assertEqual(rows([{"login": "writer-a", "body": "ROW 7016" + WHOLE, "pr_body": True}], HEAD, W, "7016"), "none")

    def test_the_cli(self):
        with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
            f.write("# fetched 1\nwriter-a\n"); path = f.name
        try:
            def cli(body, *heads):
                return subprocess.run([sys.executable, "-I", os.path.join(HERE, "rows.py"), "--writers", path, "--pr", "7016", *heads],
                                      input=json.dumps(c("writer-a", body)) + "\n", capture_output=True, text=True).stdout.strip()
            self.assertEqual(cli("ROW 7016" + WHOLE, HEAD), "row")
            self.assertEqual(cli("ROW 7016 on build 12701", HEAD), "row-incomplete lamp,journal")
            self.assertEqual(cli("READ-OK %s no row needed" % EARLIER, HEAD, EARLIER), "no-row-needed")
            self.assertEqual(cli("READ-OK %s no row needed" % EARLIER, HEAD), "none")
            self.assertEqual(cli("READ-OK %s no row needed" % HEAD, "--switch-on", HEAD), "none")
            self.assertEqual(cli("ROW #7016 %s" % OTHER + WHOLE, "--switch-on", HEAD), "row-stale " + OTHER[:10])
            self.assertEqual(cli("ROW #7016 %s" % HEAD + WHOLE, "--switch-on", HEAD), "row")
        finally:
            os.unlink(path)


# 17 Nov (train 1009, #7364): a switch-on's ROW that names a commit counts only at the head or an earlier same-patch head.
class SwitchOnHead(unittest.TestCase):
    def test_the_1009_case_is_stale(self):
        head = "467781a23991c56cfbc6ba37578188494a23950c"
        body = "ROW #7364 9e6e84abcd5107f471e0e27592cd1ebd0228e145 on lamp-9adf build 13252: PASS" + J
        self.assertEqual(rows([c("writer-a", body)], head, W, "7364", switch_on=True), "row-stale 9e6e84abcd")

    def test_a_row_at_the_head_or_a_same_patch_head_counts(self):
        for sha in (HEAD, HEAD[:10], EARLIER, EARLIER[:7]):
            self.assertEqual(rows([c("writer-a", "ROW #7016 %s" % sha + WHOLE)], [HEAD, EARLIER], W, "7016", switch_on=True),
                             "row", sha)

    def test_another_patchs_commit_is_stale_in_every_form(self):
        for body in ("ROW #7016 %s" % OTHER, "ROW 7016 %s" % OTHER[:10], "**ROW #7016** `%s`" % OTHER[:12],
                     "**ROW #7016 %s**" % OTHER, "ROW #7016 at %s" % OTHER[:10]):
            self.assertEqual(rows([c("writer-a", body + WHOLE)], HEAD, W, "7016", switch_on=True),
                             "row-stale " + OTHER[:10], body)

    def test_a_row_naming_no_commit_counts_as_before(self):
        for body in ("ROW #7016", "ROW 7016:", "**ROW** #7016", "ROW #7016 12701"):
            self.assertEqual(rows([c("writer-a", body + WHOLE)], HEAD, W, "7016", switch_on=True), "row", body)

    def test_a_newer_row_at_the_head_lifts_a_stale_one(self):
        stale = c("writer-a", "ROW #7016 %s" % OTHER + WHOLE)
        self.assertEqual(rows([stale, c("writer-b", "ROW #7016 %s" % HEAD + WHOLE)], HEAD, W, "7016", switch_on=True), "row")
        self.assertEqual(rows([stale, c("writer-b", "Fifth, 09:51 GMT+7: lamp row for #7016" + WHOLE)], HEAD, W, "7016",
                              switch_on=True), "row")

    def test_a_stale_row_is_not_a_part_short_row(self):
        # An incomplete row at the head says what it lacks; a stale one alone says it is stale.
        stale = c("writer-a", "ROW #7016 %s" % OTHER + WHOLE)
        self.assertEqual(rows([stale, c("writer-b", "ROW #7016 %s on build 12701" % HEAD)], HEAD, W, "7016", switch_on=True),
                         "row-incomplete lamp,journal")

    def test_a_failed_stale_row_is_no_row(self):
        body = "ROW #7016 %s on lamp-52e6 build 12701: FAIL" % OTHER + J
        self.assertEqual(rows([c("writer-a", body)], HEAD, W, "7016", switch_on=True), "none")

    def test_without_a_switch_on_nothing_changes(self):
        self.assertEqual(rows([c("writer-a", "ROW #7016 %s" % OTHER + WHOLE)], HEAD, W, "7016"), "row")


if __name__ == "__main__":
    unittest.main()
