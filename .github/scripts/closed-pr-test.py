import json
from pathlib import Path
import runpy
import unittest
from unittest.mock import Mock, patch

module = runpy.run_path(str(Path(__file__).with_name("closed-pr.py")))
belongs, retire = module["belongs"], module["retire"]
repo = dict(id=3, owner=dict(login="team"))
pr = dict(number=7, head=dict(repo=repo, ref="work", sha="abc"), created_at="01", closed_at="09", state="closed")
run = dict(id=4, event="pull_request", head_repository=repo, status="queued",
           head_branch="work", head_sha="abc", created_at="05", pull_requests=[])


class Closure(unittest.TestCase):
    def test_missing_link_needs_an_unshared_final_head(self):
        self.assertTrue(belongs(run, pr, False))
        self.assertFalse(belongs(run, pr, True))
        for field, value in (("event", "push"), ("event", "merge_group"), ("event", "workflow_dispatch"),
                             ("head_repository", dict(id=5)), ("head_repository", None), ("head_branch", "other"),
                             ("head_sha", "old"), ("created_at", "00"), ("created_at", "10"),
                             ("status", "completed"), ("pull_requests", [dict(number=8)])):
            self.assertFalse(belongs(dict(run, **{field: value}), pr, False), field)

    def test_explicit_link_covers_older_heads(self):
        old = dict(run, head_sha="old", pull_requests=[dict(number=7)], status="in_progress")
        self.assertTrue(belongs(old, pr, True))
        self.assertFalse(belongs(dict(old, pull_requests=[dict(number=7), dict(number=8)]), pr, False))

    def test_recheck_before_each_cancel(self):
        api = Mock(side_effect=[json.dumps(pr), b"", json.dumps(dict(pr, state="open"))])
        pages = Mock(side_effect=[[[]], [dict(workflow_runs=[run]), dict(workflow_runs=[dict(run, id=5)])]])
        with patch.dict(retire.__globals__, api=api, pages=pages):
            retire(pr)
        self.assertEqual(api.call_count, 3)
        self.assertEqual(api.call_args_list[1].args, ("actions/runs/4/cancel", "-X", "POST"))


if __name__ == "__main__":
    unittest.main()
