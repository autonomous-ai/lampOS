"""Synthetic file bytes, real workspace target inventory and package classification."""
import hashlib
import json
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile
import unittest

P = runpy.run_path(str(Path(__file__).with_name("lampos-publish-proof.py")))


def checksums(folder):
    (folder / "SHA256SUMS").write_text("".join(
        f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n"
        for path in sorted(folder.iterdir()) if path.name not in ("TREE", "SHA256SUMS")))


class Export(unittest.TestCase):
    def test_all_product_targets_can_switch_without_renaming_distribution_assets(self):
        targets = P["metadata"]()
        def product(name):
            return name if name == "lamp-update" else "pai-" + name.partition("-")[2]
        for package in targets["packages"]:
            for target in package["targets"]:
                if target["kind"] == ["bin"]:
                    target["name"] = product(target["name"])
        names = {name for name, _ in P["EXPORT"]["inventory"](targets).values()}
        self.assertIn("lamp-update", names)
        self.assertIn("pai-voice", names)
        self.assertNotIn("pai-update", names)
        relative = "os/deploy/package-binaries.json"
        groups = json.loads((P["SOURCE"] / relative).read_text())
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp, relative)
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps({k: list(map(product, v)) for k, v in groups.items() if k != "_comment"}))
            pub = P["PUBLISH"]["Publisher"](tmp, tmp, {})
            retained = pub.release_binaries(dict.fromkeys(names))
            self.assertIn("pai-voice", retained)
            self.assertIn("lamp-update", retained)
            self.assertNotIn("pai-station", retained)
            self.assertEqual(P["PUBLISH"]["CHANNEL"], "lamp-voice")

    def test_full_inventory_and_reused_copy(self):
        targets = P["metadata"]()
        with tempfile.TemporaryDirectory() as tmp:
            first, second = Path(tmp, "first"), Path(tmp, "second")
            first.mkdir()
            for name, _ in P["EXPORT"]["inventory"](targets).values():
                (first / name).write_bytes(name.encode())
            tree = subprocess.check_output(["git", "-C", P["SOURCE"], "rev-parse", "HEAD^{tree}"])
            (first / "TREE").write_bytes(tree)
            checksums(first)
            shutil.copytree(first, second)
            files, retained = P["check"](first, targets)
            self.assertIn("lamp-update", retained)
            self.assertNotIn("schedule_check", retained)
            P["compare"](files, P["check"](second, targets)[0])
            (second / "lamp-update").write_bytes(b"other")
            checksums(second)
            with self.assertRaisesRegex(ValueError, "lamp-update"):
                P["compare"](files, P["check"](second, targets)[0])
            (second / "replay_cost").unlink()
            checksums(second)
            with self.assertRaisesRegex(ValueError, "replay_cost"):
                P["check"](second, targets)
            (second / "TREE").write_text("a" * 40 + "\n")
            with self.assertRaisesRegex(P["PUBLISH"]["Refused"], "another tree"):
                P["check"](second, targets)


if __name__ == "__main__":
    unittest.main()
