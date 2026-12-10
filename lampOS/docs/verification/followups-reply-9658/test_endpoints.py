"""endpoints puts each play on the lamp's clock with its own offset."""
import io
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import endpoints as e  # noqa: E402
import reply_time as r  # noqa: E402

PLAYS = ("n\tid\tstart_ns\tend_ns\tstate_at_start\twaited_ms\tlamp_minus_mac_ns\tlevel\tended\tsince_spoke_ms\tface_in_play\n"
         "1\tf01\t1765000000000000000\t1765000004000000000\tresting\t0\t-250000000\t70\tnormal\t-\t0\n"
         "2\tf02\t1765000060000000000\t1765000063000000000\tresting\t0\t-251000000\t70\tnormal\t-\t0\n")
VOICED = "id\tsha256\tms\tlast_word_ms\nf01\taa\t4000\t2650\nf02\tbb\t3500\t-\n"


class Endpoints(unittest.TestCase):
    def test_plays_move_to_the_lamp_clock_and_read_back_exactly(self):
        out = io.StringIO()
        e.main(io.StringIO(PLAYS), io.StringIO(VOICED), out)
        lines = out.getvalue().splitlines()
        self.assertEqual(lines[1], "1\tf01\t2650\t1764999999.750000000\t1765000003.750000000\tmatch")
        self.assertEqual(lines[2], "2\tf02\t-\t1765000059.749000000\t1765000062.749000000\tlength_differs")
        plays = r.plays_of(out.getvalue().splitlines(keepends=True))
        self.assertEqual(plays[0]["mac_start"], 1764999999750000000)
        self.assertEqual(plays[0]["last_word_ms"], 2650)
        self.assertIsNone(plays[1]["last_word_ms"])

    def test_a_clip_without_a_last_voiced_row_is_refused(self):
        with self.assertRaises(ValueError):
            e.main(io.StringIO(PLAYS), io.StringIO("id\tsha256\tms\tlast_word_ms\nf01\taa\t4000\t2650\n"), io.StringIO())


if __name__ == "__main__":
    unittest.main()
