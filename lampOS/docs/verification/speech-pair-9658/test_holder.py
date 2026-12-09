import sys
from pathlib import Path
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from holder import report


class Rows(unittest.TestCase):
    def setUp(self):
        self.rows = []
        for pair in range(21):
            for pos in range(2):
                arm = (pair + pos) % 2
                first = (1000000 if not pair else 200000 + pair * 1000) - arm * 120000
                self.rows.append(f"{pair} {pos} {arm} 0 {first} {first + 20000} 96000".encode())

    def test_paired_median_and_order(self):
        r = report(b"\n".join(self.rows))
        self.assertEqual((r["pairs"], r["http"]["median_us"], r["http"]["p90_us"]), (20,210500,218000))
        for k in ("paired_saving","http_first_saving","dialogue_first_saving"):
            self.assertEqual(r[k]["median_us"],120000)

    def test_refusals(self):
        for head in [self.rows[1], b"0 0 0 6 0 0 0", b"0 0 0 0 90 20 200", b"0 0 0 0 9 20 3"]:
            with self.assertRaises(ValueError):
                report(b"\n".join([head, *self.rows[1:]]))
        with self.assertRaises(ValueError):
            report(b"\n".join(self.rows[:-1]))


if __name__ == "__main__":
    unittest.main()
