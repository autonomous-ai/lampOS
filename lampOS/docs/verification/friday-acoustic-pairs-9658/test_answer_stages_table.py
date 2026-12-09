import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import answer_stages_table as t  # noqa: E402

EH = "n\tid\tlast_word_ms\tplay_start_lamp\tplay_end_lamp\tk\tsession\tat_us\tat_lamp\tms_after_last_word\tincludes_silence_wait_ms\tbasis\tprobability\tsilence_ms\tspeech_ms\tlast_block_host_read_us\towner_turn\tflag"
KH = "row\tsession\tslot\tat_us\twall\tkind\tfields"


class AnswerStages(unittest.TestCase):
    def test_offsets_pair_by_turn_and_decision_and_place_from_the_last_word(self):
        eps, ks = ["# merge", EH], [KH]
        for n in range(1, 21):
            at = 10_000_000 * n
            eps.append(f"{n}\t{n:04}\t900\t1\t2\t1\tabcd1234\t{at}\t3\t{700 + n}\t400\tmodel_complete\t0.9\t400\t900\t{at - 5}\t{n}\tmatch")
            ks.append(f"K\tabcd1234\t0\t{at + 2_000_000}\t3\tanswer_stages\tturn={n} from=line_end decided_at_us={at + 500} words_ms=300 chat_first_ms={1000 + n} first_answer_audio_ms={1400 + n}")
        eps.append(f"21\t0021\t900\t1\t2\t1\tabcd1234\t999\t3\t700\t400\tmodel_complete\t0.9\t400\t900\t1\t21\tmatch")
        eps.append(f"22\t0022\t900\t1\t2\t-\t-\t-\t-\t-\t-\t-\t-\t-\t-\t-\t-\tmissing")
        ks.append("K\tabcd1234\t0\t5\t3\tanswer_stages\tturn=3 from=line_end decided_at_us=99999999 words_ms=1")
        r = t.table(eps, ks)
        self.assertEqual((r["endpoints_matched"], r["paired"], r["unpaired"]), (21, 20, 1))
        self.assertEqual(r["line_end_to_chat_first"]["p50_ms"], 1010)
        self.assertEqual(r["last_word_to_chat_first"]["p50_ms"], 1720)
        self.assertEqual(r["final_words_to_chat_first"]["p50_ms"], 710)
        self.assertEqual(r["chat_first_to_first_answer_audio"]["p50_ms"], 400)
        self.assertEqual(r["end_wait_last_word_to_line_end"]["p90_ms"], 718)


if __name__ == "__main__":
    unittest.main()
