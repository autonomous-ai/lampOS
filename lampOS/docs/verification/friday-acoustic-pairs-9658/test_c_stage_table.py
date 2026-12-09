"""Synthetic c trace through the real joiner, then the c stage table."""
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

BASE = Path(__file__).resolve().parent
sys.path.insert(0, str(BASE))
import c_stage_table as c  # noqa: E402

# The joiner is on second/9658-reversible-flush (tools/experience-eval/join-timeline.mjs).
JOINER = os.environ.get("JOIN_TIMELINE")
EP = "n id last_word_ms play_start_lamp play_end_lamp k session at_us at_lamp ms_after_last_word includes_silence_wait_ms basis probability silence_ms speech_ms last_block_host_read_us owner_turn flag".split()
KH = c.COLUMNS
# ms after the line end for each synthetic mark
AFTER = dict(final_words=300, decision=350, chat_sent=360, first_content=900, first_phrase=920, answer_packet=1200)


def tsv(header, rows):
    return "# synthetic\n" + "\n".join("\t".join(map(str, r)) for r in [header, *rows]) + "\n"


def synthetic(timed, drop=()):
    plays, events = [], []
    for i, q in enumerate(timed):
        n, req = q["play"], q["request"]
        session = f"s{n:07d}"
        wall = 10_000 + 30 * i
        end = 50_000_000 + 30_000_000 * i
        plays.append([n, "0001", 1000, wall, wall + 6, 1, session, end, wall + 2, 500, 400, "-", 0.9,
                      400, 900, end - 10_000, req, "match"])
        if n in drop:
            continue
        us = lambda name: end + AFTER[name] * 1000
        w = lambda name: round(wall + 2 + AFTER[name] / 1000, 3)
        events += [
            ["K", session, 0, us("decision"), w("decision"), "answer_stages",
             f"owner.turn={req} words_ms=300 decided_at_us={end}"],
            ["K", session, 0, us("final_words"), w("final_words"), "final_stt_words", f"turn={req}"],
            ["K", session, 0, us("chat_sent"), w("chat_sent"), "chat_sent", f"turn={req}"],
            ["K", session, 0, us("first_content"), w("first_content"), "first_answer_text", f"turn={req}"],
            ["K", session, 0, us("first_phrase"), w("first_phrase"), "transcript", f"turn={req} finished=false"],
            ["K", session, 0, us("answer_packet"), w("answer_packet"), "answer_first_audio", f"turn={req} spoken=true"],
        ]
    return tsv(EP, plays), tsv(KH, events)


@unittest.skipUnless(JOINER, "set JOIN_TIMELINE to join-timeline.mjs")
class StageTable(unittest.TestCase):
    def run_all(self, drop=()):
        raw = (BASE / "c-event-questions.json").read_bytes()
        timed = [r for r in json.loads(raw)["rows"] if r.get("whole") and r.get("answer_start_ms") is not None
                 and r.get("last_voiced_to_answer_start_ms") is not None]
        eps, ks = synthetic(timed, drop)
        with tempfile.TemporaryDirectory() as d:
            e, k = Path(d, "c-endpoints.tsv"), Path(d, "c-kinds.tsv")
            e.write_text(eps)
            k.write_text(ks)
            joined = json.loads(subprocess.check_output(
                ["node", JOINER, "--json", "--holder-tsv", "-", str(e), str(k)]))
            with k.open() as source:
                phrases, decided = c.kinds(source)
        archive = json.loads(raw)
        index = {r["play"]: i for i, r in enumerate(timed)}
        for r in archive["rows"]:
            if r["play"] in index:
                r["verdict_at_us"] = 50_000_000 + 30_000_000 * index[r["play"]] + AFTER["decision"] * 1000
        rerun = json.dumps(archive).encode()
        return c.table(raw, joined, phrases, decided, rerun), timed

    def test_every_mark_lands_on_the_question_clock(self):
        result, timed = self.run_all()
        self.assertEqual(result["reasons"], {"observed": 107})
        m = result["marks_from_last_voiced"]
        self.assertEqual(m["line_end"]["p50_ms"], 500)
        for name, after in AFTER.items():
            self.assertEqual((m[name]["n"], m[name]["p50_ms"]), (107, 500 + after), name)
        self.assertEqual(m["first_sound"]["p50_ms"], 3232.566)
        self.assertEqual(result["stages"]["final_words->decision"]["p50_ms"], 50)
        self.assertIn("first output phrase", c.markdown(result))

    def test_a_reply_without_trace_marks_is_named_not_guessed(self):
        first = None
        raw = json.loads((BASE / "c-event-questions.json").read_bytes())
        first = next(r["play"] for r in raw["rows"] if r.get("whole") and r.get("answer_start_ms") is not None
                     and r.get("last_voiced_to_answer_start_ms") is not None)
        result, _ = self.run_all(drop={first})
        self.assertEqual(result["reasons"]["observed"], 106)
        row = next(r for r in result["rows"] if r["play"] == first)
        self.assertNotEqual(row["reason"], "observed")

class Inputs(unittest.TestCase):
    def test_a_rerun_that_changes_any_archived_value_is_refused(self):
        raw = (BASE / "c-event-questions.json").read_bytes()
        archive = json.loads(raw)
        archive["rows"][0]["play"] += 1000
        with self.assertRaises(ValueError):
            c.table(raw, {"room_export_present": False, "replies": []}, {}, {}, json.dumps(archive).encode())

    def test_wrong_inputs_fail(self):
        with self.assertRaises(ValueError):
            c.table(b"{}", {"room_export_present": False, "replies": []}, {}, {})


if __name__ == "__main__":
    unittest.main()
