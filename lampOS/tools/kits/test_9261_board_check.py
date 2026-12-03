"""Host regression tests for the exact monitor embedded in the single-file dbda kit."""
import contextlib
import io
import json
import pathlib
import tempfile
import types
import unittest
from unittest import mock

kit = pathlib.Path(__file__).with_name("9261-board-check.sh").read_text()
monitor = types.ModuleType("capture_health")
exec(compile(kit.split("<<'HEALTH_PY'\n")[1].split("\nHEALTH_PY\n")[0], "capture_health", "exec"), monitor.__dict__)


class LiveMuteTest(unittest.TestCase):
    def test_live_bool_requires_a_fresh_voice_message_from_the_running_service(self):
        # Exercise the retained header/newline/payload layout used on dbda.
        status = kit.split("voice_status() {", 1)[1].split("<<'PY'\n", 1)[1].split("\nPY\n", 1)[0]
        with tempfile.TemporaryDirectory() as tmp:
            proc = pathlib.Path(tmp) / "proc"
            (proc / "17/task/17").mkdir(parents=True)
            (proc / "17/task/17/children").write_text("")
            (proc / "17/fd").mkdir()
            (proc / "17/cmdline").write_bytes(b"lamp-voice\0serve\0--microphone\0mic2\0")
            (proc / "sys/kernel/random").mkdir(parents=True)
            (proc / "sys/kernel/random/boot_id").write_text("current")
            latest = pathlib.Path(tmp) / "latest"
            source = compile(status.replace("/proc", str(proc)).replace("/run/lampos-bus/voice/mute/latest", str(latest)),
                             "voice_status", "exec")
            (proc / "17/task/19").mkdir()
            (proc / "17/task/19/children").write_text("42")
            (proc / "42/fd").mkdir(parents=True)
            (proc / "42/fd/5").symlink_to("/dev/snd/pcmC1D0c")
            header = dict(topic="voice/mute", type="lamp_msgs/VoiceMute", source="voice",
                          at_us=5_000_000, at_unix_ms=5_000, expires_ms=3000, kind="latest",
                          enc="json", boot="0123456789abcdef", seq=2)
            for fields, muted, expected in [
                    ({}, False, False), ({"clock": "current"}, True, True),
                    ({"at_us": 1_000_000}, True, None), ({"at_us": 6_000_000}, True, None),
                    ({"at_unix_ms": 1_000}, True, None), ({"clock": "other"}, True, None),
                    ({"source": "other"}, False, None), ({}, "false", None)]:
                with self.subTest(fields=fields, muted=muted):
                    latest.write_text(json.dumps(dict(header, **fields)) + "\n" + json.dumps({"muted": muted}))
                    out = io.StringIO()
                    with (mock.patch("sys.argv", ["kit", "17", "4000000"]),
                          mock.patch("time.monotonic_ns", return_value=5_300_000_000),
                          mock.patch("time.time_ns", return_value=5_300_000_000),
                          contextlib.redirect_stdout(out)):
                        exec(source, {})
                    result = json.loads(out.getvalue())
                    self.assertIs(result["software_muted"], expected)
                    self.assertEqual(result["capture_devices"], ["/dev/snd/pcmC1D0c"])


class CaptureHealthTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        monitor.SAMPLES = pathlib.Path(tmp.name) / "sessions"
        monitor.STALLS = pathlib.Path(tmp.name) / "stalls"
        monitor.STALLS.mkdir()
        self.session = "1" * 32
        directory = monitor.SAMPLES / self.session / "metadata"
        directory.mkdir(parents=True)
        self.events = directory / "events-0.jsonl"
        self.health = monitor.Health(1_000)
        self.health.ids.add(self.session)

    @staticmethod
    def fault(at, reason):
        return json.dumps({"kind": "capture_gap_closed", "details": {"closed_at_us": at, "reason": reason}})

    def test_fault_count_survives_partial_lines_and_metadata_rotation(self):
        earlier = self.fault(999, "XRun")
        first = self.fault(1_001, "XRun")
        second = self.fault(1_005, "PartialTimeout")
        self.events.write_text(earlier + "\n" + first + "\n" + second[:40])
        self.health.files(None)
        self.assertEqual(list(self.health.events.values()), ["XRun"])
        with self.events.open("a") as f:
            f.write(second[40:] + "\n")
        self.health.files(None)
        self.events.write_text(second + "\n" + self.fault(1_010, "XRun") + "\n")
        self.health.files(None)
        self.health.files(None)
        counts = self.health.report(2_000)["metadata_fault_events"]
        self.assertEqual((counts["XRun"], counts["PartialTimeout"]), (2, 1))

    def test_bounds_and_capture_backlog(self):
        def journal(at, msg):
            self.health.journal({"__MONOTONIC_TIMESTAMP": at, "_SYSTEMD_INVOCATION_ID": self.session,
                                 "MESSAGE": msg}, 2_000)
        gap = "lamp-voice: the microphone stalled 98 ms; 3 late frames dropped, listening again"
        journal(999, gap)
        journal(1_500, gap)
        journal(2_000, gap)
        backlog = {"kind": "reference_fault", "worker": "capture",
                   "details": {"at_us": 1_500, "reason": "reference_backlog"}}
        self.events.write_text(json.dumps(backlog) + "\n")
        self.health.files(2_000)
        report = self.health.report(2_000)
        self.assertEqual((report["read_gap_count"], report["late_frames_dropped"]), (1, 3))
        self.assertEqual(report["read_gap_wall_ms"]["maximum"], 98)
        self.assertEqual(report["metadata_fault_events"]["ReferenceBacklog"], 1)
        self.assertIsNone(report["capture_stage_cpu_pct"])

    def test_abort_is_per_fault_and_per_source_and_zero_at_ten_minutes(self):
        self.health.reasons["XRun"] = 1
        baseline = self.health.report(2_000)
        self.assertIsNone(monitor.abort(baseline, self.health.report(600_000_999)))
        self.assertIn("zero reported", monitor.abort(baseline, self.health.report(600_001_000)))
        self.health.stamped = 1
        self.assertIsNone(monitor.abort(baseline, self.health.report(600_001_000)))
        self.health.events[(self.session, 1_001, "XRun")] = "XRun"
        self.assertIn("metadata_fault_events", monitor.abort(baseline, self.health.report(2_000)))
        self.health.reasons["PartialTimeout"] = 1
        self.assertIn("PartialTimeout", monitor.abort(baseline, self.health.report(2_000)))


if __name__ == "__main__":
    unittest.main()
