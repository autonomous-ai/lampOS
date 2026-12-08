import base64
import json
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

import board
import capture
import report
import row


class KitTests(unittest.TestCase):
    def test_balanced_order_and_coverage(self):
        blocks = row.schedule()
        self.assertEqual([arm for arm, _ in blocks], ["off", "on", "on", "off"])
        self.assertEqual(blocks[0][1], blocks[1][1])
        self.assertEqual(blocks[2][1], blocks[3][1])
        for arm in ("on", "off"):
            cases = [p for a, plays in blocks if arm == a for p in plays]
            self.assertEqual(sorted(n for n, _ in cases), list(range(1, 51)))
            self.assertEqual(len({k for _, k in cases}), 15)

    def test_rejects_unknown_sequence_or_disk_digest(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            mock.patch.object(board, "UPDATE", Path(tmp)),
            mock.patch.object(board, "sha", return_value="wrong"),
        ):
            for seq in (18439, 18572, 18533):
                (Path(tmp) / "state.json").write_text(
                    json.dumps({"installed": {"sequence": seq}})
                )
                with self.assertRaises(RuntimeError):
                    board.installed()

    def test_guard_refuses_restart_switch_or_other_config(self):
        good = {
            "voice": board.CANDIDATE,
            "flag": "on",
            "config": "v",
            "invocation": "x",
        }
        state = {"arm": "on", "baseline": {"config": "v"}, "invocation": "x"}
        with mock.patch.object(board, "guarded"):
            for field in good:
                with (
                    mock.patch.object(
                        board, "process", return_value={**good, field: "other"}
                    ),
                    self.assertRaises(RuntimeError),
                ):
                    board.check(state)

    def test_restore_retries_when_drop_already_removed(self):
        with tempfile.TemporaryDirectory() as tmp:
            state, drop = (Path(tmp) / k for k in ("state", "drop"))
            base = {"voice": "stable", "flag": None, "config": "v"}
            state.write_text(json.dumps({"seq": 18533, "baseline": base}))
            with (
                mock.patch.multiple(board, STATE=state, DROP=drop),
                mock.patch.object(
                    board,
                    "process",
                    side_effect=[{"voice": "trial"}, dict(**base, pid=2)],
                ),
                mock.patch.object(board, "installed", return_value=18533),
                mock.patch.object(board, "latest", return_value={"muted": False}),
                mock.patch.object(board, "timer_active", return_value=False),
                mock.patch.object(board, "command") as call,
            ):
                board.restore()
                self.assertIn(
                    mock.call("systemctl", "restart", board.UNIT), call.call_args_list
                )
                self.assertFalse(state.exists())

    def test_mute_and_empty_requires_known_faces(self):
        for faces, mute in [
            ({}, False),
            ({"faces": [{}]}, False),
            ({"faces": []}, True),
            ({"faces": []}, None),
        ]:
            with (
                mock.patch.object(
                    board, "latest", side_effect=[faces, {"muted": mute}]
                ),
                self.assertRaises(RuntimeError),
            ):
                board.empty_room()

    def test_fallbacks_and_missing_pairs_have_separate_counts(self):
        r = {
            "input": "complete_question",
            "qualifier": True,
            "verdicts": 1,
            "reason": "measured",
            "answer_ms": 1200,
        }
        records = {
            ("off", 1): r,
            ("on", 1): {**r, "answer_ms": 900},
            ("off", 2): r,
            ("on", 2): {
                "input": "possible_input_cutoff",
                "qualifier": True,
                "verdicts": 2,
                "reason": "multiple_verdicts",
            },
        }
        out = report.summary(records)
        self.assertEqual(
            out["matched"],
            {"n": 1, "off_ms": [1200] * 2, "on_ms": [900] * 2, "saving_ms": [300] * 2},
        )
        self.assertEqual(out["matched_qualifiers"]["new_suspected_splits"], 1)
        self.assertEqual(out["on"]["kept_unknown"], 2)

    def test_journal_absence_and_turn_identity(self):
        rows = [
            {
                "__MONOTONIC_TIMESTAMP": str(t),
                "MESSAGE": "lamp-voice second: request 12: " + msg,
            }
            for t, msg in [
                (1, "tools: calls=none prepared=n"),
                (10, "chat attempt=3 origin=prepared model=model"),
                (20, "tools: calls=none prepared=y"),
            ]
        ]
        with mock.patch(
            "subprocess.check_output",
            return_value=b"\n".join(json.dumps(r).encode() for r in rows),
        ):
            self.assertEqual(
                capture.journal("i", 0, 5),
                {"12": {"attempts": {"3": "prepared"}, "kept": True}},
            )

    def test_zip_to_acoustic_pair(self):
        import numpy as np
        from scipy.io import wavfile

        sys.path.insert(0, str(Path(__file__).resolve().parent / "scorer"))
        import score

        rng = np.random.default_rng(9216)
        ref = rng.integers(-4000, 4000, 16000, dtype=np.int16)
        pcm = rng.integers(-10, 10, 80000, dtype=np.int16)
        pcm[16000:32000] += ref
        pcm[48000:64000] += rng.integers(-4000, 4000, 16000, dtype=np.int16)

        def packet(topic, seq, payload):
            head = {
                "topic": topic,
                "boot": "a",
                "seq": seq,
                "at_us": seq * 20000,
                "source": "ears",
                "enc": "json+pcm",
            }
            return (
                json.dumps(
                    {"header": head, "payload_b64": base64.b64encode(payload).decode()}
                )
                + "\n"
            )

        audio = []
        for i, frame in enumerate(pcm.reshape(-1, 320)):
            meta = {
                "sequence": i,
                "sample_rate": 16000,
                "channels": 1,
                "sample_format": "S16LE",
            }
            audio.append(
                packet(
                    "mic1/audio",
                    i + 1,
                    json.dumps(meta).encode() + b"\n" + frame.tobytes(),
                )
            )
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            wavfile.write(root / "ask.wav", 16000, ref)
            for ask, expected in [
                ("What is two plus two?", "measured"),
                ("What is two?", "different_recognized_words"),
            ]:
                payloads = {
                    "turn": {"verdict": "answered"},
                    "exchange": {"first_answer_audio_ms": 900},
                    "heard": {"finished": True, "text": ask},
                    "said": {"finished": True, "text": "Four."},
                    "timing": {
                        "session_id": "abc",
                        "turn": 1,
                        "first_audio_us": 3000000,
                    },
                    "playout": {
                        "session_id": "abc",
                        "turn": 1,
                        "start_us": 3000000,
                        "end_us": 3020000,
                    },
                }
                with zipfile.ZipFile(root / "shot.zip", "w") as z:
                    for topic, body in payloads.items():
                        z.writestr(
                            "voice_" + topic + ".jsonl",
                            packet(
                                "voice/" + topic,
                                1,
                                json.dumps(dict(body, request=1)).encode(),
                            ),
                        )
                    z.writestr("mic1_audio.jsonl", "".join(audio))
                    z.writestr("counts.json", "{}")
                    z.writestr("coverage.json", json.dumps({"complete": True}))
                result = report.analyze(
                    root / "shot.zip",
                    {
                        "ask": "What is two plus two?",
                        "qualifier": False,
                        "answer": "four",
                    },
                    root / "ask.wav",
                    score,
                    lambda _: [("four", 0.12, 0.99)],
                )
                if expected == "measured":
                    self.assertEqual(result["reason"], "measured")
                    self.assertAlmostEqual(result["answer_ms"], 1000, delta=15)
                else:
                    self.assertIn(result["reason"], ["possible_input_cutoff", expected])
                    self.assertNotIn("answer_ms", result)

    def test_answer_form(self):
        self.assertTrue(report.first_answer(["it", "is", "froid"], "froid|froide"))
        self.assertFalse(
            report.first_answer(["let", "me", "check", "froid"], "froid|froide")
        )


if __name__ == "__main__":
    unittest.main()
