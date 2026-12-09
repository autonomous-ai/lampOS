import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import seal  # noqa: E402


class Seal(unittest.TestCase):
    def kit(self, tmp, order_ok=True):
        folder = Path(tmp) / "kit"
        folder.mkdir()
        shutil.copy(HERE / "friday-three-order.json", folder)
        shutil.copy(HERE / "README.md", folder)
        (folder / "friday_run.py").write_text("# stand-in\n")
        if not order_ok:
            (folder / "friday-three-order.json").write_text("[]")
        subprocess.run(["git", "init", "-q", str(folder)], check=True)
        subprocess.run(["git", "-C", str(folder), "add", "."], check=True)
        subprocess.run(["git", "-C", str(folder), "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "t"],
                       check=True)
        return folder

    def test_the_sums_cover_every_tracked_file_and_check_clean(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = self.kit(tmp)
            out = seal.seal(folder)
            self.assertEqual(out["files"], 3)
            self.assertEqual(out["order_sha256"], seal.ORDER_SHA)
            check = subprocess.run(["shasum", "-a", "256", "-c", seal.SUMS], cwd=folder, capture_output=True, text=True)
            self.assertEqual(check.returncode, 0, check.stdout + check.stderr)
            (folder / "friday_run.py").write_text("# changed\n")
            check = subprocess.run(["shasum", "-a", "256", "-c", seal.SUMS], cwd=folder, capture_output=True, text=True)
            self.assertNotEqual(check.returncode, 0)

    def test_a_kit_with_uncommitted_changes_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = self.kit(tmp)
            (folder / "friday_run.py").write_text("# not committed\n")
            with self.assertRaises(SystemExit):
                seal.seal(folder)

    def test_a_changed_order_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = self.kit(tmp, order_ok=False)
            with self.assertRaises(SystemExit):
                seal.seal(folder)


if __name__ == "__main__":
    unittest.main()
