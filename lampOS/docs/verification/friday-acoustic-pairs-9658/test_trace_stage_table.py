import json, os, subprocess, sys, tempfile, unittest
from pathlib import Path
BASE = Path(__file__).resolve().parent
sys.path.insert(0, str(BASE))
import c_stage_table as c  # noqa: E402
import trace_stage_table as t  # noqa: E402
import test_c_stage_table as tc  # noqa: E402

JOINER = os.environ.get("JOIN_TIMELINE")


@unittest.skipUnless(JOINER, "set JOIN_TIMELINE to join-timeline.mjs")
class TraceOnly(unittest.TestCase):
    def test_every_mark_lands_from_the_trace_alone(self):
        timed = [dict(play=n, request=n + 1) for n in range(2, 42)]
        eps, ks = tc.synthetic(timed)
        with tempfile.TemporaryDirectory() as d:
            e, k = Path(d, "e.tsv"), Path(d, "k.tsv")
            e.write_text(eps)
            k.write_text(ks)
            joined = json.loads(subprocess.check_output(["node", JOINER, "--json", "--holder-tsv", "-", str(e), str(k)]))
            with k.open() as source:
                phrases, _ = c.kinds(source)
        r = t.table(joined, phrases)
        self.assertEqual((r["replies"], r["skipped"]), (40, 0))
        m = r["marks_from_last_voiced"]
        self.assertEqual(m["line_end"]["p50_ms"], 500)
        for name, after in (("final_words", 300), ("chat_sent", 360), ("first_content", 900), ("first_phrase", 920), ("answer_packet", 1200)):
            self.assertEqual(m[name]["p50_ms"], 500 + after, name)


if __name__ == "__main__":
    unittest.main()
