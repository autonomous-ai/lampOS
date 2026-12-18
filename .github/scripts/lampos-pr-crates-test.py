#!/usr/bin/env python3
"""Dependency-free selector, transport, workflow and source-read contracts."""
import copy
import importlib.util
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("selector", Path(__file__).with_name("lampos-pr-crates.py"))
selector = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(selector)
ARM = (ROOT / ".github/workflows/lampos-arm64.yml").read_text()
CLIPPY = (ROOT / ".github/workflows/lampos-clippy.yml").read_text()
BASE, HEAD = "a" * 40, "b" * 40


def metadata():
    names = sorted(selector.ALWAYS | {"leaf", "user", "build-user", "dev-user"})
    packages = []
    for name in names:
        deps = {"user": [("leaf", None)], "build-user": [("user", "build")],
                "dev-user": [("build-user", "dev")], "leaf": [("dev-user", None)]}.get(name, [])
        packages.append(dict(id=name + "-id", name=name,
                             manifest_path=str(ROOT / "os/crates" / name / "Cargo.toml"),
                             dependencies=[dict(name=n, kind=k, rename="alias") for n, k in deps]))
    return dict(packages=packages, workspace_members=[p["id"] for p in packages])


def step_script(workflow, name):
    block = workflow.split("      - name: " + name + "\n", 1)[1]
    block = block.split("\n      - ", 1)[0]
    run = block.split("        run: |\n", 1)[1]
    lines = []
    for line in run.splitlines():
        if line and not line.startswith("          "):
            break
        lines.append(line[10:])
    return "\n".join(lines) + "\n"


class Planning(unittest.TestCase):
    def setUp(self):
        self.previous = Path.cwd()
        os.chdir(ROOT)
        self.meta = metadata()

    def tearDown(self):
        os.chdir(self.previous)

    def run_plan(self, diff=b"M\0os/crates/leaf/src/lib.rs\0", meta=None,
                 git_error=False, cargo_error=False, parents=True, argv=(), raw_metadata=None):
        def git(*args):
            if git_error:
                raise subprocess.CalledProcessError(1, "git")
            if args[0] == "rev-parse":
                return ((HEAD if args[-1].startswith("HEAD") else BASE) + "\n").encode()
            if args[0] == "rev-list":
                return (HEAD + " " + BASE + (" " + "c" * 40 if parents else "")).encode()
            self.assertIn("-z", args)
            self.assertEqual(args[-3:], (BASE, HEAD, "--"))
            return diff
        def cargo(*args, **kwargs):
            if cargo_error:
                raise subprocess.CalledProcessError(1, "cargo")
            return subprocess.CompletedProcess(args, 0, raw_metadata if raw_metadata is not None else json.dumps(self.meta if meta is None else meta))
        evidence = dict(base="unavailable", head="unavailable", changes=[], packages=[])
        with patch.object(selector, "git", side_effect=git), patch.object(selector.subprocess, "run", side_effect=cargo) as call:
            result = selector.plan(list(argv), evidence)
        self.assertEqual(selector.validate(result), result)
        return result, evidence, call.call_count

    def test_transitive_all_kinds_renames_and_cycles(self):
        result, evidence, calls = self.run_plan()
        self.assertEqual(result, selector.selected({p["name"] for p in self.meta["packages"]},
                                                   {p["name"] for p in self.meta["packages"]}))
        self.assertEqual(evidence["base"], BASE)
        self.assertEqual(evidence["head"], HEAD)
        self.assertEqual(calls, 1)

    def test_nonmembers_do_not_become_packages_or_reverse_users(self):
        self.meta["packages"].append(dict(id="external-id", name="external",
                                         dependencies=[dict(name="leaf")]))
        result, _, _ = self.run_plan()
        self.assertNotIn("external", result["members"])
        self.assertNotIn("external", result["args"])

    def test_full_cases_without_metadata(self):
        cases = [
            b"", b"M\0", b"M\0x", b"Q\0x\0", b"R100\0old\0",
            b"M\0\0", b"M\0../escape\0", b"M\0/a\0",
            b"D\0os/crates/leaf/gone.rs\0",
            b"R100\0os/crates/leaf/a\0os/crates/user/a\0",
            b"C75\0os/crates/leaf/a\0os/crates/user/a\0",
            b"T\0os/crates/leaf/a\0",
        ]
        cases += [b"M\0" + p.encode() + b"\0" for p in [
            "os/Cargo.lock", "os/crates/leaf/Cargo.toml", "os/.config/nextest.toml",
            "os/deploy/product/a", "skills/x/SKILL.md", "outside.rs",
            "os/crates/msgs/a", "os/crates/bus/a", "os/crates/ipc/a",
            "sdk/bridge/src/lib.rs", *sorted(selector.READ_DOCS)]]
        for diff in cases:
            with self.subTest(diff=diff):
                result, _, calls = self.run_plan(diff=diff)
                self.assertEqual(result, selector.full())
                self.assertEqual(calls, 0)

    def test_bridge_outside_workspace_and_its_shared_inputs(self):
        self.meta["packages"].append(dict(id="bridge", name="lamp-bridge", dependencies=[],
                                          manifest_path=str(ROOT / "sdk/bridge/Cargo.toml")))
        self.meta["workspace_members"].append("bridge")
        self.assertEqual(selector.workspace(self.meta)[0]["../sdk/bridge"], "lamp-bridge")
        for prefix in selector.SHARED_INPUTS:
            self.assertEqual(selector.whole_reason(prefix + "data"), "shared-input")
            for workflow in (ARM, CLIPPY):
                # Only SDK inputs consumed by Rust trigger the workflow.
                admitted = "sdk/bridge/" if prefix == "sdk/" else prefix
                self.assertIn("      - '" + admitted + "**'", workflow)
        with patch.object(selector, "changes", return_value=[("M", ("sdk/bridge/src/main.rs",)),
                                                             ("M", ("os/crates/station/production/matrix-v1.toml",))]), patch.object(
                selector.subprocess, "check_output", return_value=json.dumps(self.meta)):
            self.assertEqual(list(selector.quick_tests([])),
                             [("os", ["-p", "lamp-bridge", "-p", "pai-station"])])

    def test_padded_similarity_scores(self):
        for status in ("R000", "R076", "C099", "C100", "R7", "C75"):
            with self.subTest(status=status):
                self.assertEqual(selector.parse_diff(status.encode() + b"\0old\0new\0"),
                                 [(status, ("old", "new"))])
        for status in ("R101", "C101", "R999", "C0000"):
            with self.subTest(status=status), self.assertRaisesRegex(selector.UnsafePlan, "unknown-status"):
                selector.parse_diff(status.encode() + b"\0old\0new\0")

    def test_status_diagnostics_keep_both_paths(self):
        _, evidence, _ = self.run_plan(b"R100\0os/crates/leaf/a\0os/crates/user/b\0")
        self.assertEqual(evidence["changes"], [("R100", ("os/crates/leaf/a", "os/crates/user/b"))])

    def test_unknown_owner(self):
        result, evidence, _ = self.run_plan(b"M\0os/crates/unknown/a.rs\0")
        self.assertEqual(result, selector.full())
        self.assertEqual(evidence["reason"], "unknown-owner")

    def test_spaces_controls_and_determinism(self):
        a = b"M\0os/crates/leaf/space \t\n\xff.rs\0"
        b = b"A\0os/crates/user/new.rs\0"
        first = self.run_plan(a + b)
        self.meta["packages"].reverse()
        self.meta["workspace_members"].reverse()
        second = self.run_plan(b + a)
        self.assertEqual(first[:2], second[:2])
        self.assertEqual(first[0]["mode"], "selected")
        self.assertIn("\\n", json.dumps(first[1], ensure_ascii=True))

    def test_docs_only_is_never_empty(self):
        result, _, _ = self.run_plan(b"M\0os/docs/unread.md\0")
        self.assertEqual(result["args"], selector.selected(selector.ALWAYS, selector.ALWAYS)["args"])

    def test_missing_history_and_command_failures(self):
        for kwargs, reason in [({"parents": False}, "missing-merge-parent"),
                               ({"git_error": True}, "git-error"),
                               ({"cargo_error": True}, "cargo-error")]:
            result, evidence, calls = self.run_plan(**kwargs)
            self.assertEqual(result, selector.full())
            self.assertEqual(evidence["reason"], reason)
            self.assertEqual(calls, int(kwargs.get("cargo_error", False)))

    def test_invalid_metadata_and_missing_mandatory(self):
        cases = [{}, None, [], dict(packages=[], workspace_members=[])]
        for field, value in [("name", "bad\nname"), ("dependencies", None),
                             ("manifest_path", "/elsewhere/Cargo.toml"),
                             ("dependencies", [dict(name="bad\nname", kind=None)])]:
            m = copy.deepcopy(self.meta)
            m["packages"][0][field] = value
            cases.append(m)
        m = copy.deepcopy(self.meta)
        m["workspace_members"].remove("pai-update-id")
        cases.append(m)
        m = copy.deepcopy(self.meta)
        m["workspace_members"].append("missing-id")
        cases.append(m)
        for m in cases:
            with self.subTest(meta=m):
                # None is the helper's default sentinel; pass JSON null explicitly.
                if m is None:
                    continue
                self.assertEqual(self.run_plan(meta=m)[0], selector.full())

    def test_explicit_revisions_and_invalid_json(self):
        result, evidence, _ = self.run_plan(argv=("--diff", "base", "HEAD"))
        self.assertEqual(result["mode"], "selected")
        self.assertEqual((evidence["base"], evidence["head"]), (BASE, HEAD))
        for raw in ("null", "{broken", "[]", '""'):
            self.assertEqual(self.run_plan(raw_metadata=raw)[0], selector.full())

    def test_transport_rejects_damage(self):
        valid = selector.selected(selector.ALWAYS, selector.ALWAYS)
        self.assertEqual(selector.validate(valid), valid)
        cases = [{}, dict(valid, mode="unknown"), dict(valid, args=""),
                 dict(valid, filter="all()"), dict(valid, filter=valid["filter"] + " | all()"),
                 dict(valid, args=valid["args"] + " -p unknown"),
                 dict(valid, members="pai-cloud"),
                 dict(valid, args=valid["args"] + " -p pai-update"),
                 dict(selector.full(), filter=""), dict(selector.full(), mode="selected")]
        for plan in cases:
            self.assertEqual(selector.validate(plan), selector.full())


class Contracts(unittest.TestCase):
    def test_source_reads_admitted_and_full(self):
        reads = set()
        # Mirror the Rust guard's literal-path scan, not a Rust parser. Git
        # enumerates tracked sources and reads matching lines from the worktree;
        # dynamic joins still require explicit registration in both contracts.
        paths = subprocess.check_output(
            ["git", "ls-files", "-z", "--", "os/crates/**/*.rs"], cwd=ROOT)
        count = len([p for p in paths.split(b"\0") if p])
        lines = subprocess.check_output(
            ["git", "grep", "-I", "-h", "-e", "docs/", "-e", "team/builders/", "--",
             "os/crates/**/*.rs", ":(exclude)os/crates/update/tests/it/ci_paths.rs"],
            cwd=ROOT).decode(errors="replace")
        for line in lines.splitlines():
            for literal in line.split("//", 1)[0].split('"')[1::2]:
                match = re.search(r"(?:^|/)((?:docs|team/builders)/[A-Za-z0-9_./-]+)$", literal)
                if match and (match[1].startswith("team/builders/") or match[1].endswith(".md")):
                    reads.add(match[1] if match[1].startswith("team/builders/") else "os/" + match[1])
        self.assertGreater(count, 100)
        self.assertIn("os/docs/switches.md", reads)
        for workflow in (ARM, CLIPPY):
            paths = re.findall(r"^      - '([^']+)'$", workflow.split("  pull_request:\n")[1].split("  workflow_dispatch:")[0], re.M)
            for path in reads:
                excluded = "!team/builders/**" if path.startswith("team/builders/") else "!os/docs/**/*.md"
                self.assertIn(excluded, paths)
                self.assertNotIn(path, paths)
                self.assertEqual(selector.whole_reason(path), "read-document", path)
        self.assertTrue(reads <= selector.READ_DOCS)

    def test_push_keeps_embedded_kit_inputs_without_releasing_the_whole_kit(self):
        push = ARM.split("  pull_request:", 1)[0]
        paths = set(re.findall(r"^      - '([^']+)'$", push.split("  push:")[1], re.M))
        self.assertTrue({"os/**", "skills/**", "models/**", "!os/docs/**/*.md",
                         "sdk/bridge/**", "sdk/product/**", "sdk/apps/mirror/dist/**",
                         "sdk/python/pyproject.toml", "sdk/python/src/pai/**",
                         "sdk/python/vendor/websockets/**", "sdk/python/tests/jpeg/**",
                         "sdk/examples/relaxing-music/**", "sdk/examples/*/skill.toml",
                         "sdk/guide/tutorials/skills/*/**"} <= paths)
        self.assertTrue({"!os/tools/virtual-lamp/Dockerfile", "!os/tools/virtual-lamp/robot/**",
                         "!os/tools/virtual-lamp/smoke.sh", "!os/tools/fleet-health/okr.js"} <= paths)
        self.assertFalse(paths & {"!os/tools/virtual-lamp/**", "sdk/**", "team/**", "team/builders/**",
                                  ".github/scripts/**", "README.md"})

    def test_kit_and_product_admissions(self):
        checks = runpy.run_path(str(ROOT / ".github/scripts/lampos-required.py"))

        def admits(name, path):
            workflow = (ROOT / f".github/workflows/lampos-{name}.yml").read_text()
            return checks["taken"](checks["pr_paths"](workflow), [path])

        for name in ("arm64", "clippy", "virtual-image", "guide-parity-container"):
            for path in ("sdk/README.md", "sdk/js/src/index.mjs", "sdk/python/tests/test_guide.py"):
                self.assertFalse(admits(name, path), (name, path))
            for path in ("sdk/bridge/src/lib.rs", "sdk/python/src/pai/sim_senses.py"):
                self.assertTrue(admits(name, path), (name, path))
        for name in ("dev", "guide-parity", "guide-parity-container"):
            self.assertFalse(admits(name, "os/crates/voice/src/lib.rs"))
            self.assertTrue(admits(name, "sdk/guide/tutorials/01-connect.md"))
        self.assertTrue(admits("dev", "os/crates/robot-file/src/lib.rs"))
        self.assertTrue(admits("arm64", "sdk/python/tests/jpeg/sample.jpg"))
        self.assertTrue(admits("virtual-image", "sdk/mcp/src/lamp_mcp/server.py"))
        self.assertTrue(admits("guide-parity-container", "os/crates/sim/src/lib.rs"))


    def test_admissions_and_gates(self):
        for workflow in (ARM, CLIPPY):
            for script in ("lampos-pr-crates.py", "lampos-pr-crates-test.py"):
                for section in ("push", "pull_request"):
                    block = workflow.split("  " + section + ":\n")[1].split("\n  ", 1)[0] if section == "push" else workflow.split("  pull_request:\n")[1].split("  workflow_dispatch:")[0]
                    # Push paths may use either an inline or a block list.
                    if section == "push":
                        block = workflow.split("  push:\n")[1].split("  pull_request:")[0]
                    self.assertIn(".github/scripts/" + script, block)
        self.assertIn("cargo nextest archive --locked --release --workspace", ARM)
        self.assertIn("cargo clippy --locked --workspace --all-targets -- -D warnings", CLIPPY)
        self.assertIn("if: github.event_name == 'pull_request' && !startsWith(github.head_ref, 'first/train-')", ARM)
        for job, following in (("arm64", "arm64-release"), ("arm64-test", "cache")):
            block = ARM.split("  " + job + ":\n")[1].split("  " + following + ":\n")[0]
            self.assertNotIn("continue-on-error:", block)
        self.assertIn("--no-tests=pass", ARM)
        build = ARM.split("  arm64:\n")[1].split("\n  arm64-release:")[0]
        self.assertLess(build.index("lampos-pr-crates-test.py"), build.index("- name: Rust"))
        self.assertGreater(build.index("lampos-pr-crates-test.py"), build.index("actions/checkout@"))
        self.assertEqual(re.findall(r"^  ([a-z][a-z0-9-]*):$", ARM.split("jobs:\n")[1], re.M),
                         ["ask", "route", "reuse", "arm64", "arm64-release", "arm64-test", "cache",
                          "publish", "dev-feed", "promote-stable", "report-full-run-failure", "mirror-cdn"])

    def test_quick_check_only_runs_direct_owners(self):
        name = "test affected crates on ordinary pull requests"
        block = CLIPPY.split("      - name: " + name, 1)[1].split("\n      - ", 1)[0]
        self.assertIn("CARGO_INCREMENTAL: '0'", block)
        self.assertIn("CARGO_PROFILE_TEST_DEBUG: '0'", block)
        self.assertIn("github.base_ref == github.event.repository.default_branch", block)
        self.assertIn("lampos-pr-crates.py --quick", block)
        workflow = ("M", (".github/workflows/lampos-arm64.yml",))
        promote = ("M", (".github/tools/lampos-promote/tests/workflow.rs",))
        leaf = ("M", ("os/crates/leaf/Cargo.toml",))
        move = ("R100", ("os/crates/user/a.rs", "os/crates/leaf/a.rs"))
        tool = (".", ["--manifest-path", ".github/tools/lampos-promote/Cargo.toml"])
        with patch.object(selector, "changes") as changes, patch.object(
                selector.subprocess, "check_output", return_value=json.dumps(metadata())) as cargo:
            changes.return_value = [workflow]
            self.assertEqual(list(selector.quick_tests([])), [])
            changes.return_value = [workflow, promote]
            self.assertEqual(list(selector.quick_tests([])), [tool])
            cargo.assert_not_called()
            changes.return_value = [workflow, promote, leaf, move]
            self.assertEqual(list(selector.quick_tests([])),
                             [("os", ["-p", "leaf", "-p", "user"]), tool])
            cargo.side_effect = subprocess.CalledProcessError(1, "cargo")
            with self.assertRaises(subprocess.CalledProcessError):
                selector.main(["--quick"])

    def test_unsafe_quick_plan_warns_without_running_partial_targets(self):
        def partial(_):
            yield "os", ["-p", "pai-bus"]
            raise selector.UnsafePlan("unknown-status")

        with patch.object(selector, "quick_tests", partial), patch.object(
                selector.subprocess, "run") as run, patch("builtins.print") as notice:
            selector.main(["--quick"])
        run.assert_not_called()
        notice.assert_called_once()
        self.assertIn("::warning::Skipping x86 package tests (unknown-status)", notice.call_args.args[0])

    def test_quick_budget_counts_voice_and_preserves_standalone_tests(self):
        limit = selector.QUICK_OWNER_LIMIT
        voice = ("os", ["-p", "pai-voice", "--no-run"])
        others = ["-p", "pai-bus"]
        tools = ["--manifest-path", ".github/tools/lampos-promote/Cargo.toml"]
        args = [arg for i in range(limit - 1) for arg in ("-p", f"pkg-{i}")]
        with patch.object(selector, "quick_tests") as quick, patch.object(
                selector.subprocess, "run") as run, patch("builtins.print") as notice:
            quick.return_value = [voice, ("os", args)]
            selector.main(["--quick"])
            self.assertEqual(run.call_count, 3)  # clean, link voice, test others
            run.reset_mock()
            notice.reset_mock()
            quick.return_value = [voice, ("os", args + others)]
            selector.main(["--quick"])
            run.assert_not_called()
            notice.assert_called_once()
            self.assertIn(f"Skipping x86 workspace tests for {limit + 1} packages",
                          notice.call_args.args[0])
            quick.return_value.append((".", tools))
            selector.main(["--quick"])
            run.assert_called_once_with(
                ["cargo", "test", "--locked", *tools, "--", "--test-threads=1"],
                cwd=".", check=True)

    def test_quick_test_failures_still_fail_the_job(self):
        with patch.object(selector, "quick_tests", return_value=[("os", ["-p", "pai-bus"])]), patch.object(
                selector.subprocess, "run", side_effect=[None, subprocess.CalledProcessError(1, "cargo test")]):
            with self.assertRaises(subprocess.CalledProcessError):
                selector.main(["--quick"])

    def test_quick_voice_only_links_while_mixed_owners_still_run(self):
        voice = ("M", ("os/crates/voice/src/lib.rs",))
        bus = ("M", ("os/crates/bus/src/lib.rs",))
        tool = ("M", (".github/tools/lampos-promote/tests/workflow.rs",))
        owners = {"crates/voice": "pai-voice", "crates/bus": "pai-bus"}
        with patch.object(selector, "changes") as changes, patch.object(
                selector.subprocess, "check_output", return_value="{}"), patch.object(
                selector, "workspace", return_value=(owners, {})), patch.object(
                selector.subprocess, "run") as run:
            changes.return_value = [("M", ("skills/startle/skill.toml",))]
            self.assertEqual(list(selector.quick_tests([])),
                             [("os", ["-p", "pai-skills", "-p", "pai-update"])])
            changes.return_value = [voice]
            self.assertEqual(list(selector.quick_tests([])),
                             [("os", ["-p", "pai-voice", "--no-run"])])
            changes.return_value = [voice, bus, tool]
            selector.main(["--quick"])
        self.assertEqual([c.args[0] for c in run.call_args_list], [
            ["cargo", "clean", "--profile", "dev"],
            ["cargo", "test", "--locked", "-p", "pai-voice", "--no-run"],
            ["cargo", "test", "--locked", "-p", "pai-bus", "--", "--test-threads=1"],
            ["cargo", "test", "--locked", "--manifest-path",
             ".github/tools/lampos-promote/Cargo.toml", "--", "--test-threads=1"],
        ])

    def test_quick_commands_keep_workspace_config_and_tool_manifest(self):
        tool = ["--manifest-path", ".github/tools/lampos-promote/Cargo.toml"]
        targets = [("os", ["-p", "pai-bus"]), (".", tool)]
        with patch.object(selector, "quick_tests", return_value=targets), patch.object(
                selector.subprocess, "run") as run:
            selector.main(["--quick"])
        self.assertEqual([(c.args[0], c.kwargs) for c in run.call_args_list], [
            (["cargo", "clean", "--profile", "dev"], dict(cwd="os", check=True)),
            (["cargo", "test", "--locked", "-p", "pai-bus", "--", "--test-threads=1"],
             dict(cwd="os", check=True)),
            (["cargo", "test", "--locked", *tool, "--", "--test-threads=1"],
             dict(cwd=".", check=True)),
        ])

    def test_fake_nextest_consumer(self):
        script = step_script(ARM, "test (full run, every test one at a time; otherwise selected packages, including realtime)")
        script = re.sub(r"\$\{\{.*?\}\}", "1", script)
        base = "not (binary_id(pai-ipc::relay_signals) | binary_id(pai-turn-end-wire::process))"
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            fake = tmp / "cargo-nextest"
            fake.write_text("#!" + sys.executable + "\nimport json, os, sys\nopen(os.environ['PROBE'], 'w').write(json.dumps(sys.argv[1:]))\nsys.exit(int(os.environ.get('FAIL', '0')))\n")
            fake.chmod(0o755)
            selected = selector.selected(selector.ALWAYS, selector.ALWAYS)
            for plan in [selector.full(), {}, dict(selected, mode="bad"),
                         dict(selected, filter="all()"), selected]:
                env = {**os.environ, "PATH": str(tmp) + os.pathsep + os.environ["PATH"],
                       "RUNNER_TEMP": str(tmp), "PROBE": str(tmp / "args")}
                env.update({"PICKED_" + k.upper(): v for k, v in plan.items()})
                result = subprocess.run(["bash", "-e", "-c", script], cwd=ROOT / "os",
                                        env=env, capture_output=True, text=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                args = json.loads((tmp / "args").read_text())
                self.assertEqual(args[args.index("-E") + 1],
                                 base + " & (" + selector.validate(plan)["filter"] + ")")
                env["FAIL"] = "7"
                self.assertEqual(subprocess.run(["bash", "-e", "-c", script], cwd=ROOT / "os",
                                               env=env, capture_output=True).returncode, 7)

    def test_planner_crash_discards_partial_output(self):
        script = step_script(ARM, "which crates a pull request tests")
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            fake = tmp / "python3"
            fake.write_text("#!/bin/sh\nprintf 'mode=selected\\nfilter=package(=bad)\\n' >> \"$GITHUB_OUTPUT\"\nexit 9\n")
            fake.chmod(0o755)
            output = tmp / "output"
            env = {**os.environ, "PATH": str(tmp) + os.pathsep + os.environ["PATH"],
                   "RUNNER_TEMP": str(tmp), "GITHUB_OUTPUT": str(output)}
            result = subprocess.run(["bash", "-e", "-c", script], env=env, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(output.read_text(), "".join(k + "=" + v + "\n" for k, v in selector.full().items()))


    def test_consumer_validator_crash_or_missing_runs_full(self):
        script = step_script(ARM, "test (full run, every test one at a time; otherwise selected packages, including realtime)")
        script = re.sub(r"\$\{\{.*?\}\}", "1", script)
        base = "not (binary_id(pai-ipc::relay_signals) | binary_id(pai-turn-end-wire::process))"
        with tempfile.TemporaryDirectory() as directory:
            tmp = Path(directory)
            (tmp / "os").mkdir()
            scripts = tmp / ".github/scripts"
            scripts.mkdir(parents=True)
            validator = scripts / "lampos-pr-crates.py"
            fake = tmp / "cargo-nextest"
            fake.write_text("#!" + sys.executable + "\nimport json, os, sys\nopen(os.environ['PROBE'], 'w').write(json.dumps(sys.argv[1:]))\nsys.exit(int(os.environ['FAIL']))\n")
            fake.chmod(0o755)
            env = {**os.environ, "PATH": str(tmp) + os.pathsep + os.environ["PATH"],
                   "RUNNER_TEMP": str(tmp), "PROBE": str(tmp / "args"),
                   "VALIDATOR_PROBE": str(tmp / "validator-ran")}
            env.update({"PICKED_" + key.upper(): value for key, value in
                        selector.selected(selector.ALWAYS, selector.ALWAYS).items()})
            for failure in ("crash", "missing"):
                if failure == "crash":
                    validator.write_text("import os\nopen(os.environ['VALIDATOR_PROBE'], 'w').write('ran')\nprint('package(=partial)')\nraise SystemExit(9)\n")
                else:
                    validator.unlink()
                    (tmp / "validator-ran").unlink()
                for exit_code in (0, 7):
                    with self.subTest(failure=failure, nextest_exit=exit_code):
                        (tmp / "args").unlink(missing_ok=True)
                        result = subprocess.run(["bash", "-e", "-c", script], cwd=tmp / "os",
                                                env={**env, "FAIL": str(exit_code)},
                                                capture_output=True, text=True, timeout=30)
                        self.assertEqual(result.returncode, exit_code, result.stderr)
                        args = json.loads((tmp / "args").read_text())
                        self.assertEqual(args[args.index("-E") + 1], base + " & (all())")
                        self.assertEqual((tmp / "validator-ran").exists(), failure == "crash")


class RealGit(unittest.TestCase):
    def check_moved_file(self, kind):
        # Disposable repository, no borrowed objects/config/hooks. TMPDIR lets
        # disk-constrained hosts keep every fixture write on external storage.
        with tempfile.TemporaryDirectory() as directory:
            tmp = Path(directory)
            env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
            env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
                       GIT_OPTIONAL_LOCKS="0", GIT_AUTHOR_NAME="Fixture",
                       GIT_AUTHOR_EMAIL="fixture@example.invalid", GIT_COMMITTER_NAME="Fixture",
                       GIT_COMMITTER_EMAIL="fixture@example.invalid")
            def git(*args):
                return subprocess.run(
                    ["git", "-c", "core.fsmonitor=false", "-c", "core.hooksPath=" + os.devnull,
                     "-c", "commit.gpgsign=false", "-c", "gc.auto=0", "-c", "maintenance.auto=false", *args],
                    cwd=tmp, env=env, check=True, capture_output=True, timeout=30).stdout
            git("init", "--template=", "--initial-branch=fixture")
            git("config", "diff.renames", "copies" if kind == "copy" else "true")
            old_path = "os/crates/leaf/src/old name.rs"
            new_path = "os/crates/user/src/new name.rs"
            old, new = tmp / old_path, tmp / new_path
            old.parent.mkdir(parents=True)
            new.parent.mkdir(parents=True)
            old.write_text("".join("// source line %d\n" % n for n in range(100)))
            git("add", "--", old_path)
            git("commit", "-m", "fixture base")
            base = git("rev-parse", "HEAD").decode().strip()
            if kind == "rename":
                old.rename(new)
            else:
                new.write_bytes(old.read_bytes())
                # A modified source makes copies detectable without
                # --find-copies-harder; exercise the planner's exact command.
                with old.open("a") as stream:
                    stream.write("// source changed after copy\n")
            git("add", "--", old_path, new_path)
            git("commit", "-m", "fixture " + kind)
            head = git("rev-parse", "HEAD").decode().strip()
            fake = tmp / "cargo"
            fake.write_text("#!/bin/sh\nprintf called > \"$CARGO_PROBE\"\nexit 88\n")
            fake.chmod(0o755)
            env.update(PATH=str(tmp) + os.pathsep + env["PATH"], CARGO_PROBE=str(tmp / "cargo-called"))
            evidence = dict(base="unavailable", head="unavailable", changes=[], packages=[])
            previous = Path.cwd()
            try:
                os.chdir(tmp)
                with patch.dict(os.environ, env, clear=True):
                    result = selector.plan(["--diff", base, head], evidence)
            finally:
                os.chdir(previous)
            self.assertEqual(result, selector.full())
            self.assertEqual((evidence["base"], evidence["head"]), (base, head))
            self.assertEqual(evidence["reason"], "deleted-or-moved")
            self.assertIn(("C100" if kind == "copy" else "R100", (old_path, new_path)),
                          evidence["changes"])
            self.assertFalse((tmp / "cargo-called").exists(), "full mode must not invoke Cargo")

    def test_real_git_rename(self):
        self.check_moved_file("rename")

    def test_real_git_copy(self):
        self.check_moved_file("copy")


if __name__ == "__main__":
    unittest.main()
