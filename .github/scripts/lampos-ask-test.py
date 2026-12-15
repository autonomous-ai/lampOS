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
    def setUp(self):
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
        if path.startswith("issues/10592/comments"):
            return [NOTE]
        if "/runs?" in path:
            return dict(workflow_runs=[self.run_info])
        if "/jobs?" in path:
            return dict(jobs=[self.build])
        self.fail(path)

    def test_early(self):
        self.run_info["conclusion"] = None
        ask["main"]("issue_comment", dict(issue=dict(number=10592), comment=NOTE))
        self.trigger.assert_not_called()
        self.run_info["conclusion"] = "success"
        ask["main"]("workflow_run", dict(workflow_run=self.run_info))
        self.trigger.assert_called_once()

    def test_late(self):
        ask["main"]("issue_comment", dict(issue=dict(number=10592), comment=NOTE))
        self.trigger.assert_called_once()
        self.run_info["run_attempt"] = 2
        ask["main"]("issue_comment", dict(issue=PR, comment=NOTE))
        self.trigger.assert_called_once()

    def test_wrong_head_author_marker_or_completed_build(self):
        for note in (dict(NOTE, body="READ ASK " + "a" * 40), dict(NOTE, author_association="NONE"),
                     dict(NOTE, body="FYI\\nREAD ASK " + SHA)):
            ask["main"]("issue_comment", dict(issue=PR, comment=note))
        self.build["conclusion"] = "success"
        ask["main"]("issue_comment", dict(issue=PR, comment=NOTE))
        self.trigger.assert_not_called()


if __name__ == "__main__":
    unittest.main()
