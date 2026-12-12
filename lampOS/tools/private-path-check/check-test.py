#!/usr/bin/env python3
"""Offline tests of check.py: no repository, its scan given as data."""
import importlib.util
import pathlib
import unittest

SPEC = importlib.util.spec_from_file_location("check", pathlib.Path(__file__).with_name("check.py"))
C = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(C)

SOCK = "/run/lampos-body/gaze.sock"
FILE = "/run/lampos-voice/room.json"


def listed(*rows):
    return C.parse("# a comment\n" + "".join(f"{p}\t{k}\t{w}\n" for p, k, w in rows))


class Check(unittest.TestCase):
    def test_every_named_path_listed_passes(self):
        entries = listed((SOCK, "move", "body"), (FILE, "own", "one program's own"))
        self.assertEqual(C.problems({SOCK: {"a.rs"}, FILE: {"b.rs"}}, entries), [])

    def test_a_new_path_fails(self):
        why = C.problems({SOCK: {"a.rs"}, "/run/lampos-new/x.sock": {"n.rs"}}, listed((SOCK, "move", "body")))
        self.assertTrue(any("/run/lampos-new/x.sock" in line and "not on the list" in line for line in why))

    def test_a_listed_path_gone_must_be_marked_moved(self):
        why = C.problems({}, listed((SOCK, "move", "body")))
        self.assertTrue(any("mark it moved" in line for line in why))
        self.assertEqual(C.problems({}, listed((SOCK, "moved", "body"))), [])

    def test_a_moved_path_named_again_fails(self):
        why = C.problems({SOCK: {"a.rs"}}, listed((SOCK, "moved", "body")))
        self.assertTrue(any("named again" in line for line in why))

    def test_the_list_may_only_shrink(self):
        base = listed((SOCK, "move", "body"))
        head = listed((SOCK, "move", "body"), (FILE, "own", "one program's own"))
        why = C.problems({SOCK: {"a.rs"}, FILE: {"b.rs"}}, head, base)
        self.assertTrue(any("new entry" in line for line in why))

    def test_a_new_keep_or_own_entry_needs_the_pms_ruling(self):
        base = listed((SOCK, "move", "body"))
        ruled = listed((SOCK, "move", "body"), (FILE, "keep", "the file a message points to (ruled c7643304063)"))
        self.assertEqual(C.problems({SOCK: {"a.rs"}, FILE: {"b.rs"}}, ruled, base), [])
        for kind, why in (("keep", "no ruling"), ("move", "ruled c7643304063"), ("own", "ruled c12")):
            head = listed((SOCK, "move", "body"), (FILE, kind, why))
            found = C.problems({SOCK: {"a.rs"}, FILE: {"b.rs"}}, head, base)
            self.assertTrue(any("new entry" in line for line in found), (kind, why))

    def test_an_entry_may_become_moved_and_nothing_else(self):
        base = listed((SOCK, "move", "body"))
        self.assertEqual(C.problems({}, listed((SOCK, "moved", "body")), base), [])
        why = C.problems({SOCK: {"a.rs"}}, listed((SOCK, "keep", "a reason")), base)
        self.assertTrue(any("may only become moved" in line for line in why))

    def test_a_bad_line_is_an_error(self):
        for text in (f"{SOCK}\tmaybe\tx\n", f"{SOCK}\tmove\n", f"{SOCK}\tmove\tbody\n{SOCK}\tkeep\tx\n"):
            with self.assertRaises(ValueError):
                C.parse(text)

    def test_the_number(self):
        entries = listed((SOCK, "moved", "body"), ("/run/lampos-a/b.sock", "move", "x"), (FILE, "keep", "why"))
        self.assertEqual(C.number(entries), "moved 1 of 2 (50%); keep 1; own 0")

    def test_tests_are_not_scanned(self):
        for name in ("lampOS/crates/eyes/tests/it.rs", "lampOS/crates/eyes/src/tests.rs", "lampOS/crates/x/benches/b.rs"):
            self.assertTrue(C.skipped(name), name)
        self.assertFalse(C.skipped("lampOS/crates/eyes/src/main.rs"))


if __name__ == "__main__":
    unittest.main()
