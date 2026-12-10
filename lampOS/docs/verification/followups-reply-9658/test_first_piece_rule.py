"""first_piece_rule joins each answer to its first speech piece and applies the 100 ms rule."""
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import first_piece_rule as r  # noqa: E402


def lines(pieces):
    """pieces: (request, words_ms, chat_first_ms, sent_after_words_ms)."""
    out = [json.dumps({"counts": {}, "window_s": 1})]
    for req, words, chat, sent in pieces:
        out.append(json.dumps({"a": dict(turn=req, words_ms=words, chat_first_ms=chat, first_answer_audio_ms=chat + 500)}))
        out.append(json.dumps({"b": dict(request=req, connection="reused", first_audio_byte_ms=300, sent_after_words_ms=sent)}))
    return out


class FirstPieceRule(unittest.TestCase):
    def test_a_small_gap_is_no_pr_and_a_large_one_opens_it(self):
        # first content at 1,000 ms; final words at 300 ms; sent 716 ms after the words -> 16 ms.
        small = r.decide(lines([(n, 300, 1000, 716) for n in range(1, 11)]))
        self.assertEqual((small["verdict"], small["p50_ms"], small["joined"]), ("no PR", 16, 10))
        large = r.decide(lines([(n, 300, 1000, 842) for n in range(1, 11)]))
        self.assertEqual((large["verdict"], large["p50_ms"]), ("open the PR", 142))

    def test_the_median_is_the_lower_middle(self):
        got = r.decide(lines([(1, 300, 1000, 790), (2, 300, 1000, 810)]))
        self.assertEqual((got["p50_ms"], got["verdict"]), (90, "no PR"))

    def test_repeated_requests_and_missing_times_are_left_out_and_counted(self):
        out = lines([(1, 300, 1000, 842), (2, 300, 1000, 842)]) + lines([(1, 300, 1000, 842)])[1:]
        out.append(json.dumps({"a": dict(turn=3, words_ms=300, chat_first_ms=None)}))
        out.append(json.dumps({"b": dict(request=3, connection="new", first_audio_byte_ms=700, sent_after_words_ms=None)}))
        got = r.decide(out)
        self.assertEqual((got["joined"], got["not_joined"]), (1, {"repeated_request": 1, "a_time_missing": 1}))
        self.assertEqual(r.decide([json.dumps({"counts": {}})])["verdict"], "nothing to judge")


if __name__ == "__main__":
    unittest.main()
