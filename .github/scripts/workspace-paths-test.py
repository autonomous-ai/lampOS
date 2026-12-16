"""Check the same substitutions used by the move and the CI guard."""
from pathlib import Path
import runpy
import unittest

rewrite = runpy.run_path(str(Path(__file__).with_name("workspace-paths.py")))["rewrite"]
OLD = "lampOS"


class Paths(unittest.TestCase):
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
