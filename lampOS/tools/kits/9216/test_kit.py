import base64
import io
import json
import os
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
            for seq in (18439, 18533, 18572):
                (Path(tmp) / "state.json").write_text(
                    json.dumps({"installed": {"sequence": seq}})
                )
                with self.assertRaises(RuntimeError):
                    board.installed()

    def test_promoted_sequence_and_voice_must_match_as_a_pair(self):
        with (
            tempfile.TemporaryDirectory() as tmp,
            mock.patch.object(board, "UPDATE", Path(tmp)),
        ):
            for sequence in (18533, 18572):
                (Path(tmp) / "state.json").write_text(
                    json.dumps({"installed": {"sequence": sequence}})
                )
                for digest in (
                    "4a1a95a02150a3289c16c5aaeae354ee9758b9dd63251ec220bdc0310590528c",
                    "8a4503426fe9485f5347939705f0f36860ccbe61942690cf4a740a35c466e70f",
                ):
                    with (
                        self.subTest(sequence=sequence, digest=digest),
                        mock.patch.object(board, "sha", return_value=digest),
                    ):
                        if sequence == 18572 and digest == board.STABLE[18572]:
                            self.assertEqual(board.installed(), 18572)
                        else:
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
            state.write_text(json.dumps({"seq": 18572, "baseline": base}))
            with (
                mock.patch.multiple(board, STATE=state, DROP=drop),
                mock.patch.object(
                    board,
                    "process",
                    side_effect=[{"voice": "trial"}, dict(**base, pid=2)],
                ),
                mock.patch.object(board, "installed", return_value=18572),
                mock.patch.object(board, "latest", return_value={"muted": False}),
                mock.patch.object(board, "timer_active", return_value=False),
                mock.patch.object(board, "command") as call,
            ):
                board.restore()
                self.assertIn(
                    mock.call("systemctl", "restart", board.UNIT), call.call_args_list
                )
                self.assertFalse(state.exists())
                with (
                    mock.patch.object(
                        board, "process", return_value=dict(**base, pid=2)
                    ),
                    mock.patch("builtins.print") as emitted,
                ):
                    board.restore()
                    self.assertTrue(json.loads(emitted.call_args.args[0])["restored"])
                with (
                    mock.patch.object(
                        board, "process", return_value=dict(**base, pid=3)
                    ),
                    self.assertRaises(RuntimeError),
                ):
                    board.restore()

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
            for ask, said, heard, expected in [
                ("What is two plus two?", "Four.", "four", "measured"),
                ("What is two plus two?", "4.", "four", "measured"),
                ("What is two plus two?", "4.", "-4.", "unverified_answer_words"),
                ("What is two plus two?", "4.", "4%", "unverified_answer_words"),
                ("What is two plus two?", " FOUR! ", "four", "measured"),
                ("What is two plus two?", "-4.", "four", "answer_form_unverified"),
                ("What is two plus two?", "4%", "four", "answer_form_unverified"),
                (
                    "What is two plus two?",
                    "The answer is four.",
                    "the answer is",
                    "answer_form_unverified",
                ),
                (
                    "What is two plus two?",
                    "Four is wrong. The answer is five.",
                    "four is wrong",
                    "answer_form_unverified",
                ),
                (
                    "What is two plus two?",
                    "Four.",
                    "four is wrong",
                    "unverified_answer_words",
                ),
                (
                    "What is two plus two?",
                    "Four.",
                    "the answer is",
                    "unverified_answer_words",
                ),
                ("What is two?", "Four.", "four", "different_recognized_words"),
            ]:
                payloads = {
                    "turn": {"verdict": "answered"},
                    "exchange": {"first_answer_audio_ms": 900},
                    "heard": {"finished": True, "text": ask},
                    "said": {"finished": True, "text": said},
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
                    z.writestr("binding.json", json.dumps({"pair": 1}))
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
                    lambda _, heard=heard: report.decoded_words(
                        [
                            (word, 0.12 + i * 0.15, 0.99)
                            for i, word in enumerate(heard.split())
                        ]
                    ),
                    {"pair": 1},
                )
                if expected == "measured":
                    self.assertEqual(result["reason"], "measured")
                    self.assertAlmostEqual(result["answer_ms"], 1000, delta=15)
                else:
                    self.assertIn(result["reason"], ["possible_input_cutoff", expected])
                    self.assertNotIn("answer_ms", result)

    def test_ledger_binds_arms_pair_and_restore(self):
        plan = [("off", [(1, "A0")]), ("on", [(1, "A0")])]
        events = []
        for b, (arm, _) in enumerate(plan):
            ident = {
                "voice": board.CANDIDATE,
                "flag": arm,
                "invocation": f"{1 + b:032x}",
                "config": "0" * 64,
            }
            events.extend(
                [
                    {"block": b, "arm": arm, "identity": ident},
                    {"block": b, "pair": 1, "key": "A0", "attempted": True},
                    {"block": b, "pair": 1, "completed": True},
                ]
            )
        restored = {
            "restore": {
                "restored": True,
                "sequence": 18572,
                "sha256": board.STABLE[18572],
            }
        }
        self.assertEqual(
            report.validate_run(events + [restored], plan)[1], {(0, 1), (1, 1)}
        )
        self.assertEqual(report.validate_run(events[:2] + [restored], plan)[1], set())
        for bad in [
            events,
            events + [{"restore": None}],
            events[:1] + events[2:] + [restored],
            events[:3] + [events[0]] + events[4:] + [restored],
            events[:3]
            + [{**events[3], "identity": {**events[3]["identity"], "config": "1" * 64}}]
            + events[4:]
            + [restored],
            events[:3]
            + [
                {
                    **events[3],
                    "identity": {
                        **events[3]["identity"],
                        "invocation": events[0]["identity"]["invocation"],
                    },
                }
            ]
            + events[4:]
            + [restored],
        ]:
            with self.assertRaises(ValueError):
                report.validate_run(bad, plan)

    def test_controller_records_partial_and_full_runs_and_restores(self):
        plan = [
            ("off", [(1, "A0")]),
            ("on", [(1, "A0")]),
            ("on", [(2, "A1")]),
            ("off", [(2, "A1")]),
        ]
        for stop in (False, True):
            with tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                home = root / "bin"
                home.mkdir()
                (home / "python").touch()
                out = root / "out"
                calls = []

                def operate(action, calls=calls):
                    calls.append(action)
                    if action == "restore":
                        return {
                            "restored": True,
                            "sequence": 18572,
                            "sha256": board.STABLE[18572],
                        }
                    if action in ("off", "on"):
                        return {
                            "flag": action,
                            "voice": board.CANDIDATE,
                            "invocation": f"{len(calls):032x}",
                            "config": "f" * 64,
                        }

                def shot(key, output, level, arm, invocation, pair, stop=stop):
                    if stop and arm == "on":
                        raise RuntimeError("capture interrupted")

                with (
                    mock.patch.dict(os.environ, ANSWER_VENV=tmp, ANSWER_MODEL=tmp),
                    mock.patch.object(row.sp, "run"),
                    mock.patch.object(row, "board", side_effect=operate),
                    mock.patch.object(row, "schedule", return_value=plan),
                    mock.patch.object(row, "one", side_effect=shot),
                    mock.patch.object(row.time, "time", return_value=row.END - 120),
                    mock.patch.object(
                        sys,
                        "argv",
                        [
                            "row.py",
                            "--out",
                            str(out),
                            "--level",
                            "0.5",
                            "--holder-confirmed-empty-and-quiet",
                        ],
                    ),
                ):
                    if stop:
                        with self.assertRaisesRegex(
                            RuntimeError, "capture interrupted"
                        ):
                            row.main()
                    else:
                        row.main()
                self.assertEqual(calls[-1], "restore")
                events = [
                    json.loads(line)
                    for line in (out / "events.jsonl").read_text().splitlines()
                ]
                self.assertEqual(
                    len(report.validate_run(events, plan)[1]), 1 if stop else 4
                )

    def test_zip_swapped_between_arms_or_plays(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "shot.zip"
            binding = {
                "pair": 1,
                "arm": "off",
                "invocation": "1" * 32,
                "key": "A0",
                "voice": board.CANDIDATE,
            }
            with zipfile.ZipFile(path, "w") as z:
                z.writestr("binding.json", json.dumps(binding))
            for field in binding:
                with self.assertRaisesRegex(ValueError, "does not belong"):
                    report.analyze(
                        path, {}, None, None, None, {**binding, field: "wrong"}
                    )

    def test_missing_qualifier_evidence_is_unknown(self):
        row = {
            "input": "complete_question",
            "qualifier": True,
            "verdicts": 1,
            "reason": "measured",
        }
        missing = {
            **row,
            "input": "unknown",
            "verdicts": 0,
            "reason": "incomplete_capture",
        }
        cut = {**row, "input": "possible_input_cutoff"}
        result = report.summary(
            {("off", 1): missing, ("on", 1): cut, ("off", 2): row, ("on", 2): missing}
        )
        self.assertEqual(
            result["matched_qualifiers"],
            {"n": 2, "classifiable": 0, "unknown": 2, "new_suspected_splits": 0},
        )

    def test_raw_answer_keeps_signs_units_and_operators(self):
        sys.path.insert(0, str(Path(__file__).resolve().parent / "scorer"))
        import score

        for raw in (
            "−4",
            "+4",
            "$4",
            "4°",
            "4²",
            "4/2",
            "4×1",
            "4.0",
            "4½",
            "4,000",
            "4 = 5",
            "four?",
            "4⁻",
        ):
            with self.subTest(raw=raw):
                self.assertIsNone(report.emitted_answer([raw], "four|4", score))
        self.assertEqual(
            report.emitted_answer([" 8 legs! "], "(?:eight|8)(?: legs)?", score),
            ["eight", "legs"],
        )
        self.assertEqual(
            report.emitted_answer(
                [" 11 in BASE 3. "], "(?:eleven|one one)(?: in base three)?", score
            ),
            ["eleven", "in", "base", "three"],
        )

    def test_room_decoder_preserves_raw_semantics_and_word_edges(self):
        for raw in ["-4.", "−4.", "4%", "4.0", "4²", "$4"]:
            self.assertEqual(report.decoded_words([(raw, 0.12, 0.95)]), [])
        self.assertEqual(
            report.decoded_words([(" 4", 0.12, 0.95), ("%", 0.4, 0.9)]), []
        )
        self.assertEqual(
            report.decoded_words([(" 8", 0.12, 0.95), (" legs.", 0.4, 0.9)]),
            [("8", 0.12, 0.95), ("legs", 0.4, 0.9)],
        )
        self.assertEqual(
            report.decoded_words([(" 4.", 0.12, 0.99)]), [("4", 0.12, 0.99)]
        )

    def test_raw_decoder_pipe_rejects_symbols_on_either_decode(self):
        import numpy as np

        child = mock.MagicMock()
        child.stdout = io.BytesIO(
            b'ready\n[[" -4.",0.12,0.99]]\n[[" 4%",0.12,0.99]]\n[[" Four.",0.12,0.99]]\n'
        )
        child.stdin = io.BytesIO()
        with (
            mock.patch.dict(os.environ, ANSWER_VENV="/fake", ANSWER_MODEL="/fake"),
            mock.patch.object(report.subprocess, "Popen") as popen,
        ):
            popen.return_value.__enter__.return_value = child
            with report.room_reader() as decode:
                chunk = np.zeros(320, dtype=np.int16)
                self.assertEqual(decode(chunk), [])
                self.assertEqual(decode(chunk), [])
                self.assertEqual(decode(chunk), [("four", 0.12, 0.99)])
            self.assertTrue(child.stdin.closed)

    def test_answer_form(self):
        self.assertFalse(report.first_answer(["four", "hundred"], "four|4"))
        self.assertFalse(report.first_answer(["four", "sorry", "five"], "four|4"))
        self.assertTrue(report.first_answer(["seven", "days"], "(?:seven|7)(?: days)?"))
        self.assertFalse(report.first_answer(["it", "is", "froid"], "froid|froide"))
        self.assertFalse(
            report.first_answer(["let", "me", "check", "froid"], "froid|froide")
        )


if __name__ == "__main__":
    unittest.main()
