"""onehop_rule applies #9422's pre-set rule to the four blocks' outputs."""
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import onehop_rule as r  # noqa: E402


def manifest(tmp, on_ms, off_ms=2600.0, on_route="all_relay", off_routes=False, release=("x", "x", "x", "x"),
             near=(0, 0, 0, 0), unanswered_on=0, config=("v", "v", "v", "v"), replay_b2=False):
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
        if replay_b2 and b == "b2":
            # A0 played again last (an interruption's replay), slower.
            rows.append(dict(play=21, clip="A0", basis="cue_free", request=21, verdict_at_us=at + 60_000_000,
                             **{r.TIMED: 9999.0}))
        (Path(tmp) / f"reply-{b}.json").write_text(json.dumps(dict(measure="first answer playout", rows=rows)))
        (Path(tmp) / f"routes-{b}.json").write_text(json.dumps(dict(rows=routes)))
        out[b] = dict(reply=str(Path(tmp) / f"reply-{b}.json"), routes=str(Path(tmp) / f"routes-{b}.json"),
                      release=release[i], speech_config=config[i], near_reads=near[i])
    return out


def two_cycles(tmp, first, second):
    """b1..b4 from manifest(**first), b5..b8 from manifest(**second): one cycle each."""
    a, b = Path(tmp) / "c1", Path(tmp) / "c2"
    a.mkdir(), b.mkdir()
    out = dict(manifest(str(a), **first))
    for old, new in zip(("b1", "b2", "b3", "b4"), ("b5", "b6", "b7", "b8")):
        out[new] = manifest(str(b), **second)[old]
    out["cycles"] = 2
    return out


class OneHopRule(unittest.TestCase):
    def test_input_measure_must_time_the_answer_itself(self):
        with tempfile.TemporaryDirectory() as tmp:
            blocks = manifest(tmp, [2000] * 40, off_ms=3000)
            path = Path(blocks["b2"]["reply"])
            reply = json.loads(path.read_text())
            reply["measure"] = "the answer's first sound, a wait sound skipped (from answer_stages)"
            path.write_text(json.dumps(reply))
            self.assertEqual(r.decide(blocks)["timing_measure"], r.TIMED)
            for measure in ("first reply sound, a cue included (no voice/exchange)", "unknown", None):
                with self.subTest(measure=measure):
                    if measure is None:
                        del reply["measure"]
                    else:
                        reply["measure"] = measure
                    path.write_text(json.dumps(reply))
                    with self.assertRaisesRegex(ValueError, "b2.*answer"):
                        r.decide(blocks)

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
        self.assertEqual(got["arms"]["on"]["route_confirmed"], dict(timed=0, p50_ms=None, p90_ms=None))
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(manifest(tmp, [2400.0] * 40, off_routes=True))
        self.assertEqual(got["not_counted"], {"off_route": 40})
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(manifest(tmp, [2400.0] * 40, release=("x", "y", "x", "x")))
        self.assertEqual((got["counted_pairs"], got["not_counted"]), (20, {"release": 20}))
        self.assertEqual(got["arms"]["on"]["route_confirmed"]["timed"], 20)
        self.assertEqual(got["arms"]["on"]["route_coverage"]["receipt_exclusions"], {"release": 20})
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(manifest(tmp, [2400.0] * 40, near=(0, 0, 0, 3)))
        self.assertEqual((got["counted_pairs"], got["not_counted"]), (20, {"near_route": 20}))
        self.assertEqual(got["arms"]["on"]["route_confirmed"]["timed"], 20)
        self.assertEqual(got["arms"]["on"]["route_coverage"]["receipt_exclusions"], {"near_route": 20})
        self.assertEqual(got["verdict"], "one hop better")
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(manifest(tmp, [2400.0] * 40, config=("v", "w", "v", "v")))
        self.assertEqual(got["not_counted"], {"speech_config": 20})
        self.assertEqual(got["arms"]["on"]["route_confirmed"]["timed"], 20)
        self.assertEqual(got["arms"]["on"]["route_coverage"]["receipt_exclusions"], {"speech_config": 20})

    def test_route_coverage_needs_on_arm_receipts_but_not_a_timed_control(self):
        with tempfile.TemporaryDirectory() as tmp:
            m = manifest(tmp, [2100.0] * 40)
            Path(m["b1"]["reply"]).write_text(json.dumps(dict(measure="first answer playout", rows=[])))
            complete = r.decide(m)
            self.assertEqual(complete["counted_pairs"], 20)
            self.assertEqual(complete["arms"]["on"]["route_confirmed"]["timed"], 40)
            for missing in [dict(release=None), dict(speech_config=""), dict(near_reads=None),
                            dict(near_reads=1)]:
                out = r.decide(dict(m, b2=dict(m["b2"], **missing)))
                self.assertEqual(out["arms"]["on"]["route_confirmed"]["timed"], 20, missing)

    def test_each_cycle_requires_matching_control_receipts(self):
        with tempfile.TemporaryDirectory() as tmp:
            first = dict(on_ms=[2150] * 40, release=("x", "y", "x", "x"))
            second = dict(on_ms=[2100] * 40, config=("v", "v", "w", "v"))
            on = r.decide(two_cycles(tmp, first, second))["arms"]["on"]
        self.assertEqual(on["route_confirmed"], dict(timed=40, p50_ms=2100, p90_ms=2150))
        self.assertEqual(on["route_coverage"]["assigned"]["timed"], 80)
        self.assertEqual(on["route_coverage"]["receipt_exclusions"], dict(release=20, speech_config=20))

    def test_route_share_counts_first_plays_including_untimed_and_missing_evidence(self):
        with tempfile.TemporaryDirectory() as tmp:
            m = manifest(tmp, [2100] * 40, unanswered_on=1, replay_b2=True)
            path = Path(m["b2"]["routes"])
            marks = json.loads(path.read_text())["rows"]
            marks[1]["basis"] = "ordinary_speech"
            marks[2]["basis"] = "no_line_socket"
            path.write_text(json.dumps(dict(rows=marks[:-1])))
            on = r.decide(m)["arms"]["on"]
        self.assertEqual(on["route_confirmed"]["timed"], 36)
        self.assertEqual(on["route_coverage"]["played"], 40)
        self.assertEqual(on["route_coverage"]["assigned"]["timed"], 39)
        self.assertEqual(on["route_coverage"]["routes"], dict(all_relay=37, no_route_evidence=1,
                                                             ordinary_speech=1, no_line_socket=1))

    def test_a_fifth_block_counts_only_in_the_one_hop_arms_stats(self):
        with tempfile.TemporaryDirectory() as tmp:
            m = manifest(tmp, [2400.0] * 40)
            base = r.decide(m)
            rows = [dict(play=k + 1, clip=f"A{k}", basis="cue_free", request=k + 1, verdict_at_us=9_000_000_000 + k,
                         **{r.TIMED: 1800.0}) for k in range(20)]
            (Path(tmp) / "reply-b5.json").write_text(json.dumps(dict(measure="first answer playout", rows=rows)))
            (Path(tmp) / "routes-b5.json").write_text(json.dumps(dict(rows=[])))
            m["b5"] = dict(reply=str(Path(tmp) / "reply-b5.json"), routes=str(Path(tmp) / "routes-b5.json"),
                           release="x", speech_config="v", near_reads=0)
            got = r.decide(m)
        self.assertEqual((got["arms"]["on"]["timed"], base["arms"]["on"]["timed"]), (40, 40))  # no all_relay rows yet
        self.assertEqual(got["fifth_block"], "counted")
        self.assertEqual((got["counted_pairs"], got["median_saving_ms"], got["verdict"]),
                         (base["counted_pairs"], base["median_saving_ms"], base["verdict"]))
        with self.assertRaises(ValueError):
            r.decide({k: v for k, v in m.items() if k != "b2"})

    def test_a_fifth_block_counts_only_on_b3s_release_and_config_with_no_near_route_and_all_relay(self):
        with tempfile.TemporaryDirectory() as tmp:
            m = manifest(tmp, [2400.0] * 40)
            rows, routes = [], []
            for k in range(20):
                at = 9_000_000_000 + 60_000_000 * k
                rows.append(dict(play=k + 1, clip=f"A{k}", basis="cue_free", request=k + 1, verdict_at_us=at, **{r.TIMED: 1800.0}))
                routes.append(dict(pid=10, request=k + 1, first_us=at + 1_000_000, last_us=at + 5_000_000,
                                   basis="all_relay" if k < 15 else "mixed_speech"))
            (Path(tmp) / "reply-b5.json").write_text(json.dumps(dict(measure="first answer playout", rows=rows)))
            (Path(tmp) / "routes-b5.json").write_text(json.dumps(dict(rows=routes)))
            b5 = dict(reply=str(Path(tmp) / "reply-b5.json"), routes=str(Path(tmp) / "routes-b5.json"),
                      release="x", speech_config="v", near_reads=0)
            got = r.decide(dict(m, b5=b5))
            self.assertEqual((got["fifth_block"], got["arms"]["on"]["timed"]), ("counted", 55))
            self.assertEqual(got["arms"]["on"]["route_confirmed"]["timed"], 55)
            self.assertEqual(got["arms"]["on"]["route_coverage"]["assigned"]["timed"], 60)
            mismatch = r.decide(dict(m, b4=dict(m["b4"], speech_config="other"), b5=b5))["arms"]["on"]
            self.assertEqual(mismatch["route_confirmed"]["timed"], 20)
            self.assertEqual(mismatch["route_coverage"]["receipt_exclusions"], {"speech_config": 35})
            for change, why in ((dict(release="y"), "release"), (dict(release=None), "release"),
                                (dict(speech_config="w"), "speech_config"), (dict(near_reads=2), "near_route"),
                                (dict(near_reads=None), "near_route")):
                got = r.decide(dict(m, b5=dict(b5, **change)))
                self.assertEqual((got["fifth_block"], got["arms"]["on"]["timed"]), (why, 40), change)
                self.assertEqual(got["arms"]["on"]["route_confirmed"]["timed"], 40, change)

    def test_two_cycles_pair_80_scenes_by_the_same_rule(self):
        """#9658 c7650262080: Sunday's two ABBA cycles, b5..b8 paired as b1..b4."""
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(two_cycles(tmp, dict(on_ms=[2490.0] * 40), dict(on_ms=[2480.0] * 40)))
        self.assertEqual((got["cycles"], got["counted_pairs"], got["verdict"]), (2, 80, "one hop better"))
        self.assertEqual(got["pairs"][40]["clip"], "A0")
        self.assertEqual(got["pairs"][60]["clip"], "A0")
        self.assertEqual(got["median_saving_ms"], 110)
        self.assertEqual(got["arms"]["on"]["timed"], 80)
        self.assertEqual(got["arms"]["on"]["route_confirmed"]["timed"], 80)

    def test_two_cycles_count_pairs_from_either_cycle_toward_the_20(self):
        with tempfile.TemporaryDirectory() as tmp:
            # Cycle 1 on another release: none of its pairs counts; cycle 2 gives 40.
            got = r.decide(two_cycles(tmp, dict(on_ms=[2490.0] * 40, release=("x", "y", "y", "x")),
                                      dict(on_ms=[2490.0] * 40)))
        self.assertEqual((got["counted_pairs"], got["not_counted"], got["verdict"]),
                         (40, {"release": 40}, "one hop better"))

    def test_a_whole_second_cycle_on_another_release_pools_its_pairs(self):
        """Reviewer 1's P3: each pair is judged within its own release, so a
        release change between the cycles keeps both, as the four-block rule
        already does between its halves."""
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(two_cycles(tmp, dict(on_ms=[2490.0] * 40),
                                      dict(on_ms=[2490.0] * 40, release=("y", "y", "y", "y"))))
        self.assertEqual((got["counted_pairs"], got["not_counted"], got["verdict"]), (80, {}, "one hop better"))

    def test_two_cycles_allow_one_fewer_answered_per_cycle(self):
        with tempfile.TemporaryDirectory() as tmp:
            two = r.decide(two_cycles(tmp + "", dict(on_ms=[2490.0] * 40, unanswered_on=1),
                                      dict(on_ms=[2490.0] * 40, unanswered_on=1)))
        self.assertEqual((two["arms"]["on"]["answered"], two["arms"]["off"]["answered"]), (78, 80))
        self.assertEqual(two["verdict"], "one hop better")
        with tempfile.TemporaryDirectory() as tmp:
            three = r.decide(two_cycles(tmp, dict(on_ms=[2490.0] * 40, unanswered_on=2),
                                        dict(on_ms=[2490.0] * 40, unanswered_on=1)))
        self.assertEqual(three["verdict"], "ordinary stands")

    def test_cutoff_cannot_decide_the_two_cycle_answer_guard(self):
        # All three missed answers are on the one-hop arm in b2. Only the
        # final ordinary or one-hop block is cut, after those misses.
        cases = [
            # Trim one ordinary play: 77 vs 79 observed, possibly 77 vs 80.
            ("b8", 3, 2490, "inconclusive"),
            # Even if the missing ordinary play answered, 78 vs 80 passes.
            ("b8", 2, 2490, "one hop better"),
            # Even if it missed, 76 vs 79 fails.
            ("b8", 4, 2490, "ordinary stands"),
            # One unplayed one-hop clip could bring 77 vs 80 up to 78 vs 80.
            ("b7", 2, 2490, "inconclusive"),
            # A missing play cannot repair an observed median below the bar.
            ("b8", 3, 2590, "ordinary stands"),
        ]
        for block, misses, on_ms, expected in cases:
            with self.subTest(block=block, misses=misses, on_ms=on_ms), tempfile.TemporaryDirectory() as tmp:
                m = two_cycles(tmp, dict(on_ms=[on_ms] * 40, unanswered_on=misses),
                               dict(on_ms=[on_ms] * 40))
                path = Path(m[block]["reply"])
                rows = json.loads(path.read_text())["rows"]
                path.write_text(json.dumps(dict(measure="first answer playout", rows=rows[:-1])))
                got = r.decide(m)
                self.assertEqual(got["verdict"], expected)
                self.assertEqual(got["not_counted"]["not_played"], 1)
                self.assertEqual(got["arms"]["off"]["unplayed"], 1 if block == "b8" else 0)
                self.assertEqual(got["arms"]["on"]["unplayed"], 1 if block == "b7" else 0)
                self.assertEqual(got["arms"]["on"]["route_coverage"]["played"], 79 if block == "b7" else 80)

    def test_two_cycles_need_all_eight_blocks(self):
        with tempfile.TemporaryDirectory() as tmp:
            m = two_cycles(tmp, dict(on_ms=[2490.0] * 40), dict(on_ms=[2490.0] * 40))
        del m["b8"]
        with self.assertRaisesRegex(ValueError, "two cycles need b1..b8"):
            r.decide(m)
        with self.assertRaisesRegex(ValueError, "cycles is 1 or 2"):
            r.decide({**m, "cycles": 3})

    def test_a_replayed_clip_is_taken_at_its_first_play(self):
        with tempfile.TemporaryDirectory() as tmp:
            got = r.decide(manifest(tmp, [2400.0] * 40, replay_b2=True))
        self.assertEqual((got["replays"]["b2"], got["counted_pairs"], got["median_saving_ms"]), (1, 40, 200))


if __name__ == "__main__":
    unittest.main()
