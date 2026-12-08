#!/usr/bin/env python3
"""Shadow planning contracts; no repository initialization or dependency install."""
import contextlib
import html
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location("plan_jobs", Path(__file__).with_name("plan_jobs.py"))
planner = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(planner)
BASE, HEAD = "a" * 40, "b" * 40


class Planning(unittest.TestCase):
    def plan(self, data=b"M\0runtimes/hermes/runs_patch.py\0", event="pull_request",
             base=BASE, head=HEAD, parents=None, fail=None):
        def git(*args):
            if fail is not None:
                raise fail
            if args[0] == "rev-parse":
                self.assertEqual(args[1:3], ("--verify", "--end-of-options"))
                return (args[3][:-9] + "\n").encode()
            if args[0] == "rev-list":
                return (parents if parents is not None else HEAD + " " + BASE + " " + "c" * 40).encode()
            self.assertEqual(args, ("diff", "--no-ext-diff", "--no-textconv", "--name-status",
                                    "-z", BASE, HEAD, "--"))
            return data
        with patch.object(planner, "git", side_effect=git):
            return planner.plan(event, base, head)

    def test_embedded_cross_language_inputs(self):
        for path in ("runtimes/hermes/runs_patch.py", "runtimes/hermes/runs_patch.go",
                     "runtimes/openclaw/assets/figma_mcp_server.mjs",
                     "runtimes/codex/resources/AGENTS.md", "system/device/switch_runtime.sh",
                     "hal/drivers/voice/service.py"):
            with self.subTest(path=path):
                p = self.plan(b"M\0" + path.encode() + b"\0")
                self.assertEqual((p["mode"], p["jobs"]), ("selected", ["go", "python"]))
                self.assertTrue(p["shadow"])

    def test_web_image_and_global_python_gate(self):
        for path, expected in [("system/web/src/App.tsx", ["go", "web"]),
                               ("system/web/fixture.py", ["go", "python", "web"]),
                               ("scripts/imager/tests/a.sh", ["imager"]),
                               ("scripts/imager/tests/a.py", ["imager", "python"])]:
            self.assertEqual(self.plan(b"M\0" + path.encode() + b"\0")["jobs"], expected)

    def test_root_shared_build_workflow_and_unknown_full(self):
        for path in ("README.md", "go.mod", "system/web/package-lock.json", "system/web/package.json",
                     "runtimes/hermes/build.sh", "scripts/imager/build-orangepi-v2.sh",
                     "scripts/imager/lib/verify_flash.py", "scripts/ci/plan_jobs.py",
                     ".github/workflows/ci.yml", "robots/lamp/rootfs/file", "skills/a/SKILL.md",
                     "config/config.json", "docs/setup.md", "lampOS/crates/x.rs", "new-tree/a.go"):
            with self.subTest(path=path):
                p = self.plan(b"M\0" + path.encode() + b"\0")
                self.assertEqual(p["mode"], "full")
                self.assertEqual(p["jobs"], list(planner.JOBS))

    def test_build_configuration_inputs_full(self):
        for path in ("system/web/vite.config.ts", "system/web/tsconfig.json",
                     "system/web/tsconfig.app.json", "system/web/eslint.config.js",
                     "system/web/postcss.config.cjs", "system/web/.npmrc",
                     "system/web/custom-build.jsonc", "hal/pyproject.toml",
                     "runtimes/hermes/hooks/os-server-observer/HOOK.yaml"):
            with self.subTest(path=path):
                p = self.plan(b"M\0" + path.encode() + b"\0")
                self.assertEqual((p["mode"], p["jobs"]), ("full", list(planner.JOBS)))
                self.assertIn("build-input", p["reasons"])

    def test_moves_deletions_and_statuses_full(self):
        for data in (b"D\0hal/gone.py\0", b"R100\0hal/old.py\0hal/new.py\0",
                     b"C75\0hal/old.py\0hal/new.py\0", b"T\0hal/link\0", b"U\0hal/a.py\0"):
            self.assertEqual(self.plan(data)["mode"], "full")
        p = self.plan(b"R100\0hal/old.py\0hal/new.py\0")
        self.assertEqual(p["changes"][0]["paths"], ["hal/old.py", "hal/new.py"])

    def test_empty_malformed_and_unknown_records_full(self):
        for data in (b"", b"M\0", b"M\0hal/a.py", b"R100\0old\0", b"Q\0x\0",
                     b"M\0\0", b"M\0../hal/a.py\0", b"M\0/hal/a.py\0", b"\xff\0x\0"):
            with self.subTest(data=data):
                self.assertEqual(self.plan(data)["mode"], "full")

    def test_missing_history_events_and_invalid_revisions(self):
        for kwargs in (dict(parents=HEAD + " " + BASE), dict(head=""), dict(head="b" * 39),
                       dict(event="push", base="0" * 40), dict(event="push", base=None),
                       dict(event="workflow_dispatch"), dict(head="--all")):
            self.assertEqual(self.plan(**kwargs)["mode"], "full")
        p = self.plan(parents=HEAD + " " + BASE)
        self.assertEqual((p["base"], p["head"]), ("unavailable", HEAD))

    def test_git_errors_timeout_and_unexpected_crash(self):
        for error, reason in ((OSError("unavailable"), "git-error"),
                              (subprocess.CalledProcessError(1, "git"), "git-error"),
                              (subprocess.TimeoutExpired("git", 15), "git-error"),
                              (RuntimeError("unexpected"), "planner-error")):
            p = self.plan(fail=error)
            self.assertEqual((p["mode"], p["reasons"]), ("full", [reason]))

    def test_exact_revisions_for_pr_and_push(self):
        for event in ("pull_request", "push"):
            p = self.plan(event=event)
            self.assertEqual((p["base"], p["head"]), (BASE, HEAD))

    def test_order_and_unusual_paths_are_deterministic(self):
        a, b = b"M\0hal/a \t\n\xff.py\0", b"A\0system/web/src/b.ts\0"
        first, second = self.plan(a + b), self.plan(b + a)
        self.assertEqual(first, second)
        self.assertEqual(first["jobs"], ["go", "python", "web"])
        self.assertIn("\\n", json.dumps(first, ensure_ascii=True))

    def test_cli_summary_escapes_html_and_json_controls(self):
        p = self.plan(b'M\0hal/<script>`\n.py\0')
        out = io.StringIO()
        with patch.object(planner, "plan", return_value=p), contextlib.redirect_stdout(out):
            planner.main(["--summary"])
        text = out.getvalue()
        self.assertNotIn("<script>", text)
        self.assertIn("&lt;script&gt;", text)
        self.assertEqual(json.loads(html.unescape(text.strip()[5:-6])), p)

    def test_git_is_read_only_and_bounded(self):
        with patch.object(planner.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, b"result")) as run:
            self.assertEqual(planner.git("rev-parse", "HEAD"), b"result")
        self.assertEqual(run.call_args.kwargs["timeout"], 15)
        self.assertIn("--no-optional-locks", run.call_args.args[0])
        self.assertIn("core.fsmonitor=false", run.call_args.args[0])


class Workflow(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.workflow = (Path(__file__).resolve().parents[2] / ".github/workflows/ci.yml").read_text()
        cls.shadow = cls.workflow.split("  shadow-plan:\n", 1)[1]
        cls.original = cls.workflow.split("  # Observation only:", 1)[0]

    def test_original_checks_have_no_shadow_dependency(self):
        self.assertEqual(re.findall(r"^  ([a-z-]+):$", self.original.split("jobs:\n")[1], re.M),
                         ["imager", "go", "web", "python"])
        self.assertNotIn("shadow-plan", self.original)
        self.assertNotIn("continue-on-error:", self.original)
        self.assertNotIn("needs:", self.original)
        for command in ("go build ./...", "go vet ./...", "go test ./...", "npm run build", "npm run lint",
                        "hal.test.test_safety", "hal.test.test_route_contracts",
                        "discover -s runtimes/hermes", "test_lampos_envelope.sh", "gen_catalog.py --check"):
            self.assertIn(command, self.original)
        self.assertLess(self.original.index("go build ./..."), self.original.index("go vet ./..."))
        self.assertLess(self.original.index("go vet ./..."), self.original.index("go test ./..."))
        for forbidden in ("needs:", "outputs:", "GITHUB_OUTPUT", "if:"):
            self.assertNotIn(forbidden, self.shadow)
        self.assertIn("continue-on-error: true", self.shadow)

    def test_workflow_crash_discards_partial_report(self):
        run = self.shadow.split("        run: |\n")[1]
        script = "\n".join(line[10:] for line in run.splitlines()) + "\n"
        with tempfile.TemporaryDirectory() as directory:
            tmp = Path(directory)
            fake = tmp / "python3"
            fake.write_text("#!/bin/sh\nprintf 'partial selected output'\nexit 9\n")
            fake.chmod(0o755)
            summary = tmp / "summary"
            env = {**os.environ, "PATH": str(tmp) + os.pathsep + os.environ["PATH"],
                   "RUNNER_TEMP": str(tmp), "GITHUB_STEP_SUMMARY": str(summary)}
            result = subprocess.run(["bash", "-e", "-c", script], env=env,
                                    capture_output=True, text=True, timeout=30)
            self.assertEqual(result.returncode, 0, result.stderr)
            report = summary.read_text().strip()
            self.assertNotIn("partial", report)
            p = json.loads(html.unescape(report[5:-6]))
            self.assertEqual((p["shadow"], p["mode"], p["jobs"]), (True, "full", list(planner.JOBS)))


if __name__ == "__main__":
    unittest.main()
