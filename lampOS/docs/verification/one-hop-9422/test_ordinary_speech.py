import json
from pathlib import Path
import subprocess
import sys
import unittest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from ordinary_speech import project

BOOT = "1234" * 8
INV = "abcd" * 8
PREFIX = "lamp-voice second: request 7 ElevenLabs"
P1 = " piece 1: 12 chars, sent 2185 ms after the words were heard on a reused connection; its first audio byte 690 ms after it went"
P2 = " piece 2: 20 chars, sent 2205 ms after the words were heard on a new connection; its first audio byte 10 ms after it went"
END = ": 2 of 2 pieces began, 1 on a reused connection, 32 chars; the first piece's first audio byte 690 ms after it went, the slowest 690 ms"


def entry(suffix, tick, **updates):
    row = dict(_SYSTEMD_UNIT="lamp-voice.service", _BOOT_ID=BOOT, _SYSTEMD_INVOCATION_ID=INV,
               _PID="314", __MONOTONIC_TIMESTAMP=str(tick), MESSAGE=PREFIX + suffix)
    return json.dumps({**row, **updates})


def output(messages):
    return project([entry(s, i + 10) for i, s in enumerate(messages)], BOOT, INV)["rows"][0]


class OrdinarySpeech(unittest.TestCase):
    def test_provider_order_can_differ_from_text_order(self):
        row = output([P2, P1, END])
        self.assertEqual((row["basis"], row["ordinary_pieces"], row["piece1_journal_us"]), ("http", 2, 11))
        self.assertEqual((row["words_to_piece1_send_ms"], row["piece1_send_to_byte_ms"]), (2185, 690))
        self.assertEqual(output([P1.replace("a reused connection", "the speech socket opened 820 ms before"),
                                 P2, END])["basis"], "speech_socket")

    def test_missing_duplicated_fallback_and_unreconciled_marks_abstain(self):
        for messages in ([P2, END], [P1, P1, END], [END, P1, P2], [P1, P2, END, END],
                         [P1, P2, END.replace("1 on", "2 on")], [P1, P2, END.replace("32 chars", "31 chars")],
                         [P1, P2, END.replace("slowest 690", "slowest 689")],
                         [P1, P2, END.replace("byte 690", "byte 600")],
                         [P1, P2, END.replace("2 of 2", "2 of 3")],
                         [P1, " piece private data", P2, END]):
            with self.subTest(messages=messages):
                row = output(messages)
                self.assertEqual(row["basis"], "unresolved")
                self.assertNotIn("piece1_journal_us", row)
                self.assertNotIn("private", json.dumps(row))

    def test_separate_worker_or_invocation_never_completes_a_tally(self):
        entries = [entry(P1, 10), entry(P2, 15, _PID="315"), entry(END, 20),
                   entry(P2, 15, _SYSTEMD_INVOCATION_ID="e" * 32),
                   entry(P2, 15, _SYSTEMD_UNIT="something.service")]
        rows = project(entries, BOOT, INV)["rows"]
        self.assertEqual([r["basis"] for r in rows], ["unresolved", "unresolved"])
        self.assertEqual(project([entry(P1, 10), entry(P2, 10), entry(END, 11)], BOOT, INV)["rows"][0]["basis"],
                         "unresolved")

    def test_cli_excludes_other_routes_and_rejects_ambiguous_fields(self):
        args = [sys.executable, "-I", str(HERE / "ordinary_speech.py"), BOOT, INV]
        unrelated = entry("", 1, MESSAGE="lamp-voice second: request 7 one hop piece 1: private")
        data = "\n".join([unrelated, entry(P1, 1), entry(P2, 2), entry(END, 3)])
        result = subprocess.run(args, input=data, capture_output=True, text=True, check=True)
        rows = json.loads(result.stdout)["rows"]
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["basis"], "http")
        self.assertNotIn("private", result.stdout)
        data = '{"_PID":"314",' + data.splitlines()[-1][1:]
        refused = subprocess.run(args, input=data, capture_output=True, text=True)
        self.assertNotEqual(refused.returncode, 0)
        self.assertEqual(refused.stdout, "")


if __name__ == "__main__":
    unittest.main()
