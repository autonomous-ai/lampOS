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
    stats = dict(timed=timed, p50_ms=p50, p90_ms=p50)
    coverage = dict(assigned=stats.copy(), played=timed, routes={"all_relay": timed}, receipt_exclusions={})
    return dict(timing_measure="last_voiced_to_answer_start_ms", verdict=verdict, counted_pairs=pairs,
                arms={"on": dict(stats, route_confirmed=stats.copy(), route_coverage=coverage)})


@unittest.skipUnless(KIT, "set FRIDAY_KIT to the sealed kit folder")
class GoalRow(unittest.TestCase):
    def test_a_product_miss_and_a_one_hop_hit_reads_met_with_the_one_hop(self):
        _, ledger, cases, _ = inputs(pause_requests=4)  # too many requests: end stays, 2,450 ms
        status, text = g.row(ledger, cases, kit=KIT, onehop=onehop(1850, 34))
        self.assertTrue(status.startswith(g.ONE_HOP))
        self.assertIn("the rule's arm **end**) took 2,450 ms on 35 replies, missed", text)
        self.assertIn("34 timed replies (p50 1,850 ms", text)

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
        self.assertIn("under 30 by 4 replies", text)
        status, text = g.row(ledger, cases, kit=KIT, onehop=onehop(1850, 34, "inconclusive", 12))
        self.assertEqual(status, "missed")
        self.assertIn("inconclusive (12 counted pairs)", text)

    def test_confirmed_only_pass_and_exact_timing_boundary(self):
        _, ledger, cases, _ = inputs(pause_requests=4)
        trial = onehop(2200, 30)
        status, _ = g.row(ledger, cases, trial, KIT)
        self.assertTrue(status.startswith(g.ONE_HOP))
        cov = trial["arms"]["on"]["route_coverage"]
        cov.update(assigned=dict(p50_ms=2500, timed=65), played=65, routes=dict(all_relay=30, ordinary_speech=35))
        status, text = g.row(ledger, cases, trial, KIT)
        self.assertIn("disagree (confirmed route meets the bar, assigned arm misses it)", status)
        self.assertNotIn(g.ONE_HOP, text)

    def test_archived_route_counts_without_verified_answer_timing_cannot_claim(self):
        _, ledger, cases, _ = inputs(pause_requests=4)
        trial = onehop(2000, 40)
        del trial["timing_measure"]
        status, text = g.row(ledger, cases, trial, KIT)
        self.assertEqual(status, "one-hop goal unverified")
        self.assertNotIn(g.ONE_HOP, text)
        self.assertNotIn("one hop better", text)
        self.assertIn("answer timing", text)

    def test_archives_without_matched_receipt_counts_require_rescoring(self):
        _, ledger, cases, _ = inputs(pause_requests=4)
        trial = onehop(1600, 40)
        del trial["arms"]["on"]["route_coverage"]
        for has_old_diagnostic in (True, False):
            if not has_old_diagnostic:
                del trial["arms"]["on"]["route_confirmed"]
            status, text = g.row(ledger, cases, trial, KIT)
            self.assertEqual(status, "one-hop goal unverified")
            self.assertIn("Rescore the block manifest", text)
            self.assertNotIn(g.ONE_HOP, text)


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
        status, text = g.row(ledger, cases, kit=KIT, onehop=out)
        self.assertIn("disagree (assigned arm meets the bar, confirmed route misses it)", status)
        self.assertNotIn(g.ONE_HOP, text)
        self.assertIn("1,600 ms on 40 timed replies", text)
        self.assertIn("20 of 40 plays", text)
        self.assertIn("mixed_speech=20", text)
        self.assertIn("p50 2,600 ms, p90 2,600 ms", text)

    def test_refused_fifth_block_stays_visible_but_cannot_move_goal(self):
        import onehop_rule
        from test_onehop_rule import manifest
        _, ledger, cases, _ = inputs(pause_requests=4)
        # b2 has 20 fast replies. b3 has one fast and 19 slow. Adding b3
        # again on another build would switch the assigned median to slow.
        with tempfile.TemporaryDirectory() as tmp:
            m = manifest(tmp, [2100] * 21 + [2500] * 19)
            m["b5"] = dict(m["b3"], release="other")
            out = onehop_rule.decide(m)
        coverage = out["arms"]["on"]["route_coverage"]
        self.assertEqual(coverage["assigned"]["timed"], 40)
        self.assertEqual(coverage["assigned"]["p50_ms"], 2100)
        self.assertEqual(coverage["routes"], {"all_relay": 60})
        status, text = g.row(ledger, cases, out, KIT)
        self.assertTrue(status.startswith(g.ONE_HOP))
        self.assertIn("2,500 ms on 60 timed replies", text)
        self.assertIn("2,100 ms on 40 timed replies", text)
        self.assertIn("release=20", text)
        # Outputs from the previous scorer pooled the refused block.
        del coverage["all_played"]
        status, text = g.row(ledger, cases, out, KIT)
        self.assertEqual(status, "one-hop goal unverified")
        self.assertIn("Rescore", text)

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
        self.assertIn("1,850 ms on 40 timed replies", post.stdout)
        self.assertIn("one hop better (40 counted pairs)", post.stdout)


if __name__ == "__main__":
    unittest.main()
