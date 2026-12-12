#!/usr/bin/env python3
"""Offline tests of lampos-review-gate.py: no network, its API calls faked."""
import importlib.util
import pathlib
import unittest

SPEC = importlib.util.spec_from_file_location(
    "gate", pathlib.Path(__file__).with_name("lampos-review-gate.py"))
G = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(G)

HEAD = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678"
OLD = "0fedcba98765432100fedcba9876543210fedcba"
MINE = "<!-- harness-tab:x assignee:dee/pipeline -->"
THEIRS = "<!-- harness-tab:x assignee:dee/reviewer-1 -->"


def note(at, body, login="deehw", association="OWNER"):
    return {"created_at": f"2026-12-11T0{at}:00:00Z", "body": body, "user": {"login": login},
            "author_association": association}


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

    def test_a_read_ok_after_a_hold_lifts_it(self):
        self.assertIsNone(self.check([note(1, f"HOLD {OLD}"), note(2, f"READ-OK {HEAD}\n{THEIRS}")]))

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

    def test_a_longer_part_one_is_flagged(self):
        before = "# Guide\n## Part 1\nx\n## Part 2\ny\n"
        after = "# Guide\n## Part 1\nx\nz\n## Part 2\n"
        self.files["lampOS/dev/tutorials/README.md"] = (before, after, "+z")
        self.assertEqual(G.readme_flags(OLD, HEAD), ["lampOS/dev/tutorials/README.md Part 1 longer (2 -> 3 lines)"])

    def test_an_added_ros_line_is_flagged(self):
        self.files["lampOS/dev/README.md"] = ("a\n", "b\n", "-a\n+b, like ROS")
        self.assertEqual(G.readme_flags(OLD, HEAD), ["lampOS/dev/README.md adds ROS"])

    def test_the_lamps_own_readme_is_not_ruled(self):
        self.files["lampOS/README.md"] = ("a\n", "a\nb\nROS\n", "+b\n+ROS")
        self.assertEqual(G.readme_flags(OLD, HEAD), [])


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

    def test_the_workflow_cancels_no_run(self):
        workflow = pathlib.Path(__file__).parents[1] / "workflows" / "lampos-review-gate.yml"
        if not workflow.is_file():
            # A checkout of the scripts alone: nothing to read here, and the gate must still judge.
            self.skipTest("the workflow is not in this checkout")
        self.assertNotIn("cancel-in-progress: true", workflow.read_text())


class MergeGroup(unittest.TestCase):
    def test_a_queue_ref_names_its_pull_request(self):
        found = G.QUEUE_REF.search("refs/heads/gh-readonly-queue/lamp-voice/pr-10156-" + HEAD)
        self.assertEqual(found.group(1), "10156")

    def test_a_trains_body_lists_its_members(self):
        body = "PRs in order, each at its READ-OK'd head (own commits only): #10156 `5dd344547e` #10039 `840ccc3288`"
        self.assertEqual(G.MEMBER.findall(body), [("10156", "5dd344547e"), ("10039", "840ccc3288")])


if __name__ == "__main__":
    unittest.main()
