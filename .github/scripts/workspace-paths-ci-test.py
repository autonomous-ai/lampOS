"""Exercise the unfiltered workspace check in a miniature tracked checkout."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


class WorkspacePaths(unittest.TestCase):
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
