import hashlib
import json
import os
import shlex
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

BASE = Path(__file__).resolve().parent
sys.path.insert(0, str(BASE))
import friday_run  # noqa: E402

VOICE = hashlib.sha256(b"reviewed lamp-voice").hexdigest()
FAKE = [sys.executable, "-I", str(BASE / "fake_lamp.py")]
CONFIG = {
    "record_start": "touch {segment}/recording",
    "record_stop": "rm -f {segment}/recording",
    "record_stopped": "test -e {segment}/recording && echo running || echo stopped",
    "play": "cat {wav} > /dev/null",
}


class DryRun(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name)
        self.order_path = BASE / "friday-three-order.json"
        order = json.loads(self.order_path.read_bytes())
        inputs = {}
        for case in order:
            wav = self.dir / f"{case['clip']}.wav"
            wav.write_bytes(f"clip {case['clip']}".encode())
            inputs[case["clip"]] = dict(
                wav=str(wav), sha256=hashlib.sha256(wav.read_bytes()).hexdigest(), level=0.5
            )
        self.inputs = self.dir / "inputs.json"
        self.inputs.write_text(json.dumps(inputs))
        self.order = order
        # A stand-in for the holder's private guard: the fake lamp answers its commands.
        self.guard = self.dir / "guard_fri.py"
        self.guard.write_text("# stand-in\n")
        pin = patch.object(friday_run, "GUARD_SHA", hashlib.sha256(self.guard.read_bytes()).hexdigest())
        pin.start()
        self.addCleanup(pin.stop)

    def run_kit(self, name, config=CONFIG, fault="", last=None, order=None, extra=()):
        cfg = self.dir / f"{name}.json"
        cfg.write_text(json.dumps(config))
        state = self.dir / f"{name}-lamp"
        args = [str(order or self.order_path), str(self.inputs), str(cfg), VOICE,
                str(self.dir / name), "--ssh", shlex.join([*FAKE, str(state)]),
                "--rest", "0", "--capture", "0", "--settle", "0", "--ready-within", "5",
                "--last-start", str(last or 2**62), "--guard", str(self.guard), *extra]
        with patch.dict(os.environ, {"FAKE_FAULT": fault}):
            code = friday_run.main(args)
        summary = json.loads((self.dir / name / "summary.json").read_text())
        ledger = [json.loads(s) for s in (self.dir / name / "ledger.jsonl").read_text().splitlines()]
        calls = (state / "calls.log").read_text().splitlines() if (state / "calls.log").exists() else []
        return code, summary, ledger, calls, state

    def small(self, n):
        # n cases of the frozen order, accepted under a patched pin. The order runs
        # in blocks of one arm, so a short order takes one case from each of the
        # first n blocks (n <= 3), else whole blocks in order: it spans arms.
        blocks = sorted({c["block"] for c in self.order})
        if n <= 3:
            cases = [next(c for c in self.order if c["block"] == b) for b in blocks[:n]]
        else:
            cases = self.order[:n]
        order = self.dir / f"order-{n}.json"
        order.write_text(json.dumps(cases))
        digest = hashlib.sha256(order.read_bytes()).hexdigest()
        return order, patch.object(friday_run, "ORDER_SHA", digest)

    def test_full_frozen_order_plays_every_case_in_its_arm_and_restores(self):
        code, summary, ledger, calls, state = self.run_kit("full")
        self.assertEqual(code, 0)
        self.assertEqual(summary["product"], "PRODUCT RESTORED")
        self.assertEqual(summary["played"], {"off": 37, "end": 61, "pause": 61})
        self.assertEqual(summary["settings"]["cases"], {"end": 61, "off": 37, "pause": 61})
        self.assertEqual([r["attempt"] for r in ledger], list(range(1, 160)))
        self.assertTrue(all(r["played"] and r["recorder_stopped"] for r in ledger))
        self.assertTrue(all(r["endpoint_quiet_ms"] == [400] for r in ledger))
        self.assertTrue(all(r["answer_stages"] == [{"turn": 1, "decided_at_us": 4400000, "cue_ms": None,
                                                    "first_answer_audio_ms": 1400}] for r in ledger))
        self.assertTrue(all(r["chat_requests"] == [{"bytes": 23040, "messages": 4, "tools": 17, "answer_began_ms": 812}]
                            for r in ledger))
        self.assertTrue(all(r["speech_first"] == [{"connection": "reused", "first_audio_ms": 690}] for r in ledger))
        self.assertTrue(all(r["chat_usage"] == [{"first_ms": 900, "prompt_tokens": 2400, "cached_tokens": 2176}]
                            for r in ledger))
        self.assertTrue(all(r["routes"] == {"chat_near": 1, "fallback": 0, "early_begun": 1, "early_kept": 1, "early_dropped": 0, "speech_near": 0, "cued": 0} for r in ledger))
        self.assertEqual([r["arm"] for r in ledger], [c["arm"] for c in self.order])
        # 12 Dec: each block's stages are read again once the restore's restart has
        # written the voice's session files, before the stage folder goes.
        after = [json.loads(s) for s in (self.dir / "full" / "stages-after.jsonl").read_text().splitlines()]
        self.assertEqual([r["attempt"] for r in after], list(range(1, 160)))
        self.assertTrue(all(r["answer_stages"] == [{"turn": 1, "decided_at_us": 4400000, "cue_ms": None,
                                                    "first_answer_audio_ms": 1400}] for r in after))
        last_back = max(i for i, c in enumerate(calls) if "guard_fri.py back" in c)
        rereads = [i for i, c in enumerate(calls) if "case_stages.py" in c and i > last_back]
        cleanup = max(i for i, c in enumerate(calls) if c.startswith("rm -rf "))
        self.assertEqual(len(rereads), 52)
        self.assertLess(max(rereads), cleanup)
        self.assertFalse((state / "dropin.conf").exists())
        # One guarded restart a block, never a bare one; and one guarded restore.
        blocks = len({c["block"] for c in self.order})
        self.assertEqual(sum("guard_fri.py arm-env" in c for c in calls), blocks)
        self.assertEqual(blocks, 52)
        self.assertEqual(sum("guard_fri.py back --until" in c for c in calls), 1)
        self.assertFalse(any("systemctl restart" in c for c in calls))
        self.assertNotIn("PRIVATE", (self.dir / "full" / "cases" / "001-before.json").read_text())

    def test_present_dropin_changes_nothing(self):
        order, pin = self.small(3)
        with pin:
            code, summary, ledger, calls, state = self.run_kit("present", fault="dropin_present", order=order)
        self.assertEqual(code, 1)
        self.assertEqual(summary["product"], "PRODUCT UNCHANGED")
        self.assertEqual(len(calls), 1)
        self.assertTrue(all(not r["played"] for r in ledger))

    def test_faults_stop_and_restore(self):
        order, pin = self.small(12)  # four blocks: the fake lamp fails the fourth restart
        for fault, why in (
            ("restart_fails", "not active again"),
            ("wrong_binary", "not the reviewed build"),
            ("ignores_dropin", "arm was not observed"),
        ):
            with self.subTest(fault=fault), pin:
                code, summary, ledger, _, state = self.run_kit(fault, fault=fault, order=order)
                self.assertEqual(code, 1)
                self.assertIn(why, summary["outcome"])
                self.assertEqual(summary["product"], "PRODUCT RESTORED")
                self.assertFalse((state / "dropin.conf").exists())
                self.assertEqual(len(ledger), 12)

    def test_a_guard_hold_stops_the_run_and_restores_through_the_guard(self):
        order, pin = self.small(9)
        with pin:
            code, summary, ledger, calls, state = self.run_kit("guarded", fault="guard_hold", order=order)
        self.assertEqual(code, 1)
        self.assertIn("guard: GUARD HOLD: gate", summary["outcome"])
        self.assertEqual(summary["product"], "PRODUCT RESTORED")
        self.assertFalse((state / "dropin.conf").exists())
        played = [r for r in ledger if r["played"]]
        self.assertTrue(played and all(r["block"] in (1, 2) for r in played))

    def test_a_voice_that_dies_mid_block_stops_the_run_and_restores_through_the_guard(self):
        order, pin = self.small(6)
        with pin:
            code, summary, ledger, calls, state = self.run_kit("dies", fault="dies_mid_block", order=order)
        self.assertEqual(code, 1)
        self.assertIn("the voice went down or restarted itself", summary["outcome"])
        self.assertEqual(summary["product"], "PRODUCT RESTORED")
        self.assertEqual(sum("guard_fri.py back --until" in c for c in calls), 1)
        self.assertLess(sum(1 for r in ledger if r["played"]), 6)

    def test_a_pinned_guard_is_required(self):
        order, pin = self.small(3)
        self.guard.write_text("# changed\n")
        with pin:
            code, summary, ledger, calls, state = self.run_kit("unpinned", order=order)
        self.assertEqual(code, 1)
        self.assertIn("the guard is not the pinned one", summary["outcome"])
        self.assertFalse(any("guard_fri.py arm-env" in c for c in calls))

    def test_recorder_that_never_stops_ends_the_run_after_that_case(self):
        order, pin = self.small(6)
        config = dict(CONFIG, record_stopped="echo running")
        with pin:
            code, summary, ledger, _, _ = self.run_kit("recorder", config=config, order=order)
        self.assertEqual(code, 1)
        self.assertEqual(summary["outcome"], "RECORDER NOT STOPPED")
        self.assertEqual([r["played"] for r in ledger], [True] + [False] * 5)
        self.assertEqual(summary["product"], "PRODUCT RESTORED")

    def test_restore_that_leaves_the_dropin_is_reported(self):
        order, pin = self.small(2)
        with pin:
            code, summary, *_ = self.run_kit("keeps", fault="restore_keeps_dropin", order=order)
        self.assertEqual(code, 1)
        self.assertEqual(summary["product"], "PRODUCT NOT RESTORED")

    def test_last_start_leaves_the_tail_unplayed(self):
        order, pin = self.small(4)
        with pin:
            code, summary, ledger, *_ = self.run_kit("late", last=1, order=order)
        self.assertEqual([r["reason"] for r in ledger], ["after_last_start"] * 4)
        self.assertEqual(summary["product"], "PRODUCT RESTORED")

    def test_changed_clip_stops_with_the_recorder_stopped_and_the_case_interrupted(self):
        order, pin = self.small(3)
        Path(json.loads(self.inputs.read_text())[self.order[1]["clip"]]["wav"]).write_bytes(b"x")
        with pin:
            code, summary, ledger, *_ = self.run_kit("clip", order=order)
        self.assertEqual(code, 1)
        self.assertIn("changed", summary["outcome"])
        self.assertEqual([(r["played"], r["reason"]) for r in ledger],
                         [(True, None), (False, "interrupted"), (False, "not_reached")])
        self.assertEqual((ledger[1]["recorder_stopped"], ledger[1]["play_started"]), (True, False))
        self.assertFalse((self.dir / "clip" / "segments" / "002" / "recording").exists())
        self.assertEqual(summary["product"], "PRODUCT RESTORED")
        with self.assertRaises(SystemExit):
            friday_run.main([str(order), str(self.inputs), str(self.inputs), VOICE, str(self.dir / "o")])

    def test_an_unexpected_error_mid_case_is_no_complete_run(self):
        # The second clip's file vanishes: an OSError, not a Stop, after its recorder started.
        order, pin = self.small(3)
        Path(json.loads(self.inputs.read_text())[self.order[1]["clip"]]["wav"]).unlink()
        with pin, self.assertRaises(FileNotFoundError):
            self.run_kit("vanished", order=order)
        out = self.dir / "vanished"
        summary = json.loads((out / "summary.json").read_text())
        ledger = [json.loads(x) for x in (out / "ledger.jsonl").read_text().splitlines()]
        self.assertTrue(summary["outcome"].startswith("error: FileNotFoundError"))
        self.assertEqual(summary["product"], "PRODUCT RESTORED")
        self.assertEqual([r["reason"] for r in ledger], [None, "interrupted", "not_reached"])
        self.assertTrue(ledger[1]["recorder_stopped"])
        self.assertFalse((out / "segments" / "002" / "recording").exists())

    def test_rest_counts_from_the_previous_capture_and_settle_follows_the_restart(self):
        order, pin = self.small(4)
        with pin:
            code, _, ledger, *_ = self.run_kit(
                "paced", order=order, extra=("--rest", "3.0", "--capture", "0.3", "--settle", "0.4")
            )
        self.assertEqual(code, 0)
        starts = [r["play_start_ns"] for r in ledger]
        gaps = [(b - a) / 1e9 for a, b in zip(starts, starts[1:])]
        # capture 0.3 s + rest 3.0 s from its end: the rest is long enough to hold the
        # fake lamp's restart and reads even on a slow host (Reviewer 1, x86)
        self.assertTrue(all(3.3 <= g < 4.3 for g in gaps), gaps)

    def test_near_route_option_is_off_by_default_and_the_same_in_every_arm(self):
        for arm in ("off", "end", "pause"):
            self.assertNotIn("BASE_URL", friday_run.dropin(arm))
        near = {"chat": "https://near.example/api/v1/ai/v1/deepseek", "speech": "https://near.example/api/v1/ai"}
        texts = [friday_run.dropin(arm, near) for arm in ("off", "end", "pause")]
        for text in texts:
            self.assertIn("Environment=LAMP_SECOND_DEEPSEEK_BASE_URL=https://near.example/api/v1/ai/v1/deepseek", text)
            self.assertIn("Environment=LAMP_SECOND_SPEECH_BASE_URL=https://near.example/api/v1/ai", text)
        for bad in ("http://near.example", "https://", "https://near.example/a b", "https://x;rm -rf"):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                friday_run.dropin("end", {"chat": bad})
        order, pin = self.small(3)
        with pin:
            code, summary, ledger, calls, state = self.run_kit(
                "near", order=order, extra=("--near-chat-url", near["chat"]))
        self.assertEqual((code, summary["near_route"]), (0, ["chat"]))
        settings = [json.loads(p.read_text()) for p in sorted((self.dir / "near" / "cases").glob("*-before.json"))]
        self.assertEqual(len({r["other_config_sha256"] for r in settings}), 1)

    def test_a_failed_read_after_a_confirmed_stop_keeps_the_stop_in_the_row(self):
        order, pin = self.small(2)
        with pin:
            code, summary, ledger, *_ = self.run_kit("after-stop", fault="second_observe_fails", order=order)
        self.assertEqual(code, 1)
        self.assertEqual((ledger[0]["reason"], ledger[0]["recorder_stopped"]), ("interrupted", True))
        self.assertEqual(summary["product"], "PRODUCT RESTORED")

    def test_an_empty_endpoint_read_is_unread_not_none(self):
        order, pin = self.small(2)
        with pin:
            code, _, ledger, *_ = self.run_kit("no-endpoints", fault="no_endpoint_records", order=order)
        self.assertEqual(code, 0)
        self.assertTrue(all(r["played"] and r["endpoint_quiet_ms"] is None for r in ledger))

    def test_dropins_carry_exactly_each_arms_switches(self):
        self.assertEqual(friday_run.dropin("off"), "[Service]\nEnvironment=LAMP_SECOND_PREPARED=on\nEnvironment=LAMP_SECOND_STAGE_CLOCKS=on\n")
        self.assertIn("LAMP_SECOND_CHAT_HTTP_TAIL=on", friday_run.dropin("end"))
        self.assertIn("LAMP_SECOND_PAUSE_CHAT=end", friday_run.dropin("end"))
        self.assertNotIn("EARLY", friday_run.dropin("end"))
        self.assertIn("LAMP_SECOND_EARLY_FINALIZE=on", friday_run.dropin("pause"))
        self.assertIn("LAMP_SECOND_PAUSE_CHAT=on", friday_run.dropin("pause"))


if __name__ == "__main__":
    unittest.main()
