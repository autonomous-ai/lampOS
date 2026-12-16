import contextlib
from datetime import datetime, timedelta, timezone
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import report
import smoke


PRODUCT = Path(__file__).resolve().parents[2] / "deploy/product"
PREFIX = smoke.prefix(PRODUCT)
NAME = f"{PREFIX}-npu.service"
RUNNING = dict(ActiveState="active", SubState="running", Result="success",
               MainPID="2958", InvocationID="first", NRestarts="0")


class Startup(unittest.TestCase):
    def test_rollout(self):
        first = datetime(2026, 12, 16, 1, tzinfo=timezone.utc)
        for stamp, seconds, required in (("", 900000, False), (first.isoformat(), 604799, False),
                                         (first.isoformat(), 604800, True)):
            for outcome in ("success", "failure", "cancelled", "skipped"):
                summary, log = io.StringIO(), io.StringIO()
                with contextlib.redirect_stdout(log):
                    code = report.report(outcome, stamp, first + timedelta(seconds=seconds), summary)
                self.assertEqual(code, int(required and outcome != "success"))
                self.assertIn(outcome, summary.getvalue())
                if outcome != "success":
                    self.assertIn("::error::" if required else "::warning::", log.getvalue())

    def test_inventory(self):
        live, once, sockets, excluded = smoke.inventory(PRODUCT)
        self.assertIn(NAME, live)
        self.assertIn(f"{PREFIX}-play.service", once)
        self.assertIn(f"{PREFIX}-apps-manage.socket", sockets)
        self.assertIn("ttyACM0", excluded[f"{PREFIX}-body.service"])
        self.assertIn("invocation ID", excluded[f"{PREFIX}-records.service"])
        self.assertTrue(all(excluded.values()))

    def test_renamed_inventory_and_protected_updater(self):
        with tempfile.TemporaryDirectory() as d:
            for path in PRODUCT.iterdir():
                name = path.name
                if name.startswith("lamp-") and not name.startswith("lamp-update"):
                    name = "pai-" + name.removeprefix("lamp-")
                (Path(d) / name).touch()
            live, once, sockets, excluded = smoke.inventory(Path(d))
            self.assertIn("pai-npu.service", live)
            self.assertIn("pai-play.service", once)
            self.assertIn("pai-apps-manage.socket", sockets)
            self.assertIn("lamp-update.service", live)
            self.assertIn("lamp-update-back.service", excluded)
            self.assertIn("lamp-update-apply.service", excluded)
            self.assertIn("pai-apps-manage@.service", excluded)
            (Path(d) / "lamp-npu.service").touch()
            with self.assertRaises(ValueError):
                smoke.inventory(Path(d))

    def test_renamed_paths(self):
        self.assertEqual(smoke.binary_path("pai-npu", "pai"), Path("/opt/pai/npu/current/pai-npu"))
        self.assertEqual(smoke.binary_path("lamp-update", "pai"), Path("/opt/lampOS/update/current/lamp-update"))
        self.assertEqual(smoke.UPDATE_KEY, Path("/etc/lampOS/update/key.pub"))
        for invalid in ("pai-update", "lamp-npu", "pai-../bad", "other"):
            with self.assertRaises(ValueError):
                smoke.binary_path(invalid, "pai")

    def test_inventory_drift(self):
        with tempfile.TemporaryDirectory() as d:
            for path in PRODUCT.iterdir():
                (Path(d) / path.name).touch()
            (Path(d) / "lamp-new.service").touch()
            with self.assertRaisesRegex(ValueError, "lamp-new"):
                smoke.inventory(Path(d))

    def test_live(self):
        self.assertTrue(smoke.healthy(NAME, RUNNING, RUNNING))
        for changed in (dict(ActiveState="failed"), dict(SubState="auto-restart"),
                        dict(NRestarts="1"), dict(MainPID="0"), dict(MainPID="2959"),
                        dict(InvocationID="second"), dict(Result="exit-code")):
            self.assertFalse(smoke.healthy(NAME, {**RUNNING, **changed}, RUNNING))
        self.assertFalse(smoke.healthy(NAME, {}, RUNNING))

    def test_socket(self):
        self.assertTrue(smoke.healthy("a.socket", dict(ActiveState="active",
                         SubState="listening", Result="success"), {}))
        self.assertFalse(smoke.healthy("a.socket", RUNNING, RUNNING))

    def test_oneshot_was_started(self):
        ok = dict(ConditionResult="yes", Result="success", NRestarts="0",
                  ExecMainCode="1", ExecMainStatus="0", ExecMainStartTimestampMonotonic="7")
        self.assertTrue(smoke.completed(ok))
        for key in ok:
            self.assertFalse(smoke.completed({**ok, key: "0" if ok[key] != "0" else "1"}))

    def test_monitor_keeps_transient_failure_and_checks_boundary(self):
        for failure in (None, 0, 2, 30):
            rows = [{NAME: RUNNING} for _ in range(31)]
            if failure is not None:
                rows[failure] = {NAME: dict(RUNNING, NRestarts="1")}
            with patch.object(smoke, "snapshot", side_effect=rows), \
                    patch.object(smoke.time, "monotonic", side_effect=[0, *range(31)]), \
                    patch.object(smoke.time, "sleep") as delay, contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(smoke.monitor([NAME]), set() if failure is None else {NAME})
                self.assertEqual(delay.call_count, 30)


if __name__ == "__main__":
    unittest.main()
