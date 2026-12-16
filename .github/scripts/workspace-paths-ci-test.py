"""Exercise the unfiltered workspace check in a miniature tracked checkout."""
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest


class WorkspacePaths(unittest.TestCase):
    def test_moved_inputs_trigger_their_own_checks(self):
        # Test one path at a time. A bulk move also changes the workflows
        # themselves and can make a missing input look covered.
        scripts = Path(__file__).resolve().parent
        matcher = runpy.run_path(str(scripts / "lampos-required.py"))
        cases = {
            "os/crates/body/fixtures/reach-map-4ace-v2.json": "sdk sim guide-parity-container virtual-image",
            "os/crates/sim/src/audio.mjs": "sdk sim guide-parity-container virtual-image",
            "os/tools/conversation-scorer/run_local.py": "sdk sim guide-parity-container",
            "sdk/mcp/pyproject.toml": "dev sdk sim guide-parity-container",
            "sdk/agent-skill/physical-ai/SKILL.md": "dev sdk sim",
            "sdk/js/package.json": "dev",
            "skills/bedtime-morning/skill.toml": "arm64 clippy sdk sim virtual-robot",
            "models/name/SOURCE.md": "arm64 clippy sim",
            "team/builders/README.md": "doc-links",
            "robots/lamp/robot.toml": "robot-cts virtual-robot",
            "robots/lamp/imager/build-orangepi-v2.sh": "robot-cts imager",
        }
        # Product builds and guide recordings deliberately exclude unrelated
        # kit inputs. Keep the narrower routing introduced after the move.
        excluded = {
            "sdk/js/package.json": "arm64 clippy guide-parity",
            "sdk/agent-skill/physical-ai/SKILL.md": "guide-parity-container",
        }
        for path, checks in cases.items():
            for check in checks.split() + excluded.get(path, "").split():
                with self.subTest(path=path, check=check):
                    workflow = scripts.parent / "workflows" / f"lampos-{check}.yml"
                    patterns = matcher["pr_paths"](workflow.read_text())
                    self.assertIsNotNone(patterns)
                    self.assertEqual(matcher["taken"](patterns, [path]), check in checks.split(), patterns)

    def test_workflow_and_script_paths(self):
        check = Path(__file__).with_name("workspace-paths.py").resolve()
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            subprocess.run(["git", "init", "-q"], cwd=root, check=True)
            workflow = root / ".github/workflows/build.yml"
            script = root / ".github/scripts/build.py"
            manifest = root / "os/Cargo.toml"
            for path in (workflow, script, manifest):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.touch()
            subprocess.run(["git", "add", "--", workflow, script, manifest], cwd=root, check=True)

            # Build the old spelling at runtime so the checker can scan this file too.
            old = "lamp" + "OS"
            workflow.write_text(f"on:\n  push:\n    paths: ['README.md', {old}]\n  pull_request:\n    paths-ignore:\n      - '{old}/docs/**'\n"
                                f"      - {old}\ndefaults:\n  run:\n    working-directory: {old}\n")
            script.write_text(f"Path('{old}')\nroot = '{old}/os/helpers'\nrun(cwd='{old}')\n")
            result = subprocess.run([sys.executable, check], cwd=root, text=True, capture_output=True)
            self.assertEqual(result.returncode, 1, result.stderr)
            for path, lines in ((workflow, (3, 6, 7, 10)), (script, (1, 2, 3))):
                for line in lines:
                    self.assertIn(f"{path.relative_to(root)}:{line}: old workspace path", result.stdout)

            workflow.write_text("    paths: ['os/**']\n    working-directory: os\n")
            script.write_text(f"Path('/opt/{old}/bin')\nurl = 'https://github.com/autonomous-ai/{old}/releases'\n")
            subprocess.run([sys.executable, check], cwd=root, check=True)


if __name__ == "__main__":
    unittest.main()
