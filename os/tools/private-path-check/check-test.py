#!/usr/bin/env python3
"""Offline tests of check.py."""
import importlib.util
import pathlib
import unittest
import subprocess
import tempfile

SPEC = importlib.util.spec_from_file_location("check", pathlib.Path(__file__).with_name("check.py"))
C = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(C)

SOCK = "/run/lampos-body/gaze.sock"
FILE = "/run/lampos-voice/room.json"


def listed(*rows):
    return C.parse("# a comment\n" + "".join(f"{p}\t{k}\t{w}\n" for p, k, w in rows))


class Check(unittest.TestCase):
    def test_product_socket_count_follows_each_drop(self):
        with tempfile.TemporaryDirectory() as repo:
            units = pathlib.Path(repo) / "os/deploy/product"
            units.mkdir(parents=True)
            subprocess.run(["git", "init", "-q", repo], check=True)
            service = units / "test.service"
            service.write_text(f"# {SOCK} and {SOCK}\nExecStart=test --path=/run/test.sock\n")
            (units / "test.socket").write_text("ListenStream=/run/activation.sock\n")
            subprocess.run(["git", "-C", repo, "add", "os"], check=True)
            tree = subprocess.check_output(["git", "-C", repo, "write-tree"], text=True).strip()
            before = C.product_sockets(repo, tree)
            self.assertEqual(before, {SOCK, "/run/test.sock"})
            service.write_text(f"# {SOCK}\n")
            after = C.product_sockets(repo)
            self.assertEqual(after, {SOCK})
            self.assertFalse(C.socket_problems(before, before))
            self.assertFalse(C.socket_problems(after, before))
            self.assertIn("/run/test.sock", C.socket_problems(before, after)[0])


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

    def test_a_new_keep_or_own_entry_needs_a_listed_ruling_for_that_path(self):
        base = listed((SOCK, "move", "body"))
        ruled = C.rulings("# comment\nc7643304063\t" + FILE + "\tkeep\tkept until the ring\n")
        head = listed((SOCK, "move", "body"), (FILE, "keep", "the file a message points to (ruled c7643304063)"))
        self.assertEqual(C.problems({SOCK: {"a.rs"}, FILE: {"b.rs"}}, head, base, ruled), [])
        cases = (
            ("keep", "the file (ruled c7643304063)", set()),                       # cited, but not on the list
            ("own", "the file (ruled c7643304063)", ruled),                         # listed for keep, not own
            ("keep", "no ruling cited", ruled),                                     # listed, but not cited
            ("keep", "the file (ruled c1234567)", ruled),                           # another comment
            ("move", "the file (ruled c7643304063)", ruled),                        # never a new move
        )
        for kind, why, rules in cases:
            head = listed((SOCK, "move", "body"), (FILE, kind, why))
            found = C.problems({SOCK: {"a.rs"}, FILE: {"b.rs"}}, head, base, rules)
            self.assertTrue(any("new entry" in line for line in found), (kind, why, rules))
        other = C.rulings("c7643304063\t/run/lampos-other/x\tkeep\tanother path\n")
        head = listed((SOCK, "move", "body"), (FILE, "keep", "the file (ruled c7643304063)"))
        self.assertTrue(any("new entry" in line for line in C.problems({SOCK: {"a.rs"}, FILE: {"b.rs"}}, head, base, other)))

    def test_a_bad_ruling_line_is_an_error(self):
        for line in ("7643304063\t/run/lampos-x\tkeep\tno c", "c7643304063\t/run/lampos-x\tmove\tnot keep or own",
                     "c7643304063\t/run/lampos-x\tkeep"):
            with self.assertRaises(ValueError):
                C.rulings(line + "\n")

    def test_an_entry_may_become_moved_and_nothing_else(self):
        base = listed((SOCK, "move", "body"))
        self.assertEqual(C.problems({}, listed((SOCK, "moved", "body")), base), [])
        why = C.problems({SOCK: {"a.rs"}}, listed((SOCK, "keep", "a reason")), base)
        self.assertTrue(any("may only become moved" in line for line in why))

    def test_a_move_becomes_keep_only_with_a_listed_ruling_for_that_path(self):
        base = listed((SOCK, "move", "body"))
        ruled = C.rulings("c7688637392\t" + SOCK + "\tkeep\ta service with a caller check\n")
        kept = listed((SOCK, "keep", "a service with a caller check (ruled c7688637392)"))
        self.assertEqual(C.problems({SOCK: {"a.rs"}}, kept, base, ruled), [])
        cases = (
            (listed((SOCK, "keep", "a service (ruled c7688637392)")), set()),          # cited, not on the list
            (listed((SOCK, "keep", "a service, no ruling cited")), ruled),              # listed, not cited
            (listed((SOCK, "keep", "a service (ruled c1234567)")), ruled),              # another comment
            (listed((SOCK, "own", "a service (ruled c7688637392)")), ruled),            # listed for keep, not own
            (listed((SOCK, "own", "a service (ruled c7688637392)")),                    # a move never becomes own
             C.rulings("c7688637392\t" + SOCK + "\town\ta service\n")),
        )
        for head, rules in cases:
            why = C.problems({SOCK: {"a.rs"}}, head, base, rules)
            self.assertTrue(any("may only become moved" in line for line in why), (head, rules))
        # Only a move may turn: an own entry never becomes keep, ruling or not.
        owned = listed((FILE, "own", "one program's own"))
        ruled_file = C.rulings("c7688637392\t" + FILE + "\tkeep\tkept\n")
        why = C.problems({FILE: {"b.rs"}}, listed((FILE, "keep", "kept (ruled c7688637392)")), owned, ruled_file)
        self.assertTrue(any("may only become moved" in line for line in why))

    def test_a_bad_line_is_an_error(self):
        for text in (f"{SOCK}\tmaybe\tx\n", f"{SOCK}\tmove\n", f"{SOCK}\tmove\tbody\n{SOCK}\tkeep\tx\n"):
            with self.assertRaises(ValueError):
                C.parse(text)

    def test_the_number(self):
        entries = listed((SOCK, "moved", "body"), ("/run/lampos-a/b.sock", "move", "x"), (FILE, "keep", "why"))
        self.assertEqual(C.number(entries), "moved 1 of 2 (50%); keep 1; own 0")

    def test_tests_are_not_scanned(self):
        for name in ("os/crates/eyes/tests/it.rs", "os/crates/eyes/src/tests.rs", "os/crates/x/benches/b.rs"):
            self.assertTrue(C.skipped(name), name)
        self.assertFalse(C.skipped("os/crates/eyes/src/main.rs"))


class Brain(unittest.TestCase):
    TEXT = ("# a comment\n"
            "e\tstatus\tout\ttasks/status\tbus\ta.rs:TOPIC = \"tasks/status\" && a.rs:bus.publisher_declared(TOPIC\n"
            "e\tturn\tin\tHTTP\tnot\tb.py:def chat( && b.py:/v1/chat\n"
            "f\tkey\tin\tkey file (ruled c1234567)\tout\ta.rs:KEY\n")
    FILES = {"a.rs": 'TOPIC = "tasks/status"; KEY\nbus.publisher_declared(TOPIC', "b.py": "def chat(): '/v1/chat'"}

    def test_anchors_present_pass_and_count(self):
        rows = C.brain_rows(self.TEXT)
        self.assertEqual(C.brain_problems(rows, lambda f: self.FILES.get(f)), [])
        self.assertEqual(C.brain_number(rows), [
            "brain over bus topics: bus 1/2 (50%); 3 rows, 1 out (ruled out of the count)",
            "  e: 1/2 (50%)",
            "  f: 0/0"])

    def test_a_stale_anchor_or_missing_file_fails(self):
        rows = C.brain_rows(self.TEXT)
        why = C.brain_problems(rows, lambda f: {"a.rs": "KEY"}.get(f))
        self.assertTrue(any("no longer in a.rs" in line for line in why))
        self.assertTrue(any("b.py not found" in line for line in why))

    def test_a_bus_row_must_name_its_topic(self):
        rows = C.brain_rows("e\tstatus\tout\ttasks/status\tbus\ta.rs:KEY && a.rs:publisher_declared\n")
        why = C.brain_problems(rows, lambda f: self.FILES.get(f))
        self.assertTrue(any("on a code line" in line for line in why))

    def test_a_topic_only_in_a_comment_does_not_count(self):
        rows = C.brain_rows("e\tp\tout\ttasks/status\tbus\ta.rs:\"tasks/status\" && a.rs:publisher_declared\n")
        files = {"a.rs": '// one day \"tasks/status\"\npublisher_declared'}
        why = C.brain_problems(rows, files.get)
        self.assertTrue(any("on a code line" in line for line in why))

    def test_a_partial_trailing_comment_or_test_topic_does_not_count(self):
        pub = "publisher_declared"
        for source in ('goes on "tasks/turn"', 'x(); // "turn"', '#[cfg(test)]\nmod tests {\n"turn"', '/* "turn"'):
            rows = C.brain_rows(f"e\tp\tout\tturn\tbus\ta.rs:{source.splitlines()[-1]} && a.rs:{pub}\n")
            files = {"a.rs": source + "\n" + pub}
            why = C.brain_problems(rows, files.get)
            self.assertTrue(any("on a code line" in line for line in why), source)

    def test_a_url_or_a_test_helper_before_the_topic_is_fine(self):
        self.assertTrue(C.code_line('let u = "http://x"; bus.pub("a/b");', 'bus.pub("a/b")', '"a/b"'))
        self.assertTrue(C.code_line('#[cfg(test)]\nfn h() {}\nbus.pub("a/b");', 'bus.pub("a/b")', '"a/b"'))
        self.assertFalse(C.code_line('#[cfg(test)]\nmod tests {\nbus.pub("a/b");', 'bus.pub("a/b")', '"a/b"'))

    def test_a_test_mod_with_attributes_or_visibility_is_cut(self):
        for head in ('#[cfg(test)]\n#[allow(dead_code)]\nmod tests {', '#[cfg(test)]\npub(crate) mod t {'):
            self.assertFalse(C.code_line(head + '\nbus.pub("a/b");', 'bus.pub("a/b")', '"a/b"'), head)

    def test_a_comment_publisher_does_not_count(self):
        rows = C.brain_rows("e\tp\tout\ttasks/status\tbus\ta.rs:\"tasks/status\" && a.rs:publisher_declared\n")
        why = C.brain_problems(rows, {"a.rs": '"tasks/status"\n// publisher_declared'}.get)
        self.assertTrue(any("publisher" in line for line in why))

    def test_a_bus_row_needs_a_publisher_anchor(self):
        rows = C.brain_rows("e\tp\tout\ttasks/status\tbus\ta.rs:TOPIC\n")
        why = C.brain_problems(rows, lambda f: self.FILES.get(f))
        self.assertTrue(any("publisher" in line for line in why))

    def test_a_duplicate_row_fails(self):
        rows = C.brain_rows("e\tp\tin\tHTTP\tnot\ta.rs:KEY\ne\tp\tin\tHTTP2\tnot\ta.rs:KEY\n")
        why = C.brain_problems(rows, lambda f: self.FILES.get(f))
        self.assertTrue(any("second row" in line for line in why))

    def test_an_out_row_needs_a_ruling(self):
        rows = C.brain_rows("e\tkey\tin\tkey file\tout\ta.rs:KEY\n")
        why = C.brain_problems(rows, lambda f: self.FILES.get(f))
        self.assertTrue(any("ruled c<comment id>" in line for line in why))

    def test_a_bad_brain_line_is_an_error(self):
        for line in ("e\tp\tin\tt\tmaybe\ta.rs:x", "e\tp\tin\tt\tbus\ta.rs:x\textra",
                     "e\tp\tin\tt\tbus\tno-colon", "e\tp\tin\tt\tbus",
                     "e\tp\tin\t\tbus\ta.rs:x", "e\tp\tsideways\tt\tbus\ta.rs:x"):
            with self.assertRaises(ValueError):
                C.brain_rows(line + "\n")

    def test_the_list_is_well_formed(self):
        rows = C.brain_rows(C.BRAIN.read_text(encoding="utf-8"))
        self.assertEqual(len(rows), 84)
        states = [r["state"] for r in rows]
        self.assertEqual((states.count("bus"), states.count("not"), states.count("out")), (13, 66, 5))


if __name__ == "__main__":
    unittest.main()
