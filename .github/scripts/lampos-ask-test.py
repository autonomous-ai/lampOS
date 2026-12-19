"""Exercise READ ASK delivery both before and after the PR run finishes."""
from pathlib import Path
import runpy
import unittest
from unittest.mock import Mock

ask = runpy.run_path(str(Path(__file__).with_name("lampos-ask.py")))["main"].__globals__
SHA = "1" * 40
NOTE = dict(author_association="MEMBER", body=f"READ ASK {SHA}")
PR = dict(number=7, state="open", created_at="2026-12-15T00:00:00Z", base=dict(ref="lamp-voice"),
          head=dict(sha=SHA, ref="topic", repo=dict(id=2)))


class Request(unittest.TestCase):
    def test_asks_only_start_deferred_tests_and_edits_still_revoke_verdicts(self):
        workflow = Path(__file__).parents[1] / "workflows" / "lampos-review-gate.yml"
        if not workflow.is_file():
            self.skipTest("scripts-only checkout")
        gate, start = workflow.read_text().split("\n  start:")
        condition = gate.split("    if: >-")[1].split("    runs-on:")[0]
        self.assertNotIn("READ ASK", condition)
        self.assertIn("startsWith(github.event.comment.body, 'READ ASK ')", start)
        for queue in (11258, 10592):
            self.assertIn(f"github.event.issue.number == {queue}", start)
        for job in (condition, start):
            self.assertIn('["OWNER","MEMBER","COLLABORATOR"]', job)
            self.assertIn("github.event.issue.state == 'open'", job)
        self.assertIn("github.event.issue.pull_request &&", condition)
        self.assertNotIn("contains(github.event.", condition)
        self.assertIn("github.event_name != 'issue_comment' ||", condition)
        for field in ("comment.body", "changes.body.from"):
            for prefix in ("*", "Pipeline:", " "):
                self.assertIn(f"startsWith(github.event.{field}, '{prefix}')", condition)
            for token in ("READ-OK", "HOLD", "PM-LIFT", "PM-HOLD-STANDS"):
                self.assertIn(f"startsWith(github.event.{field}, '{token}')", condition)

    def setUp(self):
        self.queue = 11258
        self.run_info = dict(id=8, run_number=7, run_attempt=1, conclusion="success", head_sha=SHA,
                             head_repository=dict(id=2), head_branch="topic", pull_requests=[PR],
                             path=".github/workflows/lampos-arm64.yml")
        self.build = dict(name="lampOS — build and test on Linux ARM64 (build)", conclusion="skipped")
        ask["api"] = self.api
        ask["subprocess"] = Mock()
        self.trigger = ask["subprocess"].run

    def api(self, path):
        if path == "pulls/7":
            return PR
        if path == f"commits/{SHA}/pulls":
            return [PR]
        if path.startswith("issues/7/comments"):
            return []
        for queue in (11258, 10592):
            if path.startswith(f"issues/{queue}/comments?"):
                self.assertIn("&since=" + PR["created_at"], path)
                return [NOTE] if queue == self.queue else []
        if "/runs?" in path:
            return dict(workflow_runs=[self.run_info])
        if "/jobs?" in path:
            return dict(jobs=[self.build])
        self.fail(path)

    def test_other_base_builds_immediately_without_a_rerun(self):
        workflow = (Path(__file__).resolve().parents[1] / "workflows/lampos-arm64.yml").read_text()
        self.assertIn("first/voice-cascade-gemini", workflow)
        condition = workflow.split("  ask:\n    if: ", 1)[1].splitlines()[0]
        self.assertEqual(condition, "github.event_name == 'pull_request' && github.base_ref == github.event.repository.default_branch "
                                    "&& !startsWith(github.head_ref, 'first/train-')")
        for job in ("arm64", "arm64-release"):
            block = workflow.split(f"\n  {job}:\n", 1)[1].split("    runs-on:", 1)[0]
            self.assertIn("needs: [route, reuse, ask]", block)
            self.assertIn("needs.ask.result == 'skipped' || (needs.ask.result == 'success' "
                          "&& needs.ask.outputs.ready == 'yes')", block)
        ask["api"] = Mock(return_value=dict(PR, base={"ref": "first/voice-cascade-gemini"}))
        ask["main"]("issue_comment", dict(issue=PR, comment=NOTE))
        self.trigger.assert_not_called()

    def test_pr_changes_during_read_ask_lookup(self):
        for change in (dict(draft=True), dict(state="closed"), dict(head=dict(sha="2" * 40))):
            with self.subTest(change=change):
                self.trigger.reset_mock()
                live = dict(PR, draft=False)

                def api(path):
                    if path == "pulls/7":
                        return live.copy()
                    if path.startswith("issues/7/comments"):
                        live.update(change)
                        return [NOTE]
                    return self.api(path)

                ask["api"] = api
                ask["main"]("issue_comment", dict(issue=PR, comment=NOTE))
                self.assertEqual(live, dict(PR, draft=False) | change)
                self.trigger.assert_not_called()

    def test_read_ask_cannot_restart_a_draft(self):
        ask["api"] = Mock(return_value=dict(PR, draft=True))
        ask["main"]("issue_comment", dict(issue=PR, comment=NOTE))
        ask["main"]("workflow_run", dict(workflow_run=self.run_info))
        self.trigger.assert_not_called()

    def test_early(self):
        self.run_info["conclusion"] = None
        ask["main"]("issue_comment", dict(issue=dict(number=self.queue), comment=NOTE))
        self.trigger.assert_not_called()
        self.run_info["conclusion"] = "success"
        ask["main"]("workflow_run", dict(workflow_run=self.run_info))
        self.trigger.assert_called_once()

    def test_late(self):
        ask["main"]("issue_comment", dict(issue=dict(number=self.queue), comment=NOTE))
        self.trigger.assert_called_once()
        self.run_info["run_attempt"] = 2
        ask["main"]("issue_comment", dict(issue=PR, comment=NOTE))
        self.trigger.assert_called_once()

    def test_previous_queue_request_survives_the_move(self):
        self.queue = 10592
        ask["main"]("workflow_run", dict(workflow_run=self.run_info))
        self.trigger.assert_called_once()

    def test_removed_queue_request_does_not_start_a_run(self):
        self.queue = None
        ask["main"]("issue_comment", dict(issue=dict(number=11258), comment=NOTE))
        self.trigger.assert_not_called()

    def test_wrong_head_author_marker_or_completed_build(self):
        for note in (dict(NOTE, body="READ ASK " + "a" * 40), dict(NOTE, author_association="NONE"),
                     dict(NOTE, body="FYI\\nREAD ASK " + SHA)):
            ask["main"]("issue_comment", dict(issue=PR, comment=note))
        self.build["conclusion"] = "success"
        ask["main"]("issue_comment", dict(issue=PR, comment=NOTE))
        self.trigger.assert_not_called()


if __name__ == "__main__":
    unittest.main()
