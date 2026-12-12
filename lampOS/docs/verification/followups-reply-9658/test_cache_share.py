import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cache_share as cs  # noqa: E402


class CacheShare(unittest.TestCase):
    def ledger(self, rows):
        f = tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False)
        for r in rows:
            f.write(json.dumps(r) + "\n")
        f.close()
        self.addCleanup(os.unlink, f.name)
        return f.name

    def test_pairs_in_order_only_when_as_many_and_skips_unplayed(self):
        path = self.ledger([
            dict(arm="end", played=True,
                 chat_usage=[dict(first_ms=900, prompt_tokens=10000, cached_tokens=9000),
                             dict(first_ms=500, prompt_tokens=10100, cached_tokens=9984)],
                 chat_requests=[dict(bytes=60000, messages=9, tools=23, answer_began_ms=610),
                                dict(bytes=61000, messages=11, tools=23, answer_began_ms=300)]),
            dict(arm="end", played=True,
                 chat_usage=[dict(first_ms=1200, prompt_tokens=9000, cached_tokens=0)],
                 chat_requests=[dict(bytes=55000, messages=7, tools=23, answer_began_ms=900),
                                dict(bytes=1000, messages=2, tools=0, answer_began_ms=200)]),
            dict(arm="off", played=False, chat_usage=[dict(first_ms=1, prompt_tokens=1, cached_tokens=1)]),
        ])
        answers, unpaired = cs.from_ledger(path)
        self.assertEqual(unpaired, 1)
        self.assertEqual([a["first_ms"] for a in answers], [900, 500, 1200])
        self.assertEqual([a.get("began_ms") for a in answers], [610, 300, None])

    def test_the_tables_bin_by_share_and_by_uncached_tokens_and_print_no_words(self):
        rows = [dict(arm="end", played=True, chat_usage=[
            dict(first_ms=400 + 100 * i, prompt_tokens=10000, cached_tokens=10000 - 300 * i)],
            chat_requests=[dict(bytes=60000, messages=9, tools=23, answer_began_ms=200 + 80 * i)])
            for i in range(10)]
        out = io.StringIO()
        with redirect_stdout(out):
            cs.main(["x", self.ledger(rows)])
        text = out.getvalue()
        self.assertIn("10 answers from the ledger; 0 played cases", text)
        self.assertIn("| 0.95–1.00 | 2 | 400 / 500 |", text)
        self.assertIn("| 0–256 | 1 | 400 / 400 | 200 (1) | 10000 |", text)
        # More uncached tokens, later first words, in this made-up run.
        self.assertIn("uncached tokens 1.0", text)
        self.assertIn("answer began against uncached tokens 1.0", text)

    def test_the_followers_tsv_skips_rows_without_usage(self):
        f = tempfile.NamedTemporaryFile("w", suffix=".tsv", delete=False)
        f.write("11:57:24\t812\t1500\t9000\t8960\n12:01:00\t900\t1600\t-\t-\n12:02:00\t700\t1400\t0\t0\n")
        f.close()
        self.addCleanup(os.unlink, f.name)
        self.assertEqual(cs.from_tsv(f.name), [dict(arm="follower", first_ms=812, prompt=9000, cached=8960)])


if __name__ == "__main__":
    unittest.main()
