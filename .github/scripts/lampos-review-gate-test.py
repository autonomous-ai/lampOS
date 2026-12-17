#!/usr/bin/env python3
"""Offline tests of lampos-review-gate.py: no network, its API calls faked."""
import importlib.util
import json
import pathlib
import re
import sys
import unittest

SPEC = importlib.util.spec_from_file_location(
    "gate", pathlib.Path(__file__).with_name("lampos-review-gate.py"))
G = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(G)

HEAD = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678"
OLD = "0fedcba98765432100fedcba9876543210fedcba"
MINE = "<!-- harness-tab:x assignee:dee/pipeline -->"
THEIRS = "<!-- harness-tab:x assignee:dee/reviewer-1 -->"
THIRD = "<!-- harness-tab:x assignee:dee/reviewer-3 -->"
PM = "<!-- harness-tab:x assignee:dee/lampos-pm -->"


def note(at, body, login="deehw", association="OWNER", id=None):
    return {"created_at": f"2026-12-11T0{at}:00:00Z", "body": body, "user": {"login": login},
            "author_association": association, "id": id if id is not None else 7_000_000 + at}


def pr(body=MINE, login="deehw", ref="pipeline/x", head=HEAD, state="open", draft=False):
    return {"user": {"login": login}, "body": body, "head": {"sha": head, "ref": ref},
            "base": {"sha": OLD}, "state": state, "draft": draft}


class Verdicts(unittest.TestCase):
    def check(self, notes, request=None):
        return G.read_ok_at(G.verdicts(request or pr(), notes), HEAD)

    def test_a_readers_read_ok_at_the_head_passes(self):
        self.assertIsNone(self.check([note(1, f"READ-OK {HEAD} Reviewer 1\n{THEIRS}")]))

    def test_the_first_ten_hex_name_the_head(self):
        self.assertIsNone(self.check([note(1, f"READ-OK at `{HEAD[:10]}`, Reviewer 3\n{THEIRS}")]))

    def test_a_read_ok_at_an_older_head_does_not(self):
        self.assertIn("no READ-OK at the head", self.check([note(1, f"READ-OK {OLD}\n{THEIRS}")]))

    def test_the_authors_own_read_ok_does_not_count(self):
        self.assertIn("the author's", self.check([note(1, f"READ-OK {HEAD}\n{MINE}")]))

    def test_another_team_account_is_another_reader(self):
        self.assertIsNone(self.check([note(1, f"READ-OK {HEAD}\n{MINE}", login="teammate", association="MEMBER")]))

    def test_an_outside_accounts_read_ok_is_passed_over(self):
        for outside in ("NONE", "CONTRIBUTOR", "FIRST_TIMER", "FIRST_TIME_CONTRIBUTOR", "MANNEQUIN", None):
            why = self.check([note(1, f"READ-OK {HEAD}", login="stranger", association=outside)])
            self.assertIn("no READ-OK", why, outside)

    def test_an_outside_accounts_hold_is_passed_over(self):
        notes = [note(1, f"READ-OK {HEAD}\n{THEIRS}"), note(2, f"HOLD {HEAD}", login="stranger", association="NONE")]
        self.assertIsNone(self.check(notes))

    def test_a_hold_after_the_read_ok_stands(self):
        why = self.check([note(1, f"READ-OK {HEAD}\n{THEIRS}"), note(2, f"HOLD {HEAD} Reviewer 3")])
        self.assertIn("HOLD", why)

    def test_the_holders_own_read_ok_lifts_its_hold(self):
        self.assertIsNone(self.check([note(1, f"HOLD {OLD}\n{THEIRS}"), note(2, f"READ-OK {HEAD}\n{THEIRS}")]))

    def test_another_readers_read_ok_does_not_lift_a_hold(self):
        # joining.md: "A HOLD still blocks until its writer lifts it" (#9674 c7640975805, point 4).
        why = self.check([note(1, f"HOLD {OLD}\n{THIRD}", id=111), note(2, f"READ-OK {HEAD}\n{THEIRS}")])
        self.assertIn("HOLD (c111)", why)

    def test_a_reviewer_accounts_hold_is_lifted_only_by_that_account(self):
        notes = [note(1, f"HOLD {OLD}", login="lead", association="COLLABORATOR"),
                 note(2, f"READ-OK {HEAD}\n{THEIRS}")]
        self.assertIn("HOLD", self.check(notes))
        notes.append(note(3, f"READ-OK {OLD}", login="lead", association="COLLABORATOR"))
        self.assertIsNone(self.check(notes))

    def test_the_holders_read_ok_at_an_older_commit_lifts_it_and_the_head_still_needs_one(self):
        notes = [note(1, f"HOLD {OLD}\n{THIRD}"), note(2, f"READ-OK {OLD}\n{THIRD}")]
        self.assertIn("no READ-OK at the head", self.check(notes))
        self.assertIsNone(self.check(notes + [note(3, f"READ-OK {HEAD}\n{THEIRS}")]))

    def test_the_pms_recorded_lift_lifts_the_hold_it_names(self):
        notes = [note(1, f"HOLD {OLD}", login="lead", association="COLLABORATOR", id=7610898239),
                 note(2, f"READ-OK {HEAD}\n{THEIRS}")]
        lift = f"PM-LIFT c7610898239\nWhy: every point met, checked by name.\n{PM}"
        self.assertIsNone(self.check(notes + [note(3, lift)]))
        # A later retraction makes it stand again; a lift after that lifts it once more.
        stands = f"PM-HOLD-STANDS c7610898239\n{PM}"
        self.assertIn("HOLD (c7610898239)", self.check(notes + [note(3, lift), note(4, stands)]))
        self.assertIsNone(self.check(notes + [note(3, lift), note(4, stands), note(5, lift)]))

    def test_a_writers_newer_hold_takes_the_place_of_their_older_one(self):
        # #10098: the Reviewer-lead held at one head, then again at the next; the PM lifted the newer one.
        notes = [note(1, f"HOLD {OLD}", login="lead", association="COLLABORATOR", id=7610548680),
                 note(2, f"HOLD {HEAD}", login="lead", association="COLLABORATOR", id=7610898239),
                 note(3, f"READ-OK {HEAD}\n{THIRD}")]
        self.assertIn("HOLD (c7610898239)", self.check(notes))
        self.assertIsNone(self.check(notes + [note(4, f"PM-LIFT c7610898239\n{PM}")]))

    def test_a_renamed_roles_read_ok_lifts_its_old_hold(self):
        old = "<!-- harness-tab:x assignee:dee/tests-etc -->"
        notes = [note(1, f"HOLD {OLD}\n{old}"), note(2, f"READ-OK {HEAD}\n{MINE}", login="teammate",
                                                         association="MEMBER")]
        self.assertIsNone(self.check(notes))

    def test_one_accounts_unmarked_roles_are_told_apart(self):
        # The Reviewer-lead's P1-1 on #10318: Builder 4's HOLD isn't lifted by Third's READ-OK on the same account.
        notes = [note(1, f"**HOLD** at `{HEAD[:10]}`, Builder 4"), note(2, f"READ-OK {HEAD}\n{THEIRS}"),
                 note(3, f"**READ-OK at `{HEAD[:10]}`** (Third, Builder #3)")]
        self.assertIn("HOLD", self.check(notes))
        self.assertIsNone(self.check(notes + [note(4, f"**READ-OK at `{HEAD[:10]}`**, Builder 4")]))

    def test_the_reviewer_leads_hold_is_not_lifted_by_another_role_on_that_account(self):
        lead = dict(login="lead", association="COLLABORATOR")
        notes = [note(1, f"HOLD {HEAD}\nReviewer-lead, 12:05", **lead), note(2, f"READ-OK {HEAD}\n{THEIRS}"),
                 note(3, f"READ-OK at {HEAD[:10]} (memory owner)", **lead)]
        self.assertIn("HOLD", self.check(notes))
        self.assertIsNone(self.check(notes + [note(4, f"READ-OK {HEAD}\nReviewer-lead, 12:40", **lead)]))

    def test_an_unsigned_hold_is_lifted_only_by_the_pm(self):
        notes = [note(1, f"**HOLD** at `{HEAD[:10]}` until the run lands", id=4242424),
                 note(2, f"READ-OK {HEAD}\n{THEIRS}"),
                 note(3, f"**READ-OK** at `{HEAD[:10]}`, looks fine now")]
        self.assertIn("HOLD (c4242424)", self.check(notes))
        self.assertIsNone(self.check(notes + [note(4, f"PM-LIFT c4242424\n{PM}")]))

    def test_a_read_ok_quoted_below_the_first_line_lifts_nothing(self):
        # P2-1: a later line naming an old read is no lift.
        lead = dict(login="lead", association="COLLABORATOR")
        notes = [note(1, f"HOLD {HEAD}", **lead), note(2, f"READ-OK {HEAD}\n{THEIRS}"),
                 note(3, f"Note on the rebase:\nREAD-OK {OLD} was my read at the old head; HOLD stands", **lead)]
        self.assertIn("HOLD", self.check(notes))

    def test_negated_future_asked_or_marked_pm_lifts_lift_nothing(self):
        # P1-2: each of these left the HOLD standing in the Reviewer-lead's probe, as it must.
        hold = note(1, f"HOLD {HEAD}", login="lead", association="COLLABORATOR", id=1111111)
        read = note(2, f"READ-OK {HEAD}\n{THEIRS}")
        for text in ("PM: the HOLD (c1111111) is not lifted by the PM.",
                     "PM: the HOLD (c1111111) will be lifted by the PM once the run lands.",
                     "PM asks: should the HOLD (c1111111) be lifted by the PM?",
                     "PMs note: hold (c1111111) can be lifted by the pm later",
                     f"PM watch: the HOLD (c1111111) was NOT lifted by the PM\n{THIRD}",
                     f"PM, 09:00: the HOLD (c1111111) is lifted by the PM.\n{THIRD}",
                     "PM, 09:00: is the HOLD (c1111111) is lifted by the PM?",
                     "pm, 09:00: the HOLD (c1111111) is lifted by the PM."):
            self.assertIn("HOLD (c1111111)", self.check([hold, read, note(3, text)]), text)
        self.assertIsNone(self.check([hold, read, note(3, f"PM-LIFT c1111111\n{PM}")]))

    def test_a_role_only_mentioned_is_not_the_signer(self):
        # The Reviewer-lead's second read of #10318, P1-1: both probes left the HOLD lifted.
        notes = [note(1, f"**HOLD** at `{HEAD[:10]}`, Builder 4", id=111), note(2, f"READ-OK {HEAD}\n{THEIRS}"),
                 note(3, f"**READ-OK at `{HEAD[:10]}`**: Builder 4's HOLD is answered (Third)")]
        self.assertIn("HOLD (c111)", self.check(notes))
        lead = dict(login="lead", association="COLLABORATOR")
        notes = [note(1, f"HOLD {HEAD}\nReviewer-lead, 09:24", id=222, **lead), note(2, f"READ-OK {HEAD}\n{THEIRS}"),
                 note(3, f"READ-OK at {HEAD[:10]}, the Reviewer-lead's P1 fixed (memory owner)", **lead)]
        self.assertIn("HOLD (c222)", self.check(notes))

    def test_who_signs_a_comment(self):
        def writer(body, login="deehw"):
            return G.writer_of({"user": {"login": login}}, body)
        # #9697 c7588502542's first line: Quiet is mentioned, Third signs.
        self.assertEqual(writer("**READ-OK** on Quiet's TOPICS amendment (it isn't the PM's Amendment 10). "
                                "Third"), ("deehw", "third"))
        self.assertEqual(writer(f"HOLD {HEAD}\nReviewer-lead, 9:24 PM"), ("deehw", "reviewer lead"))
        self.assertEqual(writer(f"READ-OK {HEAD}, for the PM's ask, Reviewer 1"), ("deehw", "reviewer 1"))
        # Two roles signed, as "Third (Builder #3)": not told apart, so only the PM lifts its HOLD.
        self.assertEqual(writer(f"**READ-OK at `{HEAD[:10]}`** (Third, Builder #3)"), ("deehw", None))
        self.assertEqual(writer(f"READ-OK {HEAD}"), ("deehw", "bare"))
        self.assertEqual(writer(f"READ-OK {HEAD}\n{THEIRS}"), "dee/reviewer-1")

    def test_only_the_pm_lift_token_lifts_and_every_sentence_is_talk(self):
        # The PM on #10318 (c7643515656): a bare first line, in a comment with the PM's marker. Every sentence
        # form the Reviewer-lead's reads found, the old exact sentence included, now lifts nothing.
        hold = note(1, f"HOLD {HEAD}", login="lead", association="COLLABORATOR", id=1111111)
        read = note(2, f"READ-OK {HEAD}\n{THEIRS}")
        for text in ("PM: Pipeline asks whether (c1111111) is lifted by the PM.",
                     "PM: (c1111111) is lifted by the PM when the run lands.",
                     "PM: (c1111111) is lifted by the PM after Builder 4 re-reads.",
                     "PM: the HOLD (c1111111) is lifted by the PM when the run lands.",
                     "PM: the HOLD (c1111111) is lifted by the PM, once Builder 4 re-reads.",
                     "PM: Pipeline wrote that the HOLD (c1111111) is lifted by the PM.",
                     "PM, 09:40: **the Reviewer-lead's HOLD at `71f8808255` (c1111111) is lifted by the PM,** "
                     "under joining.md's rule.",
                     f"PM: the HOLD (c1111111) is lifted by the PM.\n{PM}",
                     f"Why it can go:\nPM-LIFT c1111111\n{PM}",
                     f"PM-LIFT c1111111 once the run lands\n{PM}",
                     "PM-LIFT c1111111",
                     f"PM-LIFT c1111111\n{THIRD}",
                     f"> PM-LIFT c1111111\n{PM}"):
            self.assertIn("HOLD (c1111111)", self.check([hold, read, note(3, text)]), text)
        for text in (f"PM-LIFT c1111111\n{PM}", f"**PM-LIFT c1111111**\nThe ledger has its line.\n{PM}"):
            self.assertIsNone(self.check([hold, read, note(3, text)]), text)
        # Someone else's comment with the PM's token and marker but from outside the team: nothing.
        outside = note(3, f"PM-LIFT c1111111\n{PM}", login="stranger", association="NONE")
        self.assertIn("HOLD", self.check([hold, read, outside]))

    def test_a_mention_out_of_a_signatures_place_is_not_the_signer(self):
        # The Reviewer-lead's P3-1 on #10318: each probe lifted Builder 4's HOLD; now each leaves it standing.
        notes = [note(1, f"**HOLD** at `{HEAD[:10]}`, Builder 4", id=111), note(2, f"READ-OK {HEAD}\n{THEIRS}")]
        for text in (f"**READ-OK at `{HEAD[:10]}`**: **Builder 4**'s HOLD is answered",
                     f"**READ-OK at `{HEAD[:10]}`**: `Builder 4`'s HOLD is answered",
                     f"**READ-OK at `{HEAD[:10]}`**: Builder 4' s P2 fixed",
                     f"READ-OK at {HEAD[:10]}: re Builder 4 P2, fixed",
                     f"READ-OK at {HEAD[:10]}: cc Builder 4",
                     f"READ-OK at {HEAD[:10]}: @Builder 4 fixed",
                     f"READ-OK at {HEAD[:10]}: Builder 4: your P2 is fixed",
                     f"READ-OK at {HEAD[:10]}, Builder 4 HOLD answered, memory-builder",
                     f"READ-OK at {HEAD[:10]}, Builder 4 asked for it; skill-builder"):
            self.assertIn("HOLD (c111)", self.check(notes + [note(3, text)]), text)
        # Signed with a parenthesis or a dash after it (#10310's HOLD and its lift, c7642003504, c7643369473).
        held = note(1, f"**HOLD** at `{HEAD[:10]}`, Builder 4 (the stop and cut-in paths, the PM's ask). One P2.", id=111)
        lifted = note(3, f"**READ-OK {HEAD}**, Builder 4, for the stop and cut-in paths. **My HOLD is lifted.**")
        self.assertIsNone(self.check([held, notes[1], lifted]))
        self.assertIsNone(self.check([held, notes[1], note(3, f"READ-OK {HEAD[:10]}, Builder 4 \u2014 a delta read")]))
        # Builder 4's own READ-OK, signed in a signature's place, lifts it.
        self.assertIsNone(self.check(notes + [note(3, f"READ-OK at {HEAD[:10]}, Builder 4, 10:05")]))

    def test_a_verdict_below_the_first_line_is_no_verdict(self):
        # The Reviewer-lead's P3 (in the base too): a READ-OK on a later line counted at the head, and a bare
        # first-line HOLD above one was read as that READ-OK.
        self.assertIn("no READ-OK", self.check([note(1, f"Note:\nREAD-OK {HEAD} would need a re-run\n{THEIRS}")]))
        why = self.check([note(1, f"READ-OK {HEAD}\n{THEIRS}"), note(2, f"HOLD\nREAD-OK {HEAD} was the old read\n{THIRD}")])
        self.assertIn("HOLD", why)

    def test_a_pm_lift_naming_another_hold_lifts_nothing(self):
        notes = [note(1, f"HOLD {OLD}", login="lead", association="COLLABORATOR", id=7610898239),
                 note(2, f"READ-OK {HEAD}\n{THEIRS}"),
                 note(3, f"PM-LIFT c7600000000\n{PM}")]
        self.assertIn("HOLD (c7610898239)", self.check(notes))

    def test_only_the_pm_records_a_lift(self):
        notes = [note(1, f"HOLD {OLD}", login="lead", association="COLLABORATOR", id=7610898239),
                 note(2, f"READ-OK {HEAD}\n{THEIRS}"),
                 note(3, f"PM-LIFT c7610898239\n{MINE}"),
                 note(4, f"PM-LIFT c7610898239\n{PM}", login="stranger", association="NONE")]
        self.assertIn("HOLD", self.check(notes))

    def test_a_read_ok_at_an_earlier_head_with_the_same_patch_carries(self):
        notes = [note(1, f"READ-OK {OLD}\n{THEIRS}")]
        found = G.verdicts(pr(), notes)
        self.assertIsNone(G.read_ok_at(found, HEAD, same=lambda read, at: read == OLD and at == HEAD))
        self.assertIn("no READ-OK at the head", G.read_ok_at(found, HEAD, same=lambda read, at: False))

    def test_the_authors_read_ok_is_never_carried(self):
        found = G.verdicts(pr(), [note(1, f"READ-OK {OLD}\n{MINE}")])
        self.assertIn("no READ-OK at the head", G.read_ok_at(found, HEAD, same=lambda read, at: True))

    def test_a_carried_read_ok_does_not_lift_another_writers_hold(self):
        found = G.verdicts(pr(), [note(1, f"READ-OK {OLD}\n{THEIRS}"), note(2, f"HOLD {HEAD}\n{THIRD}")])
        self.assertIn("HOLD", G.read_ok_at(found, HEAD, same=lambda read, at: True))

    def test_a_hold_naming_no_commit_still_holds(self):
        why = self.check([note(1, f"READ-OK {HEAD}\n{THEIRS}"), note(2, "HOLD — the archive is not sealed")])
        self.assertIn("HOLD", why)

    def test_a_comments_first_verdict_is_its_verdict(self):
        # A READ-OK that names the HOLD it lifts is a READ-OK.
        self.assertIsNone(self.check([note(1, f"READ-OK {HEAD}: lifts my HOLD {OLD}\n{THEIRS}")]))

    def test_a_read_ask_is_no_verdict(self):
        self.assertIn("no READ-OK", self.check([note(1, f"READ ASK {HEAD}")]))

    def test_the_pipeline_form_counts(self):
        self.assertIsNone(self.check([note(1, f"Pipeline: **READ-OK at {HEAD[:12]}**\n{THEIRS}")]))


class SamePatch(unittest.TestCase):
    """A plain rebase keeps a read: each commit's own +/- lines identical (joining.md)."""

    def setUp(self):
        self.saved = G.api
        # Two heads, each adding two commits to lamp-voice; their per-commit patches by commit.
        self.commits = {"read": ["r1", "r2"], "head": ["h1", "h2"]}
        self.files = {
            "r1": [{"filename": "a.rs", "patch": "@@ -1,2 +1,2 @@\n x\n-old\n+new", "changes": 2}],
            "r2": [{"filename": "b.md", "patch": "@@ -9 +9 @@ context\n-b\n+c", "changes": 2}],
            # The same lines on other line numbers and context: a plain rebase.
            "h1": [{"filename": "a.rs", "patch": "@@ -40,2 +41,2 @@\n y\n-old\n+new", "changes": 2}],
            "h2": [{"filename": "b.md", "patch": "@@ -19 +20 @@ other\n-b\n+c", "changes": 2}],
        }

        def api(path, raw=False):
            if f"/compare/{G.BASE_BRANCH}..." in path:
                ref = path.rsplit("...", 1)[1]
                listed = self.commits[ref]
                return {"commits": [{"sha": c} for c in listed], "total_commits": len(listed)}
            ref = path.rsplit("/", 1)[1]
            if ref in ("read", "head"):
                return {"sha": ref}
            return {"files": self.files[ref]}
        G.api = api

    def tearDown(self):
        G.api = self.saved

    def test_a_plain_rebase_is_the_same_patch(self):
        self.assertTrue(G.same_patch("read", "head"))

    def test_a_changed_line_is_not(self):
        self.files["h2"][0]["patch"] = "@@ -19 +20 @@\n-b\n+d"
        self.assertFalse(G.same_patch("read", "head"))

    def test_an_added_commit_is_not(self):
        self.commits["head"].append("h3")
        self.files["h3"] = [{"filename": "c.md", "patch": "@@ -1 +1 @@\n+x", "changes": 1}]
        self.assertFalse(G.same_patch("read", "head"))

    def test_the_same_lines_in_another_file_are_not(self):
        self.files["h1"][0]["filename"] = "z.rs"
        self.assertFalse(G.same_patch("read", "head"))

    def test_a_file_with_no_patch_given_is_never_carried(self):
        self.files["h1"][0] = {"filename": "a.bin", "changes": 2, "status": "modified"}
        self.files["r1"][0] = {"filename": "a.bin", "changes": 2, "status": "modified"}
        self.assertFalse(G.same_patch("read", "head"))

    def test_a_read_ok_naming_no_commit_here_carries_nothing(self):
        def api(path, raw=False):
            raise RuntimeError(f"gh api {path}: gh: No commit found for SHA: 18a05f777b9 (HTTP 422)")
        G.api = api
        self.assertFalse(G.same_patch("18a05f777b9", "head"))

    def test_another_api_error_is_not_taken_as_a_different_patch(self):
        def api(path, raw=False):
            raise RuntimeError(f"gh api {path}: HTTP 502")
        G.api = api
        with self.assertRaises(RuntimeError):
            G.same_patch("read", "head")

    def test_too_many_commits_are_never_compared(self):
        self.commits["read"] = [f"r{i}" for i in range(G.MOST_COMMITS + 1)]
        self.commits["head"] = [f"h{i}" for i in range(G.MOST_COMMITS + 1)]
        self.assertFalse(G.same_patch("read", "head"))


class Readme(unittest.TestCase):
    def setUp(self):
        self.files = {}

        def api(path, raw=False):
            if path.startswith(f"repos/{G.REPO}/compare/"):
                return {"merge_base_commit": {"sha": "base"},
                        "files": [{"filename": f, "patch": patch} for f, (_, _, patch) in self.files.items()]}
            name, ref = path.split("/contents/")[1].split("?ref=")
            before, after, _ = self.files[name]
            return before if ref == "base" else after
        G.api = api

    def test_a_longer_readme_is_flagged(self):
        self.files["README.md"] = ("a\nb\n", "a\nb\nc\n", "+c")
        self.assertEqual(G.readme_flags(OLD, HEAD), ["README.md longer (2 -> 3 lines)"])

    def test_a_shorter_readme_is_not(self):
        self.files["README.md"] = ("a\nb\n", "a\n", "-b")
        self.assertEqual(G.readme_flags(OLD, HEAD), [])

    def test_the_front_pages_diagrams_section_is_not_counted(self):
        # The product owner, 16 Dec 2026: the front page carries the full diagrams in that section.
        before = "# lampOS\n## How your robot works\nx\n## Reference\ny\n"
        after = "# lampOS\n## How your robot works\nx\nz\n### How you build for it\nz\n## Reference\ny\n"
        self.files["README.md"] = (before, after, "+z\n+### How you build for it\n+z")
        self.assertEqual(G.readme_flags(OLD, HEAD), [])

    def test_the_front_page_outside_that_section_is_counted(self):
        before = "# lampOS\n## How your robot works\nx\n## Reference\ny\n"
        for after in ("# lampOS\nz\n## How your robot works\nx\n## Reference\ny\n",   # above the section
                      "# lampOS\n## How your robot works\nx\n## Reference\ny\nz\n"):  # below it
            self.files["README.md"] = (before, after, "+z")
            self.assertEqual(G.readme_flags(OLD, HEAD), ["README.md longer (3 -> 4 lines)"], after)

    def test_the_guides_section_of_that_name_is_counted(self):
        # The exception is the front page's alone: the guide's start page is counted whole.
        before = "# Guide\n## How your robot works\nx\n## Reference\ny\n"
        after = "# Guide\n## How your robot works\nx\nz\n## Reference\ny\n"
        self.files["sdk/README.md"] = (before, after, "+z")
        self.assertEqual(G.readme_flags(OLD, HEAD), ["sdk/README.md longer (5 -> 6 lines)"])

    def test_a_longer_part_one_is_flagged(self):
        before = "# Guide\n## Part 1\nx\n## Part 2\ny\n"
        after = "# Guide\n## Part 1\nx\nz\n## Part 2\n"
        self.files["sdk/guide/tutorials/README.md"] = (before, after, "+z")
        self.assertEqual(G.readme_flags(OLD, HEAD), ["sdk/guide/tutorials/README.md Part 1 longer (2 -> 3 lines)"])

    def test_an_added_ros_line_is_flagged(self):
        self.files["sdk/README.md"] = ("a\n", "b\n", "-a\n+b, like ROS")
        self.assertEqual(G.readme_flags(OLD, HEAD), ["sdk/README.md adds ROS"])

    def test_the_lamps_own_readme_is_not_ruled(self):
        self.files["os/README.md"] = ("a\n", "a\nb\nROS\n", "+b\n+ROS")
        self.assertEqual(G.readme_flags(OLD, HEAD), [])


class TextLane(unittest.TestCase):
    def test_the_real_filters_and_both_sides_of_renames(self):
        docs = [{"filename": "os/docs/joining.md"}, {"filename": "team/goals/dashboard.html"}]
        self.assertTrue(G.text_only(docs, 2))
        self.assertFalse(G.text_only([], 0))
        self.assertFalse(G.text_only(docs, 3))
        for path in ("os/docs/switches.md", "os/docs/install.md", "sdk/README.md",
                     "skills/move/SKILL.md", "os/goals/x.html", "team/builders/x.html", "code.py"):
            with self.subTest(path=path):
                self.assertFalse(G.text_only(docs + [{"filename": path}], 3))
                self.assertFalse(G.text_only([dict(docs[0], previous_filename=path)], 1))

    def test_only_the_read_is_waived(self):
        from unittest.mock import patch
        request = dict(pr(), changed_files=1)
        change = {"filename": "os/docs/joining.md"}
        compare = {"files": [change], "merge_base_commit": {"sha": OLD}}
        with patch.object(G, "api", lambda path: compare if "/compare/" in path else request), \
                patch.object(G, "comments", return_value=[]) as comments:
            self.assertTrue(G.gate(1)[0])
            comments.return_value = [note(1, f"HOLD {HEAD}\n{THEIRS}")]
            self.assertIn("HOLD", G.gate(1)[1])
            comments.return_value = []
            change["filename"] = "os/docs/switches.md"
            self.assertIn("no READ-OK", G.gate(1)[1])


class Trains(unittest.TestCase):
    def test_a_train_is_this_repositorys_branch(self):
        request = pr(ref="first/train-tk")
        request["head"]["repo"] = {"full_name": G.REPO}
        self.assertTrue(G.is_train(request))

    def test_a_forks_branch_named_like_a_train_is_not_one(self):
        request = pr(ref="first/train-tk")
        request["head"]["repo"] = {"full_name": "stranger/lampOS"}
        self.assertFalse(G.is_train(request))


class FailsClosed(unittest.TestCase):
    """The gate posts a failing status when it cannot judge."""

    def run_main(self, argv, raises, head=HEAD):
        import sys
        calls = []
        saved = (G.gate, G.set_status, G.api, sys.argv)
        try:
            def gate(number):
                raise raises
            G.gate = gate
            G.set_status = lambda sha, passes, why: calls.append((sha, passes, why))
            G.api = lambda path, raw=False: {"head": {"sha": head}}
            sys.argv = ["gate", *argv]
            code = G.main()
        finally:
            G.gate, G.set_status, G.api, sys.argv = saved
        return code, calls

    def test_an_unexpected_error_posts_a_failure_on_the_given_commit(self):
        code, calls = self.run_main(["--pr", "1", "--status-sha", OLD], KeyError("head"))
        self.assertEqual(code, 2)
        self.assertEqual([(sha, passes) for sha, passes, _ in calls], [(OLD, False)])

    def test_an_unexpected_error_posts_a_failure_on_the_pull_requests_head(self):
        code, calls = self.run_main(["--pr", "1", "--status-head"], TypeError("None"))
        self.assertEqual(code, 2)
        self.assertEqual([(sha, passes) for sha, passes, _ in calls], [(HEAD, False)])

    def test_an_api_error_fails_too(self):
        code, calls = self.run_main(["--pr", "1", "--status-sha", OLD], RuntimeError("gh api"))
        self.assertEqual((code, calls[0][1]), (2, False))

    def test_a_train_that_cannot_be_judged_fails_on_its_own_head(self):
        import sys
        calls = []
        saved = (G.gate, G.set_status, G.api, G.trains_listing, sys.argv)
        try:
            def gate(number):
                if number == 99:
                    raise KeyError("head")
                return True, "ok", HEAD
            G.gate = gate
            G.set_status = lambda sha, passes, why: calls.append((sha, passes))
            G.api = lambda path, raw=False: {"head": {"sha": "9" * 40 if path.endswith("/99") else HEAD}}
            G.trains_listing = lambda number: [99, 98]
            sys.argv = ["gate", "--pr", "1", "--status-head", "--also-trains"]
            code = G.main()
        finally:
            G.gate, G.set_status, G.api, G.trains_listing, sys.argv = saved
        # The member keeps its pass; train 99 fails on its own head; train 98 is still judged.
        self.assertEqual(code, 2)
        self.assertEqual(calls, [(HEAD, True), ("9" * 40, False), (HEAD, True)])

    def test_without_a_status_flag_nothing_is_posted(self):
        code, calls = self.run_main(["--pr", "1"], ValueError("x"))
        self.assertEqual((code, calls), (2, []))


class Judged(unittest.TestCase):
    """A run that overlaps a newer one judges again before it posts (no cancelled runs, the PM, 12 Dec)."""

    def run_judged(self, states, verdicts):
        saved = (G.gate, G.snapshot)
        try:
            calls = iter(verdicts)
            states = iter(states)
            G.gate = lambda number: next(calls)
            G.snapshot = lambda number: next(states)
            return G.settled(1)
        finally:
            G.gate, G.snapshot = saved

    def test_an_unchanged_pull_request_is_judged_once(self):
        self.assertEqual(self.run_judged(["a", "a"], [(True, "ok", HEAD)]), (True, "ok", HEAD))

    def test_a_change_during_the_judgment_is_judged_again(self):
        # A HOLD came while the first judgment read the comments: the second one sees it.
        got = self.run_judged(["a", "b", "b", "b"], [(True, "ok", HEAD), (False, "HOLD", HEAD)])
        self.assertEqual(got, (False, "HOLD", HEAD))

    def test_only_pushes_can_supersede_each_other(self):
        workflow = pathlib.Path(__file__).parents[1] / "workflows" / "lampos-review-gate.yml"
        if not workflow.is_file():
            # A checkout of the scripts alone: nothing to read here, and the gate must still judge.
            self.skipTest("the workflow is not in this checkout")
        text = workflow.read_text()
        self.assertIn("github.event.action == 'synchronize' && github.event.pull_request.number || github.run_id", text)
        self.assertIn("cancel-in-progress: ${{ github.event.action == 'synchronize' }}", text)


class MergeGroup(unittest.TestCase):
    def test_a_queue_ref_names_its_pull_request(self):
        found = G.QUEUE_REF.search("refs/heads/gh-readonly-queue/lamp-voice/pr-10156-" + HEAD)
        self.assertEqual(found.group(1), "10156")

    def test_a_trains_body_lists_its_members(self):
        body = "PRs in order, each at its READ-OK'd head (own commits only): #10156 `5dd344547e` #10039 `840ccc3288`"
        self.assertEqual(G.MEMBER.findall(body), [("10156", "5dd344547e"), ("10039", "840ccc3288")])


class CommentTrigger(unittest.TestCase):
    def test_parser_verdicts_schedule_create_edit_and_delete(self):
        path = pathlib.Path(__file__).parents[1] / "workflows/lampos-review-gate.yml"
        if not path.exists():
            self.skipTest("scripts-only checkout")
        workflow = path.read_text().split("\n  start:")[0]
        self.assertIn("types: [created, edited, deleted]", workflow)

        def prefixes(field):
            pattern = rf"startsWith\(github\.event\.{re.escape(field)}, (fromJSON\()?'([^']+)'\)?\)"
            return tuple(json.loads(value) if encoded else value
                         for encoded, value in re.findall(pattern, workflow))

        current, previous = prefixes("comment.body"), prefixes("changes.body.from")

        def schedules(body, old=""):
            return body.startswith(current) or old.startswith(previous)

        whitespace = [chr(i) for i in range(sys.maxunicode + 1) if chr(i).isspace()]
        for lead in ["", "  ", "\n \n"] + whitespace:
            for token in ("HOLD " + HEAD, "Pipeline:  READ-OK " + HEAD, "***  HOLD",
                          "PM-LIFT c777777", "** PM-HOLD-STANDS c777777 **"):
                body = lead + token + "\n" + PM
                with self.subTest(body=body):
                    self.assertTrue(G.verdicts(pr(), [note(1, body)]))
                    self.assertTrue(schedules(body))  # Create or delete
                    self.assertTrue(schedules(body, "discussion"))
                    self.assertTrue(schedules("discussion", body))
        self.assertFalse(schedules("READ ASK " + HEAD, "discussion\nHOLD " + HEAD))


if __name__ == "__main__":
    unittest.main()
