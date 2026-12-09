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
                clocks = "400100 300000 15000 15100" if arm else "400000 0 0 0"
                self.rows.append(f"{pair} {pos} {arm} 0 {first} {first + 20000} 96000 {clocks}".encode())

    def test_paired_median_and_order(self):
        r = report(b"\n".join(self.rows))
        self.assertEqual((r["pairs"], r["http"]["median_us"], r["http"]["p90_us"]), (20,210500,218000))
        for k in ("paired_saving","http_first_saving","dialogue_first_saving"):
            self.assertEqual(r[k]["median_us"],120000)

    def test_elapsed_cost_and_partial_clocks(self):
        r = report(b"\n".join(self.rows))
        self.assertEqual(r["http_start_to_pcm"]["median_us"], 610500)
        self.assertEqual(r["dialogue_start_to_pcm"]["median_us"], 490600)
        self.assertEqual(r["dialogue_opening"]["transport"]["median_us"], 300000)
        for row, col, value in [(0, 7, 399999), (1, 7, 500001), (0, 8, 1),
                                (1, 8, 0), (1, 8, 415201), (1, 10, 14999),
                                (1, 10, 400001), (1, 9, 0), (1, 3, 7)]:
            with self.subTest(row=row, col=col, value=value):
                data = list(self.rows)
                fields = data[row].split()
                fields[col] = str(value).encode()
                data[row] = b" ".join(fields)
                with self.assertRaises(ValueError):
                    report(b"\n".join(data))

    def test_transport_and_upgrade_share_one_interval(self):
        def with_dialogue(fields):
            rows = list(self.rows)
            rows[2] = fields
            return report(b"\n".join(rows))
        with self.assertRaises(ValueError):
            with_dialogue(b"1 0 1 0 450000 500000 96000 400000 800000 350000 400000")
        for transport, upgrade, after in [(300000, 400000, 400000),
                                          (650000, 150000, 400000),
                                          (650001, 150000, 400000)]:
            fields = f"1 0 1 0 450000 500000 96000 400000 {transport} {upgrade} {after}"
            self.assertEqual(with_dialogue(fields.encode())["pairs"], 20)
        with self.assertRaises(ValueError):
            with_dialogue(b"1 0 1 0 450000 500000 96000 400000 650002 150000 400000")

    def test_refusals(self):
        for head in [self.rows[1], b"0 0 0 6 0 0 0", b"0 0 0 0 90 20 200", b"0 0 0 0 9 20 3"]:
            with self.assertRaises(ValueError):
                report(b"\n".join([head, *self.rows[1:]]))
        with self.assertRaises(ValueError):
            report(b"\n".join(self.rows[:-1]))


if __name__ == "__main__":
    unittest.main()
