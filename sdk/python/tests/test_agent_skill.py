"""Exercise the published skill files with the installed kit and its CLI simulator."""

import json
import os
from pathlib import Path
import re
import runpy
import shlex
import socket
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2] / "agent-skill"
SKILL = ROOT / "physical-ai"
RUNNER = SKILL / "scripts" / "try_sim.py"
simulator = runpy.run_path(str(RUNNER))["simulator"]


def block(page, language):
    text = (SKILL / page).read_text()
    blocks = re.findall(r"```" + language + r"\n(.*?)```", text, re.S)
    return blocks[0]  # The first block is the interactive session.


def invoke(*args, target, ok=True):
    run = subprocess.run(
        [sys.executable, *args], env=dict(os.environ, ROBOT=target),
        capture_output=True, text=True, timeout=45,
    )
    if ok and run.returncode:
        raise AssertionError(run.stdout + run.stderr)
    return run


def commands(page, target):
    for line in block(page, "sh").splitlines():
        command, *args = shlex.split(line)
        if command != "pai":
            raise AssertionError(line)
        yield invoke("-m", "pai", *args, target=target).stdout


class SkillTests(unittest.TestCase):
    def test_installation_and_links(self):
        plugin = json.loads((ROOT / ".claude-plugin/plugin.json").read_text())
        marketplace = json.loads((ROOT / ".claude-plugin/marketplace.json").read_text())
        entry, = marketplace["plugins"]
        self.assertEqual(plugin["name"], entry["name"])
        self.assertEqual((ROOT / entry["source"] / plugin["skills"][0] / plugin["name"]).resolve(), SKILL)
        head = (SKILL / "SKILL.md").read_text().split("---")[1]
        self.assertIn("name: " + SKILL.name, head.splitlines())
        for page in ROOT.rglob("*.md"):
            for link in re.findall(r"\]\(([^)#:]+)(?:#[^)]*)?\)", page.read_text()):
                self.assertTrue((page.parent / link).exists(), (page, link))

    def test_virtual_desk_and_refusal(self):
        # A pre-existing ROBOT must never override the fresh simulator.
        run = invoke(RUNNER, target="127.0.0.1:1")
        self.assertIn("'state': 'over'", run.stdout)
        self.assertIn("'outcome': 'spoken'", run.stdout)
        self.assertIn("'colour': 'cyan'", run.stdout)
        dropped = invoke(RUNNER, "--drop", "--fast", target="127.0.0.1:1", ok=False)
        self.assertNotEqual(dropped.returncode, 0)
        self.assertIn("dropped", dropped.stderr)
        self.assertNotIn("Speech", dropped.stdout)
        self.assertNotIn("Light", dropped.stdout)

    def test_custom_program_exit_and_cleanup(self):
        with tempfile.TemporaryDirectory() as folder:
            program = Path(folder) / "example.py"
            program.write_text("import os, sys\nprint(os.environ['ROBOT'])\nsys.exit(17)\n")
            run = invoke(RUNNER, program, target="127.0.0.1:1", ok=False)
            self.assertEqual(run.returncode, 17, run.stderr)
            host, port = run.stdout.splitlines()[-1].split(":")
            self.assertEqual(host, "127.0.0.1")
            self.assertNotEqual(port, "1")
            with self.assertRaises(OSError):
                socket.create_connection((host, int(port)), timeout=1).close()

    def test_cli_and_python_examples(self):
        with simulator() as target:
            _, services, presence = commands("SKILL.md", target)
            self.assertIn("voice/say", services)
            self.assertIn("someone", presence)
            speech, tools, result, light = commands("references/api.md", target)
            self.assertIn("spoken", speech)
            self.assertIn("light_colour", tools)
            self.assertIn("true", result)
            self.assertIn("cyan", light)
            self.assertIn("ready", list(commands("references/bridge.md", target))[-1])
            for page, expected in [
                ("SKILL.md", "voice/say"),
                ("references/bridge.md", "ready"),
                ("references/camera.md", "JPEG bytes"),
            ]:
                code = block(page, "python")
                self.assertIn(expected, invoke("-c", code, target=target).stdout)

    def test_return_after_absence(self):
        with simulator() as target:
            with subprocess.Popen(
                [sys.executable, "-c", block("references/patterns.md", "python")],
                env=dict(os.environ, ROBOT=target), stdout=subprocess.PIPE, text=True,
            ) as program:
                try:
                    self.assertEqual(program.stdout.readline().strip(), "Listening")
                    list(commands("references/testing.md", target))
                    out, _ = program.communicate(timeout=15)
                    self.assertEqual(program.returncode, 0)
                    self.assertEqual(out.strip(), "Shown True")
                finally:
                    if program.poll() is None:
                        program.kill()


if __name__ == "__main__":
    unittest.main()
