"""Offline tests for the #10966 review checklist."""
import hashlib
from pathlib import Path
import runpy
import unittest

check = runpy.run_path(str(Path(__file__).with_name("rename-coverage.py")))
SHA = "1" * 40
PIN = hashlib.sha256(b"one\ntwo").hexdigest()
TEXT = (f"Proof A = {SHA}\n\n" + check["HEADER"] + "\n---|---|---|---|---\n"
        "`two`|product|boot|unit|A|\n`one`|product|boot|unit|A|\n")


class Coverage(unittest.TestCase):
    def test_reordered_rows_and_marker(self):
        body = TEXT + "\n<!-- harness-tab:example -->\n"
        self.assertEqual(check["verify"](body, PIN, {SHA}), 2)

    def test_dropped_duplicated_or_substituted_row(self):
        for changed in ("", "`two`|P|boot|unit|A|", "`extra`|P|boot|unit|A|"):
            with self.subTest(changed=changed), self.assertRaises(ValueError):
                check["verify"](TEXT.replace("`one`|product|boot|unit|A|", changed), PIN, {SHA})

    def test_unreviewed_or_unresolved(self):
        for key in ("", " ", "Builder 3", "B", "A|other"):
            with self.subTest(key=key), self.assertRaises(ValueError):
                check["verify"](TEXT.replace("|A|", f"|{key}|"), PIN, {SHA})

    def test_replay_map_growth(self):
        data = {"version": 1, "unit": {"one": "renamed"}, "retain": ["two"]}
        self.assertEqual(check["verify"](TEXT, PIN, {SHA}, check["map_names"](data)), 2)
        data["helper"] = {"other": "different"}
        with self.assertRaisesRegex(ValueError, "missing replay names: other"):
            check["verify"](TEXT, PIN, {SHA}, check["map_names"](data))

    def test_wrong_branch(self):
        with self.assertRaises(ValueError):
            check["verify"](TEXT, PIN, {"2" * 40})

    def test_ambiguous_input(self):
        for body in ("", TEXT + TEXT, f"Proof A = {SHA}\n" + TEXT):
            with self.assertRaises(ValueError):
                check["verify"](body, PIN, {SHA})


if __name__ == "__main__":
    unittest.main()
