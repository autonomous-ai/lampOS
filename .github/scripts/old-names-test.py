"""The old-names check against a real temporary repository."""
import contextlib
import importlib.util
import io
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

spec = importlib.util.spec_from_file_location("old_names", Path(__file__).with_name("old-names.py"))
O = importlib.util.module_from_spec(spec)
spec.loader.exec_module(O)


class OldNames(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.cwd = os.getcwd()
        os.chdir(self.root)
        for args in (["init", "-q", "-b", "main"], ["config", "user.email", "t@example.org"],
                     ["config", "user.name", "t"], ["config", "commit.gpgsign", "false"]):
            subprocess.run(["git", *args], check=True)
        self.write({"os/tools/run.sh": "export LAMP_HOST=lamp-0001\nls /opt/pai\n",
                    "os/docs/guide.md": "Set PAI_X.\n",
                    "os/tools/old.sh": "cat /etc/lampOS/a\ncat /etc/lampOS/b\n"})
        self.commit("base")
        subprocess.run(["git", "branch", "base"], check=True)

    def tearDown(self):
        os.chdir(self.cwd)
        self.tmp.cleanup()

    def write(self, files):
        for name, text in files.items():
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)

    def commit(self, message):
        subprocess.run(["git", "add", "-A"], check=True)
        subprocess.run(["git", "commit", "-q", "-m", message], check=True)

    def check(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = O.main(["--base", "base"])
        return code, out.getvalue()

    def test_a_new_old_name_fails_and_names_the_file(self):
        self.write({"os/tools/run.sh": "export LAMP_HOST=lamp-0001\nls /opt/pai\nls /run/lampos-bus\n"})
        self.commit("adds one")
        code, out = self.check()
        self.assertEqual(code, 1)
        self.assertIn("os/tools/run.sh: 1 more old name", out)

    def test_a_new_file_with_an_old_name_fails(self):
        self.write({"os/tools/new.py": "KEY = 'LAMP_TOKEN'\n"})
        self.commit("new file")
        self.assertEqual(self.check()[0], 1)

    def test_editing_a_line_that_holds_an_old_name_passes(self):
        self.write({"os/tools/run.sh": "export LAMP_HOST=lamp-0002\nls /opt/pai\n"})
        self.commit("edit")
        self.assertEqual(self.check(), (0, self.check()[1]))
        self.assertIn("No file gains an old name.", self.check()[1])

    def test_renaming_names_passes_and_a_moved_file_keeps_its_count(self):
        self.write({"os/tools/old.sh": "cat /etc/pai/a\ncat /etc/lampOS/b\n"})
        subprocess.run(["git", "mv", "os/tools/run.sh", "os/tools/run-lamp.sh"], check=True)
        self.commit("rename one, move a file")
        code, out = self.check()
        self.assertEqual(code, 0, out)

    def test_a_deleted_file_only_removes(self):
        subprocess.run(["git", "rm", "-q", "os/tools/old.sh"], check=True)
        self.commit("delete")
        self.assertEqual(self.check()[0], 0)

    def test_kept_places_and_dated_doc_lines_may_add(self):
        self.write({"os/crates/update/src/migration/new.rs": "const OLD: &str = \"/opt/lampOS\";\n",
                    "os/crates/voice/tests/it.rs": "env(\"LAMP_X\")\n",
                    "os/tools/test_run.py": "LAMP_X\n",
                    "os/tools/run-test.sh": "LAMP_X\n",
                    "os/docs/verification/cap.jsonl": "{\"LAMP_X\":1}\n",
                    "os/docs/guide.md": "Set PAI_X.\n18 Dec: lamp-dbda still had /etc/lampOS/a.\n"})
        self.commit("kept")
        code, out = self.check()
        self.assertEqual(code, 0, out)
        self.write({"os/docs/guide.md": "Set PAI_X.\n18 Dec: lamp-dbda still had /etc/lampOS/a.\nSet LAMP_Y.\n"})
        self.commit("undated doc line")
        self.assertEqual(self.check()[0], 1)

    def test_a_changed_line_that_starts_with_dashes_is_not_a_header(self):
        self.write({"os/tools/q.sql": "-- reads /etc/pai/x\nselect 1;\n"})
        self.commit("sql")
        subprocess.run(["git", "branch", "-f", "base"], check=True)
        self.write({"os/tools/q.sql": "-- reads /etc/lampOS/x\nselect 1;\n"})
        self.commit("back to old")
        code, out = self.check()
        self.assertEqual(code, 1, out)
        self.assertIn("os/tools/q.sql", out)

    def test_rust_unit_tests_and_store_maps_may_add(self):
        # The tests-9674 review on #11581: tests.rs, a #[cfg(test)] part, the updater's store map.
        self.write({"os/crates/body/src/body/tests.rs": "const OLD: &str = \"/opt/lampOS\";\n",
                    "os/crates/voice/src/x.rs": "fn f() {}\n\n#[cfg(test)]\nmod tests {\n    const O: &str = \"LAMP_X\";\n}\n",
                    "os/crates/update/src/private_stores.rs": "(\"/var/lib/lampos-tasks\", \"/var/lib/pai-tasks\")\n"})
        self.commit("kept rust")
        code, out = self.check()
        self.assertEqual(code, 0, out)
        self.write({"os/crates/voice/src/x.rs": "fn f() { env(\"LAMP_Y\") }\n\n#[cfg(test)]\nmod tests {\n    const O: &str = \"LAMP_X\";\n}\n"})
        self.commit("product line above the tests")
        code, out = self.check()
        self.assertEqual(code, 1, out)
        self.assertIn("os/crates/voice/src/x.rs: 1 more", out)

    def test_a_test_only_helper_does_not_start_the_tests(self):
        # The tests-9674 review on #11581: install.rs has `#[cfg(test)] fn …` above product code.
        body = "#[cfg(test)]\nfn helper() {}\n\nfn product() {}\n\n#[cfg(test)]\n#[allow(unused)]\nmod tests {\n}\n"
        self.write({"os/crates/update/src/install.rs": body})
        self.commit("helper")
        subprocess.run(["git", "branch", "-f", "base"], check=True)
        self.write({"os/crates/update/src/install.rs": body.replace("fn product() {}", "fn product() { on(\"/etc/lampOS/x\") }")})
        self.commit("product line below the helper")
        code, out = self.check()
        self.assertEqual(code, 1, out)
        self.write({"os/crates/update/src/install.rs": body.replace("mod tests {\n", "mod tests {\n    const O: &str = \"LAMP_X\";\n")})
        self.commit("only the tests module")
        self.assertEqual(self.check()[0], 0)

    def test_lamp_starts_a_name(self):
        self.write({"os/tools/gl.c": "glTexParameteri(t, CLAMP_TO_EDGE);\n", "os/tools/owner.sh": "export PAI_LAMP_LINES_OWNER=voice\n"})
        self.commit("clamp")
        self.assertEqual(self.check()[0], 0)
        self.write({"os/tools/unit.rs": "let unit = \"[Service]\\nLAMP_BUS=on\\n\";\n"})
        self.commit("escaped")
        self.assertEqual(self.check()[0], 1)

    def test_the_count_left_by_area(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(O.main([]), 0)
        self.assertIn("Old names left outside the kept places: 3", out.getvalue())
        self.assertIn("     3  os/tools", out.getvalue())


if __name__ == "__main__":
    unittest.main()
