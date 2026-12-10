"""onehop_rule applies #9422's pre-set rule to the four blocks' outputs."""
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import onehop_rule as r  # noqa: E402


def manifest(tmp, on_ms, off_ms=2600.0, on_route="all_relay", off_routes=False, release=("x", "x", "x", "x"),
             near=(0, 0, 0, 0), unanswered_on=0):
    """Each block plays A0..A19 once. on_ms: one hop's 40 times (b2 then b3)."""
    out = {}
    for i, (b, arm) in enumerate(r.ARMS.items()):
        rows, routes = [], []
        for k in range(20):
            req = k + 1
            at = 1_000_000_000 * (i + 1) + 60_000_000 * k
            if arm == "on":
                ms = on_ms[k + (20 if b == "b3" else 0)]
                basis = "no_answer" if k < unanswered_on and b == "b2" else "cue_free"
                routes.append(dict(pid=10, request=req, first_us=at + 1_000_000, last_us=at + 5_000_000, basis=on_route))
            else:
                ms, basis = off_ms, "cue_free"
                if off_routes:
                    routes.append(dict(pid=10, request=req, first_us=at, last_us=at, basis="mixed_speech"))
            row = dict(play=k + 1, clip=f"A{k}", basis=basis, request=req, verdict_at_us=at)
            if basis != "no_answer":
                row[r.TIMED] = ms
            rows.append(row)
        (Path(tmp) / f"reply-{b}.json").write_text(json.dumps(dict(rows=rows)))
        (Path(tmp) / f"routes-{b}.json").write_text(json.dumps(dict(rows=routes)))
        out[b] = dict(reply=str(Path(tmp) / f"reply-{b}.json"), routes=str(Path(tmp) / f"routes-{b}.json"),
                      release=release[i], near_reads=near[i])
    return out


class OneHopRule(unittest.TestCase):
    def test_the_median_is_read_on_the_saving(self):
        with tempfile.TemporaryDirectory() as tmp:
            # Reviewer 1's example: 10 savings of 90 ms and 10 of 110 ms per half.
            on = [2600 - (90 if k % 2 else 110) for k in range(40)]
            got = r.decide(manifest(tmp, on))
        self.assertEqual((got["counted_pairs"], got["median_saving_ms"]), (40, 90))
        self.assertEqual(got["verdict"], "ordinary stands")

    def test_a_clear_saving_with_a_small_tail_is_better(self):
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(manifest(tmp, [2490.0] * 40))
        self.assertEqual((got["verdict"], got["median_saving_ms"], got["p90_slowdown_ms"]), ("one hop better", 110, -110))
        self.assertEqual(got["arms"]["on"]["timed"], 40)

    def test_the_tail_guard_and_the_answered_count_keep_ordinary(self):
        with tempfile.TemporaryDirectory() as tmp:
            slow = [2400.0] * 34 + [2900.0] * 6  # 6 pairs 300 ms slower: p90 slowdown +300
            self.assertEqual(r.decide(manifest(tmp, slow))["verdict"], "ordinary stands")
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(manifest(tmp, [2400.0] * 40, unanswered_on=2))
        self.assertEqual((got["arms"]["on"]["answered"], got["arms"]["off"]["answered"]), (38, 40))
        self.assertEqual(got["verdict"], "ordinary stands")

    def test_routes_releases_and_near_reads_leave_pairs_out(self):
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(manifest(tmp, [2400.0] * 40, on_route="mixed_speech"))
        self.assertEqual((got["verdict"], got["not_counted"]), ("inconclusive", {"on_route": 40}))
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(manifest(tmp, [2400.0] * 40, off_routes=True))
        self.assertEqual(got["not_counted"], {"off_route": 40})
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(manifest(tmp, [2400.0] * 40, release=("x", "y", "x", "x")))
        self.assertEqual((got["counted_pairs"], got["not_counted"]), (20, {"release": 20}))
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(manifest(tmp, [2400.0] * 40, near=(0, 0, 0, 3)))
        self.assertEqual((got["counted_pairs"], got["not_counted"]), (20, {"near_route": 20}))
        self.assertEqual(got["verdict"], "one hop better")


if __name__ == "__main__":
    unittest.main()
