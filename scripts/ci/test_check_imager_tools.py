"""Exercise missing-tool and platform failures without installing packages."""

import contextlib
import importlib.util
import io
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location(
    "check_imager_tools", Path(__file__).with_name("check_imager_tools.py")
)
tools = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tools)


class ImagerToolsTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.bin = Path(directory.name)
        for name in tools.REQUIRED_TOOLS:
            executable = self.bin / name
            # These may be discovered, but must never be executed by the check.
            executable.write_text("#!/bin/sh\nexit 99\n")
            executable.chmod(0o755)

    def check(self, platform="linux"):
        stdout, stderr = io.StringIO(), io.StringIO()
        with patch.dict(os.environ, {"PATH": str(self.bin)}), \
                patch.object(tools.sys, "platform", platform), \
                contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            status = tools.main()
        return status, stdout.getvalue(), stderr.getvalue()

    def test_present_tools_pass_without_running_them_or_a_package_manager(self):
        status, stdout, stderr = self.check()
        self.assertEqual(status, 0)
        self.assertEqual(stderr, "")
        for name in tools.REQUIRED_TOOLS:
            self.assertIn(str(self.bin / name), stdout)

    def test_each_required_tool_is_mandatory(self):
        for name in tools.REQUIRED_TOOLS:
            with self.subTest(tool=name):
                executable = self.bin / name
                executable.chmod(0o644)
                status, _, stderr = self.check()
                self.assertEqual(status, 1)
                self.assertIn("missing required tools: " + name + ".", stderr)
                executable.chmod(0o755)

    def test_reports_all_missing_tools(self):
        for executable in self.bin.iterdir():
            executable.unlink()
        status, _, stderr = self.check()
        self.assertEqual(status, 1)
        self.assertIn(", ".join(tools.REQUIRED_TOOLS), stderr)

    def test_non_linux_cannot_silently_skip_ext4(self):
        for platform in ("darwin", "win32"):
            with self.subTest(platform=platform):
                status, _, stderr = self.check(platform)
                self.assertEqual(status, 1)
                self.assertIn("requires Linux", stderr)


if __name__ == "__main__":
    unittest.main()
