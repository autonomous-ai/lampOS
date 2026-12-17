"""Tests for agent-script-history.py's probe and fold."""
from pathlib import Path
import runpy
import unittest
from tempfile import TemporaryDirectory

tool = runpy.run_path(str(Path(__file__).with_name("agent-script-history.py")))
fold, probe, valid = tool["fold"], tool["probe"], tool["valid"]
A, B, C = "a" * 64, "b" * 64, "c" * 64


def rec(commit, rows, ok=True):
    return {"commit": commit, "ok": ok, "rows": rows}


class Fold(unittest.TestCase):
    def test_existing_lines_keep_their_profile_and_new_digests_are_added(self):
        lines, problems = fold({("agent-ns", A): "111"},
                               [rec("old", [["agent-ns", B, "110"]]),
                                rec("cur", [["agent-ns", A, "111"], ["agent-ns", A, "011"]])], "cur")
        self.assertEqual(lines, [f"agent-ns {A} 111", f"agent-ns {B} 110"])
        self.assertEqual(problems, [])

    def test_one_path_without_tasks_never_counts(self):
        self.assertFalse(valid("001"))
        self.assertFalse(valid("generic101"))
        self.assertTrue(valid("fixed"))
        lines, _ = fold({}, [rec("cur", [["openclaw", A, "001"]])], "cur")
        self.assertEqual(lines, [])

    def test_shared_digest_takes_the_first_profile_only_when_the_new_text_agrees(self):
        old = rec("old", [["hermes", A, "011"], ["hermes", A, "111"]])
        same = rec("cur", [["hermes", B, "011"], ["hermes", B, "111"]])
        lines, problems = fold({}, [old, same], "cur")
        self.assertIn(f"hermes {A} 011", lines)
        self.assertEqual(problems, [])
        differ = rec("cur", [["hermes", B, "011"], ["hermes", C, "111"]])
        lines, problems = fold({}, [old, differ], "cur")
        self.assertNotIn(f"hermes {A} 011", lines)
        self.assertEqual(problems, [f"AMBIGUOUS hermes {A} 011 111"])

    def test_openclaw_namespace_unsure_of_one_path_takes_it_from_its_wrapper(self):
        old = rec("old", [["openclaw-ns", A, "010"], ["openclaw-ns", A, "011"],
                          ["openclaw-ns", C, "010"], ["openclaw-ns", C, "111"]])
        D, E = "d" * 64, "e" * 64
        differ = rec("cur", [["openclaw-ns", B, "010"], ["openclaw-ns", D, "011"],
                             ["openclaw-ns", E, "111"]])
        lines, problems = fold({}, [old, differ], "cur")
        self.assertIn(f"openclaw-ns {A} 01w", lines)
        # Tasks differ too, so the wrapper cannot settle it: still refused.
        self.assertEqual(problems, [f"AMBIGUOUS openclaw-ns {C} 010 111"])
        # Any other script stays ambiguous.
        hermes = rec("old", [["hermes", A, "010"], ["hermes", A, "011"]])
        cur = rec("cur", [["hermes", B, "010"], ["hermes", C, "011"]])
        self.assertEqual(fold({}, [hermes, cur], "cur")[1], [f"AMBIGUOUS hermes {A} 010 011"])

    def test_failed_commits_and_lost_lines_are_reported(self):
        _, problems = fold({("codex", C): "fixed"}, [rec("x", [], ok=False), rec("cur", [])], "cur")
        self.assertEqual(problems, ["FAILED x", f"NOT-REGENERATED codex {C}"])


class Probe(unittest.TestCase):
    def test_calls_only_what_the_commit_has(self):
        with TemporaryDirectory() as tmp:
            src = Path(tmp)
            (src / "hermes_install.rs").write_text(
                "pub const WRAPPER_TEXT: &str = \"\";\npub fn ns_text(skills: bool) -> String {}\n")
            text = probe(src, "lamp_update")
        self.assertIn('put("hermes", "000", T::t(lamp_update::hermes_install::WRAPPER_TEXT));', text)
        self.assertIn('put("hermes-ns", "100", T::t(lamp_update::hermes_install::ns_text(true)));', text)
        self.assertNotIn("Shown", text)
        self.assertNotIn("openclaw", text)


if __name__ == "__main__":
    unittest.main()
