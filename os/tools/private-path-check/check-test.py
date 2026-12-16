#!/usr/bin/env python3
"""Offline tests of check.py."""
import importlib.util
import pathlib
import re
import unittest
import subprocess
import tempfile

SPEC = importlib.util.spec_from_file_location("check", pathlib.Path(__file__).with_name("check.py"))
C = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(C)

SOCK = "/run/pai-body/gaze.sock"
FILE = "/run/pai-voice/room.json"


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


    def test_explicit_app_socket_counts_once_and_another_endpoint_fails(self):
        with tempfile.TemporaryDirectory() as repo:
            subprocess.run(["git", "init", "-q", repo], check=True)
            service = pathlib.Path(repo) / "os/deploy/product/app.service"
            control = pathlib.Path(repo) / "os/crates/control/src/app_socket.rs"
            for path in (service, control):
                path.parent.mkdir(parents=True)
            service.write_text("BindReadOnlyPaths=/run/lampos-apps\n")
            control.write_text('pub const SOCKET: &str = "/run/lampos-apps/apps.sock";\n')
            subprocess.run(["git", "-C", repo, "add", "os"], check=True)
            tree = subprocess.check_output(["git", "-C", repo, "write-tree"], text=True).strip()
            before = C.product_sockets(repo, tree)
            self.assertEqual(before, {"/run/lampos-apps/apps.sock"})
            control.write_text('pub const SOCKET: &str = "/run/pai-apps/apps.sock";\n')
            service.write_text("Environment=PAI_APP_SOCKET=/run/pai-apps/apps.sock\n")
            after = C.product_sockets(repo)
            self.assertEqual(after, {"/run/pai-apps/apps.sock"})
            self.assertFalse(C.socket_problems(after, before))
            service.write_text("Environment=OTHER=/run/extra.sock\n")
            self.assertIn("/run/extra.sock", C.socket_problems(C.product_sockets(repo), before)[0])

    def test_every_named_path_listed_passes(self):
        entries = listed((SOCK, "move", "body"), (FILE, "own", "one program's own"))
        self.assertEqual(C.problems({SOCK: {"a.rs"}, FILE: {"b.rs"}}, entries), [])

    def test_a_new_path_fails(self):
        why = C.problems({SOCK: {"a.rs"}, "/run/pai-new/x.sock": {"n.rs"}}, listed((SOCK, "move", "body")))
        self.assertTrue(any("/run/pai-new/x.sock" in line and "not on the list" in line for line in why))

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
        other = C.rulings("c7643304063\t/run/pai-other/x\tkeep\tanother path\n")
        head = listed((SOCK, "move", "body"), (FILE, "keep", "the file (ruled c7643304063)"))
        self.assertTrue(any("new entry" in line for line in C.problems({SOCK: {"a.rs"}, FILE: {"b.rs"}}, head, base, other)))

    def test_a_bad_ruling_line_is_an_error(self):
        for line in ("7643304063\t/run/pai-x\tkeep\tno c", "c7643304063\t/run/pai-x\tmove\tnot keep or own",
                     "c7643304063\t/run/pai-x\tkeep"):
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
        entries = listed((SOCK, "moved", "body"), ("/run/pai-a/b.sock", "move", "x"), (FILE, "keep", "why"))
        self.assertEqual(C.number(entries), "moved 1 of 2 (50%); keep 1; own 0")

    def test_either_spelling_is_the_one_entry(self):
        # The installed names' rename (#10966): /run/lampos-x and /run/pai-x are one path, counted once.
        old = SOCK.replace("/run/pai-", "/run/lampos-")
        self.assertEqual(C.canonical(old), SOCK)
        self.assertEqual(C.canonical(SOCK), SOCK)
        self.assertEqual(C.canonical("/run/other/x.sock"), "/run/other/x.sock")
        entries = listed((old, "move", "body"))
        self.assertEqual(list(entries), [SOCK])
        self.assertEqual(C.problems({SOCK: {"a.rs"}}, entries), [])
        # A base list in the old spelling is the same list: nothing is new, and a kind still may not change.
        self.assertEqual(C.problems({SOCK: {"a.rs"}}, listed((SOCK, "move", "body")), listed((old, "move", "body"))), [])
        why = C.problems({SOCK: {"a.rs"}}, listed((SOCK, "own", "x")), listed((old, "move", "body")))
        self.assertTrue(any("move -> own" in line for line in why))
        # Listing both spellings is listing one path twice.
        with self.assertRaises(ValueError):
            C.parse(f"{old}\tmove\tbody\n{SOCK}\tmove\tbody\n")
        # A moved path may not come back under the other spelling.
        why = C.problems({C.canonical(old): {"a.rs"}}, listed((SOCK, "moved", "body")))
        self.assertTrue(any("named again" in line for line in why))
        # A ruling written in the old spelling still covers the path.
        self.assertIn(("c7643304063", SOCK, "keep"), C.rulings(f"c7643304063\t{old}\tkeep\twhy\n"))

    def test_both_spellings_are_read_from_the_code_and_nothing_else(self):
        text = "a /run/lampos-bus/mute b /run/pai-bus/mute, /run/pairing/x.sock /run/painter /run/pai /run/lampos-voice/."
        hits = [C.canonical(re.sub(r"[./-]+$", "", hit.group(0))) for hit in C.PATH.finditer(text)]
        self.assertEqual(hits, ["/run/pai-bus/mute", "/run/pai-bus/mute", "/run/pai", "/run/pai-voice"])
        with tempfile.TemporaryDirectory() as repo:
            subprocess.run(["git", "init", "-q", repo], check=True)
            source = pathlib.Path(repo) / "os/crates/x/src"
            source.mkdir(parents=True)
            (source / "old.rs").write_text('const A: &str = "/run/lampos-x/a.sock";\n')
            (source / "new.rs").write_text('const A: &str = "/run/pai-x/a.sock"; // not /run/pairing/a.sock\n')
            subprocess.run(["git", "-C", repo, "add", "os"], check=True)
            self.assertEqual(C.named(repo), {"/run/pai-x/a.sock": {"os/crates/x/src/old.rs", "os/crates/x/src/new.rs"}})

    def test_tests_are_not_scanned(self):
        for name in ("os/crates/eyes/tests/it.rs", "os/crates/eyes/src/tests.rs", "os/crates/x/benches/b.rs"):
            self.assertTrue(C.skipped(name), name)
        self.assertFalse(C.skipped("os/crates/eyes/src/main.rs"))


if __name__ == "__main__":
    unittest.main()
