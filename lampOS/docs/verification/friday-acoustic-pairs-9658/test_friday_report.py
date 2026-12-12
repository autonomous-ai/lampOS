import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import friday_report as fr  # noqa: E402

ARMS = ("off", "end", "pause")


def word_rows(slower):
    """first-word rows for clips c0.., end at 2400 ms and pause at 2400 + slower[i]"""
    rows = []
    for i, d in enumerate(slower):
        rows += [dict(arm="end", clip=f"c{i}", last_frame_to_mic_word_ms=2400),
                 dict(arm="pause", clip=f"c{i}", last_frame_to_mic_word_ms=2400 + d)]
    return rows


def inputs(pause_requests):
    ledger, rows = [], []
    for arm in ARMS:
        for i in range(40):
            n = len(ledger) + 1
            reqs = pause_requests if arm == "pause" else 1
            ledger.append(dict(attempt=n, arm=arm, block=f"{arm}{i // 3}", played=True,
                               chat_requests=[{"bytes": 23000}] * reqs,
                               routes={"chat_near": 1, "fallback": 0, "early_begun": 2, "early_kept": 1},
                               chat_usage=[{"first_ms": 700, "prompt_tokens": 6000, "cached_tokens": 5600}],
                               speech_first=[{"connection": "reused", "first_audio_ms": 690}]))
            rows.append(dict(attempt=n, arm=arm, eligible=True, answered=1,
                             basis="multiple_verdicts" if (arm == "pause" and i == 0) else "cue_free"))
    stats = lambda p50: dict(timed=35, median_ms=p50, nearest_rank_p50_ms=p50, p90_ms=p50 + 1500, within_2200=20)
    cases = dict(arms={a: dict(last_voiced_to_answer_start=stats(v), endpoint_tiers_timed={"complete": 30})
                       for a, v in (("off", 2900), ("end", 2450), ("pause", 2300))},
                 paired_saving={"off_minus_end": dict(clips=37, p50_ms=450, p90_ms=600),
                                "off_minus_pause": dict(clips=37, p50_ms=600, p90_ms=700),
                                "end_minus_pause": dict(clips=37, p50_ms=150, p90_ms=50)},
                 rows=rows)
    words = dict(arms={a: dict(timed=33, p50_ms=v, p90_ms=v + 1400, within_2200=17)
                       for a, v in (("off", 2950), ("end", 2400), ("pause", 2180))},
                 paired_saving={"end_minus_pause": dict(clips=33, p50_ms=180, p90_ms=40)},
                 rows=word_rows([-180] * 33))
    summary = dict(outcome="complete", product="PRODUCT RESTORED",
                   played={"off": 40, "end": 40, "pause": 40}, near_route=[])
    return summary, ledger, cases, words


class Report(unittest.TestCase):
    def test_a_case_reads_near_when_its_blocks_voice_said_near(self):
        """12 Dec (the PM, c7642513608): the voice writes its routes line at its start
        and on a change, so in a block of three only the first case saw it. A case counts
        near when any case of its block (one voice run) read the near chat or speech."""
        ledger = []
        for block in (1, 2):
            for i in range(3):
                n = len(ledger) + 1
                first = i == 0
                ledger.append(dict(attempt=n, arm="end", block=block, played=True,
                                   routes={"chat_near": int(first and block == 1),
                                           "speech_near": int(first and block == 1),
                                           "fallback": 0, "early_begun": 0, "early_kept": 0}))
        cases = {"rows": []}
        counts = fr.ledger_counts(ledger, cases)["end"]
        self.assertEqual((counts["near_route_cases"], counts["speech_near_cases"], counts["route_read"]),
                         (3, 3, 6))

    def test_a_ledger_row_with_routes_but_no_block_is_refused(self):
        """Reviewer 3's P3 (c7645353312): rows without a block would all count as one."""
        ledger = [dict(attempt=1, arm="end", block=1, played=True, routes={"chat_near": 1}),
                  dict(attempt=2, arm="end", played=True, routes={"chat_near": 0})]
        with self.assertRaisesRegex(ValueError, "1 ledger rows with routes name no block"):
            fr.ledger_counts(ledger, {"rows": []})

    def test_pause_wins_when_every_rule_holds(self):
        text = fr.render(*inputs(pause_requests=2), None)
        self.assertIn("REACHED — the pause arm's first word median is 2,180 ms on 33", text)
        self.assertIn("the product reached the near chat in every read case", text)
        self.assertIn("Speech's first piece, by connection", text)
        self.assertIn("off reused 40", text)
        self.assertIn("| pause | 2,180 / 3,580 (33) | 2,300 / 3,800 (35) | 17 | 2.00 | 50% | 1 | 40/40 |", text)
        self.assertIn("goal row's arm is **pause**", text)

    def test_too_many_requests_keeps_end_and_says_why(self):
        text = fr.render(*inputs(pause_requests=3), None)
        self.assertIn("goal row's arm is **end**", text)
        self.assertIn("over 2.2× end's", text)
        self.assertIn("MISSED — the end arm's first word median is 2,400 ms", text)

    def test_a_judged_quality_drop_or_a_discarded_reply_keeps_end(self):
        s, l, c, w = inputs(pause_requests=2)
        for quality in ({"end": dict(judged=37, both_pass=20), "pause": dict(judged=37, both_pass=18)},
                        {"end": dict(judged=37, both_pass=20), "pause": dict(judged=37, both_pass=20, spoken_discarded=1)}):
            self.assertIn("goal row's arm is **end**", fr.render(s, l, c, w, quality))
        # rates, not counts: 19 of 35 against 20 of 37 is within one reply
        ok = {"end": dict(judged=37, both_pass=20), "pause": dict(judged=35, both_pass=19)}
        self.assertIn("goal row's arm is **pause**", fr.render(s, l, c, w, ok))

    def test_a_median_that_passes_with_a_tail_that_fails_keeps_end(self):
        # Reviewer 1's case: 34 clips 150 ms faster, 6 clips 800 ms slower
        s, l, c, w = inputs(pause_requests=2)
        w["rows"] = word_rows([-150] * 34 + [800] * 6)
        text = fr.render(s, l, c, w, None)
        self.assertIn("goal row's arm is **end**", text)
        self.assertIn("pause saves 150 ms at the median", text)
        self.assertIn("90th-percentile slowdown is 800 ms", text)
        # the same median with a tail inside 200 ms still lets pause win
        w["rows"] = word_rows([-150] * 34 + [150] * 6)
        self.assertIn("goal row's arm is **pause**", fr.render(s, l, c, w, None))

    def test_an_even_count_uses_the_tables_median_and_none_judged_keeps_end(self):
        # Reviewer 1's case: 20 clips 90 ms faster, 20 clips 110 ms faster.
        # The table's nearest-rank median of end - pause is 90, under 100.
        s, l, c, w = inputs(pause_requests=2)
        w["rows"] = word_rows([-90] * 20 + [-110] * 20)
        text = fr.render(s, l, c, w, None)
        self.assertIn("goal row's arm is **end**", text)
        self.assertIn("pause saves 90 ms at the median", text)
        w["rows"] = word_rows([-100] * 20 + [-110] * 20)
        self.assertIn("goal row's arm is **pause**", fr.render(s, l, c, w, None))
        none = {"end": dict(judged=0, both_pass=0), "pause": dict(judged=37, both_pass=20)}
        self.assertIn("no judged replies", fr.render(s, l, c, w, none))

    def test_a_sound_before_the_word_is_counted_apart_from_other_refusals(self):
        summary, ledger, cases, words = inputs(pause_requests=2)
        words["arms"]["pause"]["reasons"] = {"0": 33, "14": 4, "11": 2}
        text = fr.render(summary, ledger, cases, words, None)
        self.assertIn("pause 4 with a sound just before the word, 2 for other reasons", text)
        self.assertIn("off 0 with a sound just before the word, 0 for other reasons", text)

    def test_a_word_reader_that_read_nothing_leaves_it_to_the_speaker_events(self):
        summary, ledger, cases, words = inputs(pause_requests=2)
        for a in ARMS:
            words["arms"][a].update(timed=0, p50_ms=None, p90_ms=None, within_2200=0, reasons={"no_word_topics": 40})
        text = fr.render(summary, ledger, cases, words, None)
        self.assertIn("speaker event", text.splitlines()[0])
        self.assertIn("the speaker event decides", text)

    def test_the_run_without_exchange_names_its_measure_in_the_header_and_the_rule(self):
        summary, ledger, cases, _ = inputs(pause_requests=2)
        cases["measure"] = "first_answer_playout_from_stages"
        for a, v in (("off", 2800), ("end", 2400), ("pause", 2250)):
            cases["arms"][a]["last_voiced_to_first_sound"] = dict(timed=35, nearest_rank_p50_ms=v, p90_ms=v + 900)
            cases["arms"][a]["cued"] = 3
        text = fr.render(summary, ledger, cases, None, None)
        self.assertIn("the answer's first sound, a wait sound skipped median is", text.splitlines()[0])
        self.assertIn("on the speaker event: the answer's first sound, a wait sound skipped.", text)
        self.assertIn("The goal's measure is the answer's first sound", text)
        self.assertIn("pause 2,250 / 3,150 (35), 3 cued", text)

    def test_without_first_words_the_speaker_events_decide(self):
        s, l, c, _ = inputs(pause_requests=2)
        for r in c["rows"]:
            r["last_voiced_to_answer_start_ms"] = {"off": 2900, "end": 2450, "pause": 2300}[r["arm"]]
            r["clip"] = f"k{r['attempt'] % 40}"
        text = fr.render(s, l, c, None, None)
        self.assertIn("speaker event", text)
        self.assertIn("goal row's arm is **pause**", text)

if __name__ == "__main__":
    unittest.main()
