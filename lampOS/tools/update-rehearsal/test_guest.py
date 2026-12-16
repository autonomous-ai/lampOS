"""Offline checks for the 21161 rehearsal fixture."""
import hashlib
from pathlib import Path
import tempfile
import unittest

import guest


class Rehearsal(unittest.TestCase):
    def test_candidate_verification_and_switch(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            original = root / "baseline"
            original.mkdir()
            (original / "lamp-update").write_bytes(b"baseline")
            current = root / "current"
            current.symlink_to(original.name)
            binary = root / "candidate"
            binary.write_bytes(b"new")
            binary.chmod(0o755)
            with self.assertRaises(ValueError):
                guest.stage(binary, "0" * 64, current)
            self.assertEqual(current.resolve(), original)
            guest.stage(binary, hashlib.sha256(b"new").hexdigest(), current)
            self.assertEqual((current / "lamp-update").read_bytes(), b"new")
            self.assertEqual((original / "lamp-update").read_bytes(), b"baseline")

    def test_walk(self):
        self.assertEqual(len(guest.walked()["steps"]), 9)
        for step in guest.walked()["steps"].values():
            self.assertEqual(step["outcome"], "later")

    def test_boot_grace(self):
        self.assertEqual(guest.boot_wait(130), 51)
        self.assertEqual(guest.boot_wait(180.5), 0.5)
        self.assertEqual(guest.boot_wait(190), 0)

    def test_switch_and_confirmed_self_update(self):
        success = "switched to build 21214; every part is well"
        handoff = ("lamp-update: build 21214 runs; lamp-update switches from its build old to new\n"
                   "lamp-update: confirmed: lamp-update runs its new build\nup to date: build 21214")
        for text in (success, handoff):
            self.assertTrue(guest.switched(21214, 0, 21214, text, False))
            self.assertFalse(guest.switched(21214, 0, 21161, text, False))
            self.assertFalse(guest.switched(21214, 0, 21214, text, True))
            self.assertFalse(guest.switched(21214, 1, 21214, text, False))
        for text in ("up to date: build 21214", handoff.replace("confirmed:", "waiting:"),
                     "switched to build 21214 and kept; held: busy"):
            self.assertFalse(guest.switched(21214, 0, 21214, text, False))


if __name__ == "__main__":
    unittest.main()
