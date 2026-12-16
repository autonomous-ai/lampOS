"""Offline replay tests. Run python3 os/tools/test_check_rename_replay.py."""

from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

from check_rename_replay import git, replay


class ReplayTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        git(self.root, "init", "-q")
        for name in ("live", "record"):
            (self.root / name).write_text("old")
        (self.root / ".gitignore").write_text("ignored\n")
        git(self.root, "add", ".")
        git(self.root, "-c", "user.name=Test", "-c", "user.email=test@example.org",
            "-c", "commit.gpgSign=false", "commit", "-qm", "fixture")
        (self.root / "live").write_text("uncommitted")

    def check(self, code, expected=None):
        command = [sys.executable, "-c", "from pathlib import Path as P\n" + code]
        replay(self.root, "HEAD", command, expected, keep=("record",))

    def test_rename_uses_committed_input_and_leaves_source_alone(self):
        self.check("if P('live').exists():\n"
                   "    assert P('live').read_text() == 'old'\n"
                   "    P('live').rename('new')")
        self.assertEqual((self.root / "live").read_text(), "uncommitted")
        self.assertEqual(git(self.root, "status", "--porcelain"), "M live")

    @patch.dict("os.environ", {"GIT_WORK_TREE": "/unexpected"})
    def test_refuses_redirected_work_tree(self):
        with self.assertRaisesRegex(ValueError, "unset GIT_WORK_TREE"):
            self.check("pass")

    def test_rejects_no_op(self):
        with self.assertRaisesRegex(ValueError, "first pass changed nothing"):
            self.check("pass")

    def test_rejects_renamed_evidence(self):
        with self.assertRaisesRegex(ValueError, "protected inputs changed"):
            self.check("P('record').rename('changed')")

    def test_rejects_wrong_expected_tree(self):
        with self.assertRaisesRegex(ValueError, "differs from expected tree"):
            self.check("P('live').write_text('new')", "HEAD")

    def test_rejects_second_run_drift(self):
        for change in ("P('ignored').touch()", "P('live').chmod(0o755)",
                       "P('live').unlink()", "P('live').write_text('again')"):
            with self.subTest(change=change), self.assertRaisesRegex(
                    ValueError, "second pass changed files"):
                self.check("if P('live').read_text() == 'old':\n"
                           "    P('live').write_text('new')\n"
                           "else:\n    " + change)


if __name__ == "__main__":
    unittest.main()
