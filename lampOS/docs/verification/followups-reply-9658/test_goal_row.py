"""goal_row labels the product's number and the one hop's by the first builder's rules.

Needs FRIDAY_KIT: the sealed kit folder; skipped without it."""
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
KIT = os.environ.get("FRIDAY_KIT")
sys.path.insert(0, str(HERE))
if KIT:
    sys.path.insert(0, KIT)
    import goal_row as g  # noqa: E402
    from test_friday_report import inputs  # noqa: E402


def onehop(p50, timed, verdict="one hop better", pairs=36):
    return dict(verdict=verdict, counted_pairs=pairs, arms={"on": dict(timed=timed, p50_ms=p50), "off": dict(timed=timed, p50_ms=2600)})


@unittest.skipUnless(KIT, "set FRIDAY_KIT to the sealed kit folder")
class GoalRow(unittest.TestCase):
    def test_a_product_miss_and_a_one_hop_hit_reads_met_with_the_one_hop(self):
        _, ledger, cases, _ = inputs(pause_requests=4)  # too many requests: end stays, 2,450 ms
        status, text = g.row(ledger, cases, kit=KIT, onehop=onehop(1850, 34))
        self.assertTrue(status.startswith(g.ONE_HOP))
        self.assertIn("the rule's arm **end**): 2,450 ms on 35 replies, missed", text)
        self.assertIn("1,850 ms on 34 replies, met", text)

    def test_the_product_meeting_it_is_met_in_the_product(self):
        _, ledger, cases, _ = inputs(pause_requests=2)
        for arm in ("end", "pause"):  # whichever arm the rule keeps, it is under 2.2 s
            cases["arms"][arm]["last_voiced_to_answer_start"]["nearest_rank_p50_ms"] = 2150
        status, _ = g.row(ledger, cases, kit=KIT, onehop=onehop(1850, 34))
        self.assertEqual(status, "met in the product")

    def test_a_one_hop_under_30_or_inconclusive_does_not_count(self):
        _, ledger, cases, _ = inputs(pause_requests=4)
        status, text = g.row(ledger, cases, kit=KIT, onehop=onehop(1850, 26))
        self.assertEqual(status, "missed")
        self.assertIn("not countable: 26 timed one-hop replies, under 30", text)
        status, text = g.row(ledger, cases, kit=KIT, onehop=onehop(1850, 34, "inconclusive", 12))
        self.assertEqual(status, "missed")
        self.assertIn("no verdict on one release (inconclusive)", text)


@unittest.skipUnless(KIT, "set FRIDAY_KIT to the sealed kit folder")
class Chain(unittest.TestCase):
    """onehop_rule's real output, not a hand-made one, goes into goal_row (Friday's chain)."""

    def test_mixed_routes_do_not_contribute_to_route_confirmed_coverage(self):
        import onehop_rule
        from test_onehop_rule import manifest
        _, ledger, cases, _ = inputs(pause_requests=4)
        with tempfile.TemporaryDirectory() as tmp:
            m = manifest(tmp, [2600.0] * 20 + [1600.0] * 20, off_ms=2850.0)
            routes = Path(m["b3"]["routes"])
            data = json.loads(routes.read_text())
            for entry in data["rows"]:
                entry["basis"] = "mixed_speech"
            routes.write_text(json.dumps(data))
            out = onehop_rule.decide(m)
        self.assertEqual((out["counted_pairs"], out["verdict"]), (20, "one hop better"))
        self.assertEqual((out["arms"]["on"]["timed"], out["arms"]["on"]["p50_ms"]), (40, 1600))
        confirmed = out["arms"]["on"]["route_confirmed"]
        self.assertEqual((confirmed["timed"], confirmed["p50_ms"], confirmed["p90_ms"]), (20, 2600, 2600))
        _, text = g.row(ledger, cases, kit=KIT, onehop=out)
        self.assertIn("20 of 40 timed replies", text)
        self.assertIn("p50 2,600 ms, p90 2,600 ms", text)

    def test_onehop_rules_own_output_renders_a_goal_row(self):
        import onehop_rule
        from test_onehop_rule import manifest
        _, ledger, cases, _ = inputs(pause_requests=4)
        with tempfile.TemporaryDirectory() as tmp:
            run = Path(tmp)
            out = onehop_rule.decide(manifest(run, [1850.0] * 40))
            (run / "ledger.jsonl").write_text("".join(json.dumps(row) + "\n" for row in ledger))
            (run / "friday-cases.json").write_text(json.dumps(cases))
            (run / "onehop-rule.json").write_text(json.dumps(out))
            # Run the published command from the data directory, as the holder can.
            post = subprocess.run(
                [sys.executable, "-I", str(HERE / "goal_row.py"), str(Path(KIT).resolve()),
                 ".", "friday-cases.json", "onehop-rule.json"],
                cwd=run, capture_output=True, text=True,
            )
        self.assertEqual(post.returncode, 0, post.stderr)
        self.assertIn(g.ONE_HOP, post.stdout)
        self.assertIn("1,850 ms on 40 replies", post.stdout)
        self.assertIn("one hop better (40 counted pairs)", post.stdout)


if __name__ == "__main__":
    unittest.main()
