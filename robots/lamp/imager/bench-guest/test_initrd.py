"""Check the optional module archive without loading code on the host."""
from pathlib import Path
import subprocess
import tempfile
import unittest


class Initrd(unittest.TestCase):
    def test_optional_module(self):
        script = Path(__file__).with_name("prepare-initrd.sh").resolve()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            source = folder / "generic"
            source.write_bytes(b"odd")
            module = folder / "i2c-stub.ko"
            marker = b"test-only-module-content"
            module.write_bytes(marker)
            for label, args in (("plain", []), ("stub", [module])):
                output = folder / label
                subprocess.run([script, source, output, *args], check=True)
                image = output.read_bytes()
                self.assertTrue(image.startswith(b"odd\0" + b"070701"))
                self.assertIn(b"bench-init\0", image)
                self.assertEqual(image.count(marker), len(args))
            self.assertEqual(source.read_bytes(), b"odd")

    def test_invalid_module_leaves_no_output(self):
        script = Path(__file__).with_name("prepare-initrd.sh").resolve()
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            out = folder / "out"
            module = folder / "i2c-stub.ko"
            for case in ("missing", "empty", "link", "other"):
                if case == "empty":
                    module.touch()
                if case == "link":
                    module.unlink()
                    module.symlink_to(script)
                with self.subTest(case=case):
                    result = subprocess.run(
                        [script, script, out, script if case == "other" else module]
                    )
                    self.assertNotEqual(result.returncode, 0)
                    self.assertFalse(out.exists())
