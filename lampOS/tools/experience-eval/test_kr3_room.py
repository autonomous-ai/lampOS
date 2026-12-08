import base64
import json
import tempfile
import unittest
from pathlib import Path

import numpy as np
from scipy.io import wavfile

from kr3_room import RATE, audio_windows, score_audio


class RoomTests(unittest.TestCase):
    def test_native_capture_checks_source_epoch_and_both_sequences(self):
        def blocks(path, field, value):
            with open(path, "w") as stream:
                for i in range(3):
                    head = {
                        "topic": "mic1/audio",
                        "enc": "json+pcm",
                        "source": "ears",
                        "boot": "a",
                        "seq": i + 1,
                        "at_us": (i + 1) * 20000,
                    }
                    info = {
                        "sample_format": "S16LE",
                        "sample_rate": RATE,
                        "channels": 1,
                        "sequence": i,
                    }
                    if i == 1:
                        if field in head:
                            head[field] = value
                        else:
                            info[field] = value
                    data = json.dumps(info).encode() + b"\n" + bytes(640)
                    stream.write(
                        json.dumps(
                            {
                                "header": head,
                                "payload_b64": base64.b64encode(data).decode(),
                            }
                        )
                        + "\n"
                    )

        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "mic1_audio.jsonl"
            for field, value, expected in [
                ("seq", 2, None),
                ("sequence", 22, "capture_gap"),
                ("boot", "b", "capture_gap"),
                ("seq", 8, "capture_gap"),
                ("source", "voice", "unverified_room_source"),
            ]:
                blocks(path, field, value)
                result, origin, pcm = next(audio_windows(path, [(0, 60000)]))
                self.assertEqual(result, expected)
                self.assertEqual(origin, 0)
                self.assertEqual(len(pcm), 960 if expected is None else 0)

    def test_same_pcm_bounds_and_independent_word_check(self):
        rng = np.random.default_rng(860)
        ref = rng.integers(-4000, 4000, RATE, dtype=np.int16)
        mic = rng.integers(-10, 10, RATE * 5, dtype=np.int16)
        mic[RATE : 2 * RATE] += ref
        mic[3 * RATE : 4 * RATE] += rng.integers(-4000, 4000, RATE, dtype=np.int16)
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "question.wav"
            wavfile.write(path, RATE, ref)

            def score(token, when):
                return score_audio(
                    mic,
                    0,
                    path,
                    3_000_000,
                    lambda _: [(token, when, 0.99)],
                    lambda heard: heard == ["blue"],
                )

            self.assertAlmostEqual(score("blue", 0.12)["latency_ms"], 1000, delta=10)
            self.assertEqual(score("hmm", 0.12)["reason"], "unverified_answer_words")
            self.assertEqual(score("blue", 0.6)["reason"], "unverified_word_edge")

            # A 35 ms transient followed by a 465 ms gap fooled the whole-clip
            # decoder, which assigned the later answer to the transient.
            mic[3 * RATE + 560 : 3 * RATE + 8000] = 0
            self.assertEqual(score("blue", 0.12)["reason"], "detached_or_short_word")


class SegmentTests(unittest.TestCase):
    def setUp(self):
        from collections import defaultdict

        self.group = defaultdict(list)

        def put(topic, **body):
            self.group["voice/" + topic].append(({}, {"request": 4, **body}))

        put("turn", verdict="answered")
        put("heard", text="What color is the sky?", finished=True)
        put("exchange", first_answer_audio_ms=700, words_ms=150)
        put("timing", session_id="one", turn=5, first_audio_us=4_000_000)
        put("playout", session_id="one", turn=5, start_us=4_000_000, end_us=4_020_000)
        put("said", text="The sky ", finished=False)
        put("said", text="is blue.", finished=True)

    def test_multiple_sessions_requests_cues_and_interruptions_stay_out(self):
        from copy import deepcopy

        from score import attribution

        for topic, updates, expected in [
            ("playout", {"request": 6}, "unattributed_playout"),
            ("timing", {"session_id": "two"}, "ambiguous_session"),
            ("timing", {"event": "interrupted", "first_audio_us": None}, "interrupted"),
            ("turn", {}, "multiple_verdicts"),
        ]:
            with self.subTest(expected):
                group = deepcopy(self.group)
                body = {**group["voice/" + topic][0][1], **updates}
                group["voice/" + topic].append(({}, body))
                self.assertEqual(attribution(group)[0], expected)
        self.group["voice/exchange"][0][1]["cue_ms"] = 1500
        self.assertEqual(attribution(self.group)[0], "multiple_onsets_or_wait_cue")

    def test_request_and_reply_matching_including_streamed_prefix(self):
        from score import answer_prefix, attribution, question_receipt

        reason, (_, texts, _, _) = attribution(self.group)
        self.assertIsNone(reason)
        self.assertTrue(answer_prefix(["the", "sky", "is", "blue"], texts))
        self.assertTrue(answer_prefix(["it", "is", "10", "30"], ["It is ten thirty."]))
        self.assertFalse(answer_prefix(["it", "is", "2"], ["It is ten thirty."]))
        self.assertFalse(answer_prefix(["blue"], texts))
        self.assertFalse(
            answer_prefix(["sorry", "my", "thoughts"], ["Sorry, my thoughts are slow."])
        )
        self.assertEqual(
            question_receipt(self.group, "Hey Lamp, what color is the sky?"),
            "complete_question",
        )
        self.group["voice/heard"][0][1]["text"] = "what color"
        self.assertEqual(
            question_receipt(self.group, "what color is the sky?"),
            "possible_input_cutoff",
        )

    def test_nominal_segment_and_missing_room_keep_denominators(self):
        from score import run

        with tempfile.TemporaryDirectory() as d:
            kit = Path(d)
            (kit / "s0/bus").mkdir(parents=True)
            (kit / "live-playlist.tsv").write_text(
                "n\tid\tlabel\n1\t001\tcall\n2\t002\tnoncall\n3\t003\tcall\n"
            )
            (kit / "scripts.tsv").write_text(
                "n\tid\tlabel\tcohort\ttext\n1\t001\tcall\tquestion\tHey Lamp, when?\n3\t003\tcall\tshort\tHey Lamp stop\n"
            )
            (kit / "plays-s0.tsv").write_text(
                "n\tid\tstart_ns\tend_ns\tlamp_minus_mac_ns\tstate_at_start\tended\n1\t001\t1000000000\t2000000000\t20000000\tresting\twhole\n2\t002\t4000000000\t5000000000\t20000000\tresting\twhole\n"
            )
            result = run(kit, "s0", None)
            self.assertEqual((result["played"], result["unplayed"]), (2, 1))
            self.assertEqual(result["cohorts"], {"question": 1, "noncall": 1})
            self.assertEqual(result["reasons"], {"no_verdict": 1})
            self.assertIsNone(result["metrics"]["spoken_reply_ms"]["p50"])

    def test_cue_and_answer_require_separate_playout_bursts(self):
        from score import attribution

        self.group["voice/exchange"][0][1].update(
            cue_ms=1500, first_answer_audio_ms=2200
        )
        later = {
            **self.group["voice/playout"][0][1],
            "start_us": 4_700_000,
            "end_us": 4_720_000,
        }
        self.group["voice/playout"].append(({}, later))
        reason, (anchor, _, _, same_schedule) = attribution(self.group)
        self.assertIsNone(reason)
        self.assertEqual(anchor, 4_700_000)
        self.assertFalse(same_schedule)

    def test_semantic_subset_does_not_credit_unrelated_reply(self):
        from score import direct_answer

        self.assertTrue(direct_answer("Hey Lamp, what time is it?", "It's ten thirty."))
        self.assertFalse(direct_answer("What time is it?", "The sky is blue."))
        self.assertFalse(direct_answer("Tell me a story.", "I will tell you a story."))

    def test_frozen_script_forms_and_context_specific_openings(self):
        from score import answer_prefix, direct_answer, script_form

        for text in ["Okay, hey Lamp.", "Um, hey Lamp!"]:
            self.assertEqual(script_form(text)[0], "greeting_only")
        self.assertEqual(script_form("Hi Lamp, stop.")[0], "stop_or_cancel")
        self.assertEqual(
            script_form("What should I have for lunch?")[0], "open_request"
        )
        self.assertTrue(answer_prefix(["i'm", "here"], ["I'm here."], "Are you there?"))
        self.assertFalse(
            answer_prefix(["i'm", "here"], ["I'm here."], "What day is it?")
        )
        ask = "Hello Lamp, what is the capital of Australia?"
        self.assertTrue(direct_answer(ask, "The capital of Australia is Canberra."))
        self.assertFalse(direct_answer(ask, "The capital of Australia is Sydney."))
        self.assertFalse(direct_answer(ask, "Let me check. Canberra."))
        self.assertTrue(
            direct_answer("How do I say thank you in Vietnamese?", "Cảm ơn.")
        )
