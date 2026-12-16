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

    def test_review_conflicts_in_detached_tree_with_clean_edits(self):
        self.git("checkout", "-q", "--detach", self.onto)
        (self.root / self.new).write_text("pai-body --other\n")
        self.onto = self.commit("another change")
        self.git("checkout", "-q", "--detach", self.head)
        patch = self.root.parent / "mapped.patch"
        preview = self.run_tool("--patch", patch)
        self.assertEqual(preview.returncode, 0, preview.stderr)
        self.assertIn("Conflicts", preview.stdout)
        self.assertIn(b"+pai-body --new", patch.read_bytes())
        out = self.root.parent / "review"
        self.assertNotEqual(self.run_tool("--accept", "bad", "--out", out).returncode, 0)
        self.assertFalse(out.exists())
        result = self.run_tool("--accept", preview.stdout.split()[-1], "--out", out)
        self.assertEqual(result.returncode, 0, result.stderr)
        markers = (out / self.new).read_text()
        for part in ("<<<<<<<", "pai-body --other", "=======", "pai-body --new", ">>>>>>>"):
            self.assertIn(part, markers)
        self.assertEqual(len(self.git("-C", str(out), "ls-files", "-u").splitlines()), 3)
        self.assertEqual((out / "new").read_bytes(), b"\0binary")
        self.assertFalse((out / "removed").exists())
        self.assertEqual(self.git("rev-parse", "HEAD"), self.head)
        self.assertEqual(self.git("status", "--porcelain"), "")

    def test_branch_registry_and_live_docs_only(self):
        src = self.root / "os/crates/update/src"
        src.mkdir(parents=True)
        (src / "tap_install.rs").write_text(
            "pub const ENGINES: [&Engine; 1] = [\n    &crate::gemini_install::ENGINE,\n];\n")
        wrapper = 'pub const OLD_WRAPPER_TEXT: &str = r#"lamp-tasks"#;\n'
        (src / "gemini_install.rs").write_text(wrapper + "lamp-cloud LAMP_GEMINI_ON_LAMP LAMP_CONTROL_TOKEN\n")
        (src / "other_install.rs").write_text("lamp-cloud\n")
        for page in ("live.md", "vi/live.md", "verification/old.md", "vi/verification/old.md"):
            path = self.root / "os/docs" / page
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("lamp-tasks /etc/lampOS/ LAMP_GEMINI_ON_LAMP LAMP_CONTROL_TOKEN\n")
        self.commit("add a tap installer and docs")
        preview = self.run_tool()
        self.assertEqual(preview.returncode, 0, preview.stderr)
        out = self.root.parent / "review"
        result = self.run_tool("--accept", preview.stdout.split()[-1], "--out", out)
        self.assertEqual(result.returncode, 0, result.stderr)
        installed = out / src.relative_to(self.root)
        self.assertEqual((installed / "gemini_install.rs").read_text(),
                         wrapper + "pai-cloud LAMP_GEMINI_ON_LAMP PAI_CONTROL_TOKEN\n")
        self.assertEqual((installed / "other_install.rs").read_text(), "lamp-cloud\n")
        for docs in (out / "os/docs", out / "os/docs/vi"):
            self.assertEqual((docs / "live.md").read_text(), "pai-tasks /etc/pai/ LAMP_GEMINI_ON_LAMP PAI_CONTROL_TOKEN\n")
            self.assertEqual((docs / "verification/old.md").read_text(), "lamp-tasks /etc/lampOS/ LAMP_GEMINI_ON_LAMP LAMP_CONTROL_TOKEN\n")

    def test_old_stack_keeps_missing_parent_file_for_resolution(self):
        # The rebuild parent has a rules document the landing never had.
        rules = self.root / "lampOS" / "docs/rules.md"
        rules.parent.mkdir(parents=True)
        rules.write_text("lamp-skills before\n")
        binary = self.root / "lampOS" / "crates/body/src/bin/lamp-body.rs"
        binary.parent.mkdir(parents=True)
        (self.root / self.old).rename(binary)
        self.base = self.commit("old parent")
        rules.write_text("lamp-skills after\n")
        skill = self.root / "lampOS" / "skills/example/SKILL.md"
        skill.parent.mkdir(parents=True)
        skill.write_text("skill text\n")
        binary.write_text("lamp-body --feature\n")
        self.head = self.commit("old stack")
        preview = self.run_tool()
        self.assertEqual(preview.returncode, 0, preview.stderr)
        self.assertIn("Deleted on landing, modified on branch: os/docs/rules.md", preview.stdout)
        out = self.root.parent / "review"
        result = self.run_tool("--accept", preview.stdout.split()[-1], "--out", out)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse((out / "lampOS").exists())
        self.assertEqual((out / "skills/example/SKILL.md").read_text(), "skill text\n")
        self.assertIn("pai-body --feature", (out / self.new).read_text())
        self.assertEqual((out / "os/docs/rules.md").read_text(), "pai-skills after\n")
        self.assertEqual(self.git("-C", str(out), "show", ":1:os/docs/rules.md"), "pai-skills before")
        self.assertEqual(self.git("-C", str(out), "show", ":3:os/docs/rules.md"), "pai-skills after")
        self.assertIn("DU os/docs/rules.md", self.git("-C", str(out), "status", "--porcelain"))
        self.assertEqual(self.git("status", "--porcelain"), "")

    def test_missing_file_is_the_entire_delta(self):
        self.git("checkout", "-q", "--detach", self.base)
        (self.root / "removed").write_text("modified")
        modified = self.commit("modify")
        self.git("checkout", "-q", "--detach", self.onto)
        (self.root / "removed").unlink()
        self.onto = self.commit("delete")
        self.git("checkout", "-q", "--detach", modified)
        preview = self.run_tool()
        self.assertEqual(preview.returncode, 0, preview.stderr)
        out = self.root.parent / "review"
        result = self.run_tool("--accept", preview.stdout.split()[-1], "--out", out)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((out / "removed").read_text(), "modified")
        self.assertEqual(self.git("-C", str(out), "status", "--porcelain"), "DU removed")

    def test_refuse_unknown_layout_and_old_to_new_collision(self):
        legacy = self.root / "lampOS" / "dev/file"
        legacy.parent.mkdir(parents=True)
        legacy.write_text("unknown")
        self.commit("unsupported")
        self.assertIn("resolve the earlier layout", self.run_tool().stderr)
        legacy.unlink()
        for root in ("lampOS", "os"):
            page = self.root / root / "docs/one.md"
            page.parent.mkdir(parents=True)
            page.write_text("docs")
        self.commit("two sources")
        self.assertIn("multiple sources", self.run_tool().stderr)

    def test_colliding_addition_refused(self):
        (self.root / self.new).write_text("unexpected")
        self.commit("collision")
        result = self.run_tool()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("multiple sources", result.stderr)


if __name__ == "__main__":
    unittest.main()
