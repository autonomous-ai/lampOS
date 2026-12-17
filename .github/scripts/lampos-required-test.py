"""Offline event and aggregate regressions. Run from the repository root."""
import runpy
import unittest

gate = runpy.run_path(".github/scripts/lampos-required.py")["evaluate"].__globals__
SHA = "9" * 40
PR = {"number": 7, "head": {"sha": SHA}, "base": {"ref": "lamp-voice"}, "state": "open"}
RUN = dict(id=1, run_number=1, path=gate["WATCHED"][0], event="pull_request", head_sha=SHA,
           pull_requests=[PR], status="completed", conclusion="success")


class Required(unittest.TestCase):
    def setUp(self):
        gate["api"] = self.api
        self.files = ["os/crates/a/src/lib.rs"]
        self.runs = [RUN]
        self.jobs = [dict(name="lampOS — build and test on Linux ARM64 (" + name + ")", conclusion="success")
                     for name in ("build", "release", "1/1")]
        self.jobs.append(dict(name="lampOS — clippy, every crate and target (x86 Linux)", conclusion="success"))

    def api(self, path):
        if path.endswith("/pulls/7"):
            return PR
        if "/files?" in path:
            return [dict(filename=f) for f in self.files]
        if "/jobs?" in path:
            return dict(jobs=self.jobs)
        if "/runs?" in path:
            return dict(workflow_runs=self.runs)
        self.fail(path)

    def test_target(self):
        def target(**change):
            return gate["target"]("workflow_run", dict(workflow_run=dict(RUN, **change)))
        self.assertEqual(target(), (SHA, 7, False))
        self.assertEqual(target(event="merge_group"), (SHA, None, False))
        self.assertIsNone(target(head_sha="0" * 40))
        self.assertIsNone(target(event="push"))
        self.assertIsNone(target(path="other.yml"))

    def test_paths(self):
        self.runs = []
        self.files = ["os/docs/joining.md", "team/goals/a.json"]
        self.assertEqual(gate["evaluate"](SHA, 7)[0], "success")
        self.assertEqual(gate["evaluate"](SHA, None)[0], "pending")
        self.files.append("os/crates/a/src/lib.rs")
        self.assertEqual(gate["evaluate"](SHA, 7)[0], "pending")

    def test_draft_and_ready_on_the_same_head(self):
        live = self.api
        gate["api"] = lambda path: dict(PR, draft=True) if path.endswith("/pulls/7") else live(path)
        for event, data in (("pull_request", dict(number=7, pull_request=PR)),
                            ("workflow_run", dict(workflow_run=RUN))):
            target = gate["target"](event, data)
            self.assertEqual(target, (SHA, 7, True))
            self.assertEqual(gate["evaluate"](*target)[0], "pending")
        self.files = ["os/docs/joining.md"]
        self.assertEqual(gate["evaluate"](SHA, 7, True)[0], "success")
        self.files = [".github/workflows/lampos-clippy.yml"]
        self.jobs[-1]["conclusion"] = "skipped"
        self.assertEqual(gate["evaluate"](SHA, 7)[0], "pending")
        self.jobs[-1]["conclusion"] = "success"
        self.assertEqual(gate["evaluate"](SHA, 7)[0], "success")

    def test_latest_attempt(self):
        def state():
            return gate["evaluate"](SHA, 7)[0]
        self.assertEqual(state(), "success")
        self.jobs[0]["conclusion"] = "skipped"
        self.assertEqual(state(), "pending")
        self.runs.append(dict(RUN, run_number=2, status="queued"))
        self.assertEqual(state(), "pending")
        for conclusion in ("failure", "cancelled", "timed_out", "skipped"):
            self.runs[-1] = dict(RUN, run_number=2, conclusion=conclusion)
            self.assertEqual(state(), "failure")


if __name__ == "__main__":
    unittest.main()
