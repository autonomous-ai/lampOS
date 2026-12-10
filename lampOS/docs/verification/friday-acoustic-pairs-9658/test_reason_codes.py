"""Every reason the readers can return has a code, so no case stops the report."""
import ast
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))


def returned_reasons(path):
    """String literals returned as the first element of a tuple: `return "why", None`."""
    out = set()
    for node in ast.walk(ast.parse(path.read_text())):
        if isinstance(node, ast.Return) and isinstance(node.value, ast.Tuple) and node.value.elts:
            for elt in node.value.elts:
                if isinstance(elt, ast.Constant) and isinstance(elt.value, str):
                    out.add(elt.value)
                    break
    return out


class ReasonCodes(unittest.TestCase):
    def test_every_returned_reason_has_a_code(self):
        source = (HERE / "retained_word.py").read_text()
        table = ast.literal_eval(source[source.index("REASON = {") + len("REASON = "):source.index("}\n", source.index("REASON = {")) + 1])
        reasons = returned_reasons(HERE / "independent_word.py") | returned_reasons(HERE / "retained_word.py")
        self.assertIn("sound_before_word", reasons)
        self.assertEqual(sorted(reasons - set(table)), [])
        self.assertEqual(len(set(table.values())), len(table))


if __name__ == "__main__":
    unittest.main()
