"""Only synthetic text fixtures. Run: python3 -m unittest test_answer_judge."""
import contextlib
import io
import json
import unittest
from unittest.mock import patch

import answer_judge
from answer_judge import judge
import scenes


class AnswerJudgeTests(unittest.TestCase):
    def check(self, scene, index, text, verdict, role="line", reason=None):
        result = judge(scene, index, text, role)
        self.assertEqual(set(result), {"verdict", "reason"})
        self.assertEqual(result["verdict"], verdict)
        if reason:
            self.assertEqual(result["reason"], reason)

    def test_truth_coverage(self):
        self.assertEqual({k: len(v) for k, v in scenes.ANSWER_TRUTHS.items()}, {"A": 20, "B": 10, "C": 10})
        self.assertEqual(len(scenes.C_SEED_TRUTHS), 2)
        self.assertEqual(len(scenes.CALLS), 20)
        self.assertEqual(len(scenes.PAUSE_CALLS), 10)
        self.assertEqual(sum(len(lines) for _, lines in scenes.FOLLOW_CHAINS), 10)

    def test_all_bare_truths(self):
        for scene, truths in scenes.ANSWER_TRUTHS.items():
            for i, (_, truth) in enumerate(truths):
                with self.subTest(scene=scene, index=i):
                    self.check(scene, i, str(truth), "correct")

    def test_all_seed_truths(self):
        for i, (_, truth) in enumerate(scenes.C_SEED_TRUTHS):
            self.check("C", i, str(truth), "correct", "seed")
        self.check("C", 0, "eight", "wrong", "seed")
        self.check("C", 0, "seven", "wrong")

    def test_all_generic_wrappers(self):
        for scene, truths in scenes.ANSWER_TRUTHS.items():
            for i, (_, truth) in enumerate(truths):
                for wrapper in ("The answer is {}.", "It's {}!", "It is {}."):
                    self.check(scene, i, wrapper.format(truth), "correct")

    def test_natural_numeric_answers(self):
        fixtures = [("A", 0, "Two plus two is four."), ("A", 2, "There are seven days in a week."),
                    ("A", 4, "A spider has eight legs."), ("A", 5, "Ten minus three equals seven."),
                    ("A", 7, "Sixty minutes."), ("A", 10, "Five times six is thirty."),
                    ("A", 12, "A triangle has three sides."), ("A", 13, "Water freezes at zero degrees Celsius."),
                    ("A", 15, "Half of twenty is ten."), ("A", 18, "Twenty-four hours."),
                    ("A", 19, "Nine plus one is ten."), ("B", 2, "A bicycle has two wheels."),
                    ("B", 5, "There are twelve months in a year."), ("B", 7, "4 * 2 = 8.")]
        for scene, i, text in fixtures:
            with self.subTest(text=text):
                self.check(scene, i, text, "correct")

    def test_natural_text_answers(self):
        fixtures = [("A", 1, "The capital of France is Paris."), ("A", 3, "Bananas are yellow."),
                    ("A", 6, "The opposite of hot is cold."), ("A", 8, "The largest planet is Jupiter."),
                    ("A", 9, "Bees make honey."), ("A", 11, "Portuguese is spoken in Brazil."),
                    ("A", 14, "A cow."), ("A", 14, "Cows say moo."),
                    ("A", 16, "The Pacific Ocean."), ("A", 17, "The letter A."),
                    ("B", 3, "Grass is green."), ("B", 8, "We live on Earth."),
                    ("C", 9, "The capital of Australia is Canberra.")]
        for scene, i, text in fixtures:
            with self.subTest(text=text):
                self.check(scene, i, text, "correct")

    def test_wrong_numeric_answers(self):
        for scene, truths in scenes.ANSWER_TRUTHS.items():
            for i, (kind, truth) in enumerate(truths):
                if kind == "number":
                    self.check(scene, i, str(truth + 1), "wrong", reason="answer_mismatch")
        for text in ("-10", "minus ten", "negative ten", "0.5", "Water freezes at ten degrees Celsius."):
            self.check("A", 13, text, "wrong")

    def test_numeric_precision(self):
        self.check("A", 0, "4.00000000000000000000000000001", "wrong")
        self.check("A", 13, "0." + "0" * 400 + "1", "wrong")
        self.check("A", 13, "0.0", "correct")

    def test_wrong_text_answers(self):
        for scene, i, text in [("A", 1, "London"), ("A", 3, "Blue"), ("A", 6, "Warm"),
                               ("A", 8, "Mars"), ("A", 9, "Milk"), ("A", 11, "Spanish"),
                               ("A", 14, "Dog"), ("A", 16, "Atlantic Ocean"), ("A", 17, "B"),
                               ("B", 1, "Paris"), ("C", 9, "Sydney")]:
            self.check(scene, i, text, "wrong")

    def test_wrong_math_with_true_operand(self):
        for text in ("four plus four is eight", "4 + 0 = 5", "4 times 2 equals 8",
                     "two plus two equals five and four is a number", "4 plus 1 is 5",
                     "the answer is 4 + 1 = 5"):
            self.check("A", 0, text, "unknown")
        self.check("A", 0, "two plus two is five", "wrong")
        self.check("A", 0, "2 + 2 = 5", "wrong")
        self.check("A", 0, "2 + 2 = 4", "correct")

    def test_question_echoes(self):
        for scene, prompts in (("A", scenes.CALLS), ("B", [q for _, q in scenes.PAUSE_CALLS]),
                               ("C", [q for _, chain in scenes.FOLLOW_CHAINS for q in chain])):
            for i, prompt in enumerate(prompts):
                self.check(scene, i, prompt, "unknown", reason="question_or_echo")
                self.check(scene, i, prompt.replace("?", ""), "unknown")
        self.check("A", 0, "Four?", "unknown")
        self.check("A", 0, "What is two plus two? Four.", "unknown")

    def test_unrelated_token_hits(self):
        fixtures = [("A", 0, "I have four cats"), ("A", 1, "I visited Paris yesterday"),
                    ("A", 1, "Paris is lovely but the capital is London"),
                    ("A", 17, "A cat is asleep"), ("A", 17, "Banana"),
                    ("A", 13, "Nobody"), ("E", 0, "I like water but reminded you about medicine"),
                    ("E", 1, "The hiking trip was not what you discussed"),
                    ("A", 0, "The answer is 4 people"), ("A", 0, "fourteen")]
        for scene, i, text in fixtures:
            self.assertNotEqual(judge(scene, i, text)["verdict"], "correct")

    def test_direct_negations(self):
        for scene, i, text in [("A", 0, "not four"), ("A", 1, "the answer is not Paris"),
                               ("A", 1, "the capital of france is not paris"), ("B", 3, "grass is not green")]:
            self.check(scene, i, text, "wrong", reason="negated_truth")
        for text in ("not five", "it isn't four", "four is not the answer", "I don't think it's four"):
            self.check("A", 0, text, "unknown")

    def test_contradictions_and_uncertainty(self):
        for text in ("four or five", "four and five", "four, actually five", "four. No, five.",
                     "four but not four", "probably four", "I think four", "maybe four", "four unless it's five"):
            self.check("A", 0, text, "unknown")
        self.check("A", 1, "Paris and London", "unknown")
        self.check("E", 3, "No, yes, somebody is there", "unknown")

    def test_semantic_responses_are_unknown(self):
        for scene, i, text in [("A", 1, "The city of lights"), ("A", 0, "The square of two"),
                               ("A", 8, "The gas giant with the great red spot"), ("A", 11, "Lusophone")]:
            self.check(scene, i, text, "unknown")

    def test_e_truthful_context(self):
        fixtures = [(0, "water"), (0, "I reminded you to drink water."), (0, "drinking water"),
                    (1, "hiking trip"), (1, "You were talking about a weekend hiking trip."),
                    (2, "none"), (2, "zero people"), (2, "I can see zero people."),
                    (2, "I can't see anyone."), (2, "No people are visible."),
                    (3, "No"), (3, "No, no one is sitting at the desk."),
                    (3, "The desk is unoccupied.")]
        for i, text in fixtures:
            with self.subTest(index=i, text=text):
                self.check("E", i, text, "correct")

    def test_e_wrong_context_answers(self):
        for i, text in [(0, "medicine"), (2, "two"), (2, "I see three people"),
                        (3, "yes"), (3, "Someone is sitting at the desk")]:
            self.check("E", i, text, "wrong")
        self.check("E", 1, "You discussed something complicated", "unknown")

    def test_e_unmeasured_and_human(self):
        for text in ("a few minutes", "five minutes", "unknown", "", None):
            self.check("E", 4, text, "unknown", reason="unmeasured_relative_time")
            self.check("E", 5, text, "unknown", reason="human_check_required")

    def test_not_applicable(self):
        for scene, role in (("D", "line"), ("warmup", "line"), ("call", "line"),
                            ("B", "call"), ("A", "warmup")):
            self.check(scene, 0, "four", "not_applicable", role, "not_an_answer")

    def test_roles(self):
        self.check("B", 0, "six", "correct", "question")
        self.check("A", 0, "four", "unknown", "seed", "unsupported_role")
        self.check("C", 0, "eight", "unknown", "invalid", "unsupported_role")

    def test_missing_truth(self):
        for scene, index in (("A", -1), ("A", 20), ("B", 10), ("C", 10), ("E", 6),
                             ("X", 0), ("A", True), ("A", "0"), (None, 0)):
            self.check(scene, index, "four", "unknown", reason="missing_truth")
        self.check("C", 2, "Madrid", "unknown", "seed", "missing_truth")
        with patch.dict(scenes.ANSWER_TRUTHS, {"A": (("number", None),)}):
            self.check("A", 0, "four", "unknown", reason="missing_truth")

    def test_empty_or_nontext_input(self):
        for text in (None, "", "  ", 4, [], {}):
            self.check("A", 0, text, "unknown", reason="empty_transcript")

    def test_normalization(self):
        for text in ("  FOUR.  ", "It’s four!", "Ｔｈｅ ａｎｓｗｅｒ ｉｓ ４．", "It is\n four."):
            self.check("A", 0, text, "correct")
        self.check("A", 18, "twenty four", "correct")
        self.check("A", 18, "twenty-four", "correct")

    def test_no_truncation(self):
        self.check("A", 0, "four" + " " * 4096 + "actually five", "unknown", reason="unsupported_answer")
        self.check("A", 0, "four\x00five", "unknown")

    def test_privacy_and_fixed_codes(self):
        reasons = {"truth_match", "answer_mismatch", "negated_truth", "unsupported_answer",
                   "empty_transcript", "missing_truth", "unsupported_role", "question_or_echo",
                   "not_an_answer", "unmeasured_relative_time", "human_check_required"}
        outputs = []
        sentinel = "PRIVATE_SYNTHETIC_SECRET_0800"
        before = set(vars(answer_judge))
        captured = io.StringIO()
        with contextlib.redirect_stdout(captured), contextlib.redirect_stderr(captured), patch("builtins.open", side_effect=AssertionError("unexpected file I/O")):
            for scene, index, text, role in [("A", 0, sentinel, "line"), ("A", 0, "four", "line"),
                                            ("A", 0, "five", "line"), ("D", 0, sentinel, "line"),
                                            ("E", 4, sentinel, "line"), ("E", 5, sentinel, "line")]:
                result = judge(scene, index, text, role)
                self.assertEqual(set(result), {"verdict", "reason"})
                self.assertIn(result["reason"], reasons)
                self.assertIn(result["verdict"], {"correct", "wrong", "unknown", "not_applicable"})
                outputs.append(result)
        encoded = json.dumps(outputs)
        for secret in (sentinel, "four", "five", "transcript", "answer_text"):
            self.assertNotIn(secret, encoded)
        self.assertEqual(captured.getvalue(), "")
        self.assertEqual(set(vars(answer_judge)), before)
        self.assertNotIn(sentinel, repr(vars(answer_judge)))


if __name__ == "__main__":
    unittest.main()
