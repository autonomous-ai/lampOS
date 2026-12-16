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


class Brain(unittest.TestCase):
    RULED = {"c1234567"}
    GOOD = ("impl Status {\n    pub const TOPIC: &str = \"tasks/status\";\n}\n"
            "fn go() { bus.publisher_declared(Status::TOPIC, 1); }\nKEY")
    TEXT = ("# a comment\n"
            "e\tstatus\tout\ttasks/status\tbus\ta.rs:pub const TOPIC: &str = \"tasks/status\" && "
            "a.rs:bus.publisher_declared(Status::TOPIC\n"
            "e\tturn\tin\tHTTP\tnot\tb.py:def chat( && b.py:/v1/chat\n"
            "f\tkey\tin\tkey file (ruled c1234567)\tout\ta.rs:KEY\n")
    FILES = {"a.rs": GOOD, "b.py": "def chat(): '/v1/chat'"}

    def why(self, text, files=None):
        return C.brain_problems(C.brain_rows(text), (files or self.FILES).get, self.RULED)

    def bus(self, topic_file, publisher_file=None):
        """Problems of one bus row whose topic anchor is in topic_file and whose publisher is in publisher_file."""
        row = ("e\tp\tout\ttasks/status\tbus\ta.rs:\"tasks/status\" && b.rs:publisher_declared\n")
        return self.why(row, {"a.rs": topic_file, "b.rs": publisher_file or self.GOOD})

    def test_anchors_present_pass_and_count(self):
        rows = C.brain_rows(self.TEXT)
        self.assertEqual(self.why(self.TEXT), [])
        self.assertEqual(C.brain_number(rows), [
            "brain over bus topics: bus 1/2 (50%); 3 rows, 1 out (ruled out of the count)",
            "  e: 1/2 (50%)",
            "  f: 0/0"])

    def test_a_stale_anchor_or_missing_file_fails(self):
        why = self.why(self.TEXT, {"a.rs": "KEY"})
        self.assertTrue(any("no longer in a.rs" in line for line in why))
        self.assertTrue(any("b.py not found" in line for line in why))

    def test_a_bus_row_must_name_its_topic(self):
        self.assertTrue(any("on a code line" in l for l in self.bus("KEY")))

    def test_a_topic_in_a_comment_or_test_mod_does_not_count(self):
        # each source carries a full const line, so only the comment or test-mod cut can refuse it
        const = 'pub const TOPIC: &str = "tasks/status";'
        for source in (f'impl Status {{\n// {const}\n}}', f'impl Status {{\nx(); // {const}\n}}',
                       f'impl Status {{\n/* {const} */\n}}', f'impl Status {{\n/* first\n   {const} */\n}}',
                       f'#[cfg(test)]\nmod tests {{\nimpl Status {{\n{const}\n}}\n}}',
                       f'#[cfg(test)]\n#[allow(dead_code)]\npub(crate) mod t {{\nimpl Status {{\n{const}\n}}\n}}'):
            self.assertTrue(any("on a code line" in l for l in self.bus(source)), source)

    def test_a_url_or_a_test_helper_before_the_topic_is_fine(self):
        for source in ('impl S {\nlet u = "http://x"; const TOPIC: &str = "tasks/status";\n}',
                       '#[cfg(test)]\nfn h() {}\nimpl S {\nconst TOPIC: &str = "tasks/status";\n}'):
            self.assertFalse(any("on a code line" in l for l in self.bus(source)), source)

    def test_a_partial_topic_does_not_count(self):
        source = ('impl Status {\npub const TOPIC: &str = "tasks/turn";\n}\n'
                  'fn go() { bus.publisher_declared(Status::TOPIC); }')
        for transport in ("turn", "tasks/tur"):
            row = f"e\tp\tout\t{transport}\tbus\ta.rs:{transport} && a.rs:publisher_declared\n"
            self.assertTrue(any("on a code line" in l for l in self.why(row, {"a.rs": source})), transport)

    def test_the_topic_must_be_the_types_own_topic_constant(self):
        for source in ('impl Status {\nfn note() { let shown = "tasks/status"; }\n}',
                       'impl Status {\npub const TOPIC: &str = "d";\npub const NEXT: &str = "tasks/status";\n}',
                       'impl Status {\npub const TOPIC: &str = "d";\n#[cfg(test)]\nfn t() { "tasks/status"; }\n}',
                       '#[cfg(all(test, feature = "x"))]\nmod t {\nimpl Status {\n'
                       'pub const TOPIC: &str = "tasks/status";\n}\n}'):
            self.assertTrue(any("on a code line" in l for l in self.bus(source)), source)
        # a test file's own impl does not count
        row = "e\tp\tout\ttasks/status\tbus\tx/tests.rs:\"tasks/status\" && b.rs:publisher_declared\n"
        self.assertTrue(any("on a code line" in l for l in self.why(row, {"x/tests.rs": self.GOOD, "b.rs": self.GOOD})))

    def test_a_brace_in_a_literal_does_not_keep_an_impl_open(self):
        for body in ('log("{");', 'format!("{{");', "let c = '{';"):
            source = f'impl Status {{\nfn f() {{ {body} }}\n}}\npub const TOPIC: &str = "tasks/status";'
            self.assertTrue(any("not in an impl" in l for l in self.bus(source)), source)

    def test_a_test_mod_cut_ends_at_the_mod(self):
        for before in ('#[cfg(test)]\nmod t {\nfn x() { "}"; }\n}\n', '#[cfg(test)]\nmod tests;\n',
                       'impl Other {\nfn f() { "tasks/status"; }\n}\n'):
            self.assertEqual(self.bus(before + self.GOOD), [], before)
        # a not(test) mod is real code
        self.assertEqual(self.bus('#[cfg(all(feature = "x", not(test)))]\nmod m {\n' + self.GOOD + '\n}\n'), [])

    def test_a_bus_row_needs_a_publisher_anchor(self):
        rows = "e\tp\tout\ttasks/status\tbus\ta.rs:\"tasks/status\"\n"
        self.assertTrue(any("publisher" in l for l in self.why(rows, {"a.rs": self.GOOD})))

    def test_a_publisher_must_be_code_and_of_the_rows_own_topic(self):
        self.assertEqual(self.bus(self.GOOD), [])
        # a publisher in a comment, and one for another type's topic
        self.assertTrue(any("Status::TOPIC" in l for l in self.bus(self.GOOD, "// bus.publisher_declared(Status::TOPIC")))
        self.assertTrue(any("Status::TOPIC" in l for l in self.bus(self.GOOD, "/* bus.publisher_declared(Status::TOPIC) */")))
        self.assertTrue(any("Status::TOPIC" in l
                            for l in self.bus(self.GOOD, "/* one\n bus.publisher_declared(Status::TOPIC) */")))
        self.assertTrue(any("Status::TOPIC" in l for l in self.bus(self.GOOD, "bus.publisher_declared(Other::TOPIC")))
        self.assertTrue(any("Status::TOPIC" in l for l in self.bus(
            self.GOOD, "bus.publisher_declared(Other::TOPIC, 1);\nbus.subscribe(Status::TOPIC);")))
        self.assertEqual(self.bus(self.GOOD, "bus.publisher_declared(lamp_msgs::Status::TOPIC, 1)"), [])
        self.assertTrue(any("Status::TOPIC" in l
                            for l in self.bus(self.GOOD, "bus.publisher_declared(Status::TOPIC_X")))
        self.assertTrue(any("not in an impl" in l for l in self.bus('const TOPIC: &str = "tasks/status";')))
        # the type on the line after the call still counts
        self.assertEqual(self.bus(self.GOOD, "bus.publisher_declared(\n    Status::TOPIC,\n"), [])

    def test_the_owner_is_the_open_impl_holding_the_topic(self):
        for source, owner in (('impl A {}\nimpl B for Bar<Vec<u8>> {\nconst T: &str = "x";\n}', "Bar"),
                              ('impl A {}\nimpl C\n{\nconst T: &str = "x";\n}', "C"),
                              ('impl<T: Foo> X<T> where T: Y {\nconst T: &str = "x";\n}', "X"),
                              ('impl A {}\nfn f() { let x = "x"; }', None),
                              ('impl A {\nfn f() -> impl Iterator<Item = u8> { "x" }\n}', "A"),
                              ('impl A {\nfn g(a: impl Into<String>) { "x" }\n}', "A"),
                              ('impl dyn Tr {\nconst T: &str = "x";\n}', "Tr"),
                              ('impl<F: Fn() -> u8> Z<F> {\nconst T: &str = "x";\n}', "Z"),
                              ('impl Tr for (A, B) {\nconst T: &str = "x";\n}', None)):
            line = next(n for n, text in enumerate(source.splitlines()) if '"x"' in text)
            self.assertEqual(C.owner_type(source, line), owner, source)
        source = 'impl A {}\nimpl S { const T: &str = "x"; }'
        self.assertEqual(C.owner_type(source, 1, source.splitlines()[1].index('"x"')), "S")

    def test_a_duplicate_row_fails(self):
        why = self.why("e\tp\tin\tHTTP\tnot\ta.rs:KEY\ne\tp\tin\tHTTP2\tnot\ta.rs:KEY\n")
        self.assertTrue(any("second row" in line for line in why))

    def test_an_out_row_needs_a_listed_ruling(self):
        for transport in ("key file", "key file (ruled c7654321)"):
            why = self.why(f"e\tkey\tin\t{transport}\tout\ta.rs:KEY\n")
            self.assertTrue(any("brain-rulings.tsv" in line for line in why), transport)

    def test_a_bad_brain_line_is_an_error(self):
        for line in ("e\tp\tin\tt\tmaybe\ta.rs:x", "e\tp\tin\tt\tbus\ta.rs:x\textra",
                     "e\tp\tin\tt\tbus\tno-colon", "e\tp\tin\tt\tbus",
                     "e\tp\tin\t\tbus\ta.rs:x", "e\tp\tsideways\tt\tbus\ta.rs:x"):
            with self.assertRaises(ValueError):
                C.brain_rows(line + "\n")

    def test_the_list_is_well_formed(self):
        rows = C.brain_rows(C.BRAIN.read_text(encoding="utf-8"))
        self.assertEqual(len(rows), 88)
        states = [r["state"] for r in rows]
        self.assertEqual((states.count("bus"), states.count("not"), states.count("out")), (13, 70, 5))
        self.assertEqual(C.brain_rulings(), {"c7726772248", "c7728352461", "c7728591337"})


if __name__ == "__main__":
    unittest.main()
