"""Check the same substitutions used by the move and the CI guard."""
from pathlib import Path
import runpy
import unittest

rewrite = runpy.run_path(str(Path(__file__).with_name("workspace-paths.py")))["rewrite"]
OLD = "lampOS"


class Paths(unittest.TestCase):
    def test_installed_comments_stay_stable_but_source_paths_move(self):
        source = Path("os/crates/update/src/harness_install.rs")
        header = "# See " + OLD + "/docs/install.md"
        self.assertEqual(rewrite(source, header), header)
        link = OLD + "/docs/install.md"
        self.assertEqual(rewrite(source, link), "os/docs/install.md")
        self.assertEqual(rewrite(Path("skills/other/SKILL.md"), link), "os/docs/install.md")
        self.assertEqual(rewrite(Path("skills/faq/SKILL.md"), link), link)
        self.assertEqual(rewrite(Path("os/docs/updates.md"), header), "# See os/docs/install.md")
        layout = runpy.run_path(str(Path(__file__).with_name("move-layout.py")))
        self.assertTrue(layout["as_shipped"]("os/deploy/lamp-4ace/lamp-skills.service"))
        self.assertFalse(layout["as_shipped"]("os/deploy/lamp-4ace/RUNBOOK.md"))

    def test_readme_layout(self):
        layout = runpy.run_path(str(Path(__file__).with_name("move-layout.py")))
        def stale(line):
            return layout["README_OLD"].search(layout["DEVICE_PATH"].sub("/", line))

        for line in (OLD + "/docs", "os/" + "dev/", "../dev/" + "python",
                     "os/" + "sdk/", "autonomous-ai/" + OLD, "origin/lamp-voice",
                     "--base lamp-voice", "lm doctor", "LAMP=robot", "lampos-kit",
                     "import lamp", "lampctl", "cargo test -p lamp-" + "skills",
                     "# " + OLD, OLD + " is an OS"):
            with self.subTest(stale=line):
                self.assertTrue(stale(line))
        for line in ("/opt/" + OLD + "/bin", "/etc/" + OLD + "/body",
                     "/var/lib/" + OLD + "/state", "/dev/null", "dev/tests/conformance/run_1",
                     "lamp-voice.service", "lampos-lamp-voice-123", "lampctl2",
                     "import lampos", "cargo test -p lamp-bridge", "ROBOT=robot pai doctor"):
            with self.subTest(current=line):
                self.assertFalse(stale(line))

    def test_checkout(self):
        for template in ("- '!{}/docs/**/*.md'", "working-directory: {}", "cd {}",
                         "hashFiles('{}/Cargo.lock')", 'cwd="{}"', 'Path("{}")',
                         "git archive HEAD README.md {} | tar", "[kit]({}/sdk/README.md)",
                         "https://github.com/autonomous-ai/lampOS/blob/HEAD/{}/tools",
                         "../" + OLD + "/{}/sdk/js", "COPY {}/crates ./crates"):
            with self.subTest(template=template):
                first = rewrite(Path("script"), template.format(OLD))
                self.assertEqual(first, template.format("os"))
                self.assertEqual(rewrite(Path("script"), first), first)

    def test_device_fixtures(self):
        for path, pattern in (("os/crates/tasks/src/hermes_config.rs", 'merged.matches("{}/skills")'),
                              ("os/crates/audio/tests/it/notice.rs", '../../../{}/models/id')):
            line = pattern.format(OLD)
            self.assertEqual(rewrite(Path(path), line), line)

    def test_migration_inputs_are_not_checkout_paths(self):
        for path, pattern in (
            ("os/tools/resume-installed.py", 'path.startswith("{}/")'),
            ("os/tools/test_rename_units.py", 'mapped("{}/voice/own")'),
            ("os/crates/update/src/migration/inventory.rs", 'lib.join("{}/voice/mute/record.json")'),
            ("os/crates/update/src/migration/transaction.rs", '"{}/skills"'),
            ("os/crates/update/src/migration/inventory.rs", '"{}/.private"'),
        ):
            line = pattern.format(OLD)
            self.assertEqual(rewrite(Path(path), line), line)
            self.assertEqual(rewrite(Path(path), OLD + "/crates"), "os/crates")
            self.assertEqual(rewrite(Path(".github/scripts/build.py"), line), pattern.format("os"))

    def test_installed_paths_and_history(self):
        for prefix in ("/etc/", "/opt/", "/var/lib/", "/run/", "@ETC@/",
                       "/home/lamp/.local/state/", "ConfigurationDirectory=",
                       "https://github.com/autonomous-ai/", "abcdef1234:",
                       "https://github.com/autonomous-ai/physical-ai/blob/abcdef1234/"):
            line = prefix + OLD + "/docs/page.md"
            self.assertEqual(rewrite(Path("page.md"), line), line)
        for line in ('USER_AGENT.starts_with("' + OLD + '/")',
                     'sub("/' + OLD + '/"; "/other/")', "name: lampOS on ARM64"):
            self.assertEqual(rewrite(Path("source"), line), line)


if __name__ == "__main__":
    unittest.main()
