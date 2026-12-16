"""No real service manager or guest injection in these tests."""
import subprocess
import unittest
from unittest.mock import patch

import guest_matrix as matrix
import guest_targets as targets

CASE = "21233-forward-programs-power"
PIN = "a" * 64
NONCE = "b" * 32


class ProductTargets(unittest.TestCase):
    def test_selected_target_only(self):
        for stage in ("cut", "recover", "retry"):
            for legacy, renamed in (("active", "inactive"), ("inactive", "active"),
                                    ("inactive", "inactive"), ("active", "active"),
                                    ("activating", "active"), ("active", "failed")):
                with self.subTest(stage=stage, legacy=legacy, renamed=renamed):
                    switched = stage == "retry"
                    expected = ("inactive", "active") if switched else ("active", "inactive")
                    row = dict(stage=stage, legacy=legacy, renamed=renamed)
                    if (legacy, renamed) == expected:
                        targets.validate(row, stage, switched)
                    else:
                        with self.assertRaises(ValueError):
                            targets.validate(row, stage, switched)

    def test_incomplete_reversal_still_reports_darkness(self):
        response = subprocess.CompletedProcess([], 3, "inactive\ninactive\n")
        with patch.object(matrix.guest, "synthetic", return_value="lamp-f3a7"), \
                patch.object(matrix, "recovered", side_effect=ValueError("unfinished")), \
                patch.object(subprocess, "run", return_value=response) as run, \
                patch.object(matrix.cuts, "event") as event:
            with self.assertRaisesRegex(ValueError, "exactly"):
                matrix.inside("recover", CASE, PIN, NONCE)
            self.assertEqual(run.call_args.args[0],
                             ["systemctl", "is-active", "lampos.target", "pai.target"])
            event.assert_called_once_with("targets", stage="recover", legacy="inactive",
                                          renamed="inactive", **matrix.key(CASE, PIN, NONCE))

    def test_old_product_up_cannot_mask_failed_retry(self):
        response = subprocess.CompletedProcess([], 0, "active\ninactive\n")
        with patch.object(matrix.guest, "synthetic", return_value="lamp-f3a7"), \
                patch.object(matrix.guest_retry, "retry", side_effect=ValueError("unfinished")), \
                patch.object(subprocess, "run", return_value=response), \
                patch.object(matrix.cuts, "event") as event:
            with self.assertRaisesRegex(ValueError, "unfinished"):
                matrix.inside("retry", CASE, PIN, NONCE)
            self.assertEqual(event.call_args.args, ("targets",))
            self.assertEqual(event.call_args.kwargs["legacy"], "active")

    def test_reject_partial_and_replayed_observations(self):
        with patch.object(subprocess, "run", return_value=subprocess.CompletedProcess([], 0, "active\n")):
            with self.assertRaises(ValueError):
                targets.observe("recover", {})
        with self.assertRaises(ValueError):
            targets.validate(dict(stage="cut", legacy="active", renamed="inactive"), "recover", False)

    def test_power_observed_on_recovery_only(self):
        with patch.object(matrix.guest, "synthetic", return_value="lamp-f3a7"), \
                patch.object(matrix.cuts, "attempt"), patch.object(targets, "observe") as observe:
            matrix.inside("cut", CASE, PIN, NONCE)
            observe.assert_not_called()
            for fault in ("full", "damaged", "start"):
                case = CASE.replace("power", fault)
                matrix.inside("cut", case, PIN, NONCE)
                observe.assert_called_once_with("cut", matrix.key(case, PIN, NONCE))
                observe.reset_mock()
