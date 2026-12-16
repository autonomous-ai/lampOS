"""Real three-way replay in a tiny repository, including identical files."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

TOOL = Path(__file__).resolve().with_name("resume-installed.py")


class Carry(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name) / "repo"
        self.root.mkdir()
        self.git("init", "-q")
        self.git("config", "user.email", "test@example.invalid")
        self.git("config", "user.name", "Test")
        self.src = Path("os/crates/body/src/bin")
        self.old = self.src / "lamp-body.rs"
        self.new = self.src / "pai-body.rs"
        (self.root / self.src).mkdir(parents=True)
        (self.root / self.old).write_text("lamp-body\n")
        (self.root / "same").write_text("lamp-body\n")
        (self.root / "removed").write_text("old")
        self.base = self.commit("old")
        self.git("mv", str(self.old), str(self.new))
        (self.root / self.new).write_text("pai-body\n")
        product = self.root / "os/deploy/product"
        product.mkdir(parents=True)
        (product / "pai-voice.service").touch()
        self.onto = self.commit("rename")
        self.git("checkout", "-q", "--detach", self.base)
        (self.root / self.old).write_text("lamp-body --new\n")
        (self.root / "new").write_bytes(b"\0binary")
        (self.root / "new").chmod(0o755)
        (self.root / "removed").unlink()
        self.head = self.commit("feature")

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.root).decode().strip()

    def commit(self, message):
        self.git("add", "-A")
        self.git("commit", "-qm", message)
        return self.git("rev-parse", "HEAD")

    def run_tool(self, *args):
        return subprocess.run([sys.executable, "-B", str(TOOL), "--old-target", self.base,
                               "--onto", self.onto, *args], cwd=self.root, capture_output=True, text=True)

    def test_only_materialize_reviewed_tree(self):
        preview = self.run_tool()
        self.assertEqual(preview.returncode, 0, preview.stderr)
        digest = preview.stdout.split()[-1]
        dest = self.root.parent / "review"
        self.assertNotEqual(self.run_tool("--accept", "wrong", "--out", dest).returncode, 0)
        self.assertFalse(dest.exists())
        result = self.run_tool("--accept", digest, "--out", dest)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((dest / self.new).read_text(), "pai-body --new\n")
        self.assertEqual((dest / "same").read_text(), "lamp-body\n")
        self.assertEqual((dest / "new").read_bytes(), b"\0binary")
        self.assertTrue((dest / "new").stat().st_mode & 0o100)
        self.assertFalse((dest / "removed").exists())
        self.assertEqual(self.git("rev-parse", "HEAD"), self.head)
        self.assertEqual(self.git("status", "--porcelain"), "")

    def test_colliding_addition_refused(self):
        (self.root / self.new).write_text("unexpected")
        self.commit("collision")
        result = self.run_tool()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("multiple sources", result.stderr)


if __name__ == "__main__":
    unittest.main()
