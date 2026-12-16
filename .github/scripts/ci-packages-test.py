"""Exercise the check against Cargo uses beside intentionally unchanged device names."""
from pathlib import Path
import runpy
import tempfile
import unittest

guard = runpy.run_path(str(Path(__file__).with_name("ci-packages.py")))


class PackageCheck(unittest.TestCase):
    def test_only_package_references_change(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for path in ("os/crates/voice", "sdk/bridge", ".github/workflows", ".github/scripts"):
                (root / path).mkdir(parents=True)
            (root / "os/Cargo.toml").write_text('[workspace]\nmembers=["crates/voice", "../sdk/bridge"]')
            (root / "os/crates/voice/Cargo.toml").write_text('[package]\nname="pai-voice"')
            (root / "sdk/bridge/Cargo.toml").write_text('[package]\nname="lamp-bridge"')
            workflow = root / ".github/workflows/job.yml"
            workflow.write_text('cargo build -p pai-voice --bin lamp-voice -p lamp-bridge\n'
                                'cargo test -p "pai-$part" --features pai-voice/sim-paths\n')
            (root / ".github/scripts/lampos-publish-artifact.py").write_text('BINARY = "lamp-voice"')
            (root / ".github/scripts/lampos-pr-crates.py").write_text('PATHS = {"sdk/apps/lamp-school/": ("lamp-bridge",)}')
            self.assertEqual(list(guard["check"](root)), [])
            workflow.write_text('cargo build -p lamp-voice\ncargo build -p "lamp-$part"\n'
                                'binary_id(lamp-voice::test)\nselect(.name == "lamp-voice")\n'
                                'cargo build --features pai-voice/sim-paths,lamp-voice/other\n')
            (root / ".github/scripts/lampos-pr-crates.py").write_text('ALWAYS = {"lamp-voice"}')
            errors = list(guard["check"](root))
            self.assertEqual(len(errors), 6, errors)


if __name__ == "__main__":
    unittest.main()
