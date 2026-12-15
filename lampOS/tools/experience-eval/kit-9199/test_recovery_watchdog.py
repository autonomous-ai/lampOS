"""Generated watchdog controls with synthetic reconciliation and no device."""
import hashlib
from pathlib import Path
import sys
import unittest

import test_deadman_bound as support
from test_recovery_state import snapshot


class RecoveryWatchdog(support.Deadman):
    def setUp(self):
        self.wrapper_pin = None
        self.ready_pin = None
        super().setUp()
        assets = self.sd/'recovery-assets'
        assets.mkdir(mode=0o700)
        receipts = self.sd/'receipts'
        receipts.mkdir(mode=0o700)
        (receipts/'generation').write_text('b'*32+'\n')
        self.control = self.w/'reconcile-mode'
        self.control.write_text('ok')
        self.wrapper = assets/'timer-generation.sh'
        helper = self.w/'reconcile.py'
        helper.write_text('import fcntl,os,pathlib,sys,time\n'
            f'root=pathlib.Path({str(self.w)!r})\n'
            'held=os.fstat(0); expected=(root/"run/ee9784-ab-putback.lock").stat()\n'
            'assert (held.st_dev,held.st_ino)==(expected.st_dev,expected.st_ino)\n'
            'fcntl.flock(0,fcntl.LOCK_EX|fcntl.LOCK_NB)\n'
            'assert sys.argv[1]=="restore-shared" and sys.argv[-1]=="b"*32\n'
            '(root/"var/lib/ee9784-ab/receipts/closed").touch()\n'
            'with (root/"reconcile-calls").open("a") as f: f.write("locked\\n")\n'
            'mode=(root/"reconcile-mode").read_text()\n'
            # A nested command can outlive the outer client's process group.
            # Finish this synthetic child within the test's observation window;
            # only retained failure, not whole-tree termination, is asserted.
            'if mode=="hang": time.sleep(2)\n'
            'if mode!="ok": sys.exit(3)\n'
            'print(\'{"code":0,"delivery":0,"due_unix_ms":0,"id":0,"revision":7,"state":2,"version":1}\')\n')
        self.wrapper.write_text(f'#!/bin/sh\nexec {sys.executable} {helper} "$@"\n')
        self.wrapper_pin = hashlib.sha256(self.wrapper.read_bytes()).hexdigest()
        self.ready_control = self.w/'ready-mode'
        self.ready_control.write_text('ok')
        ready = assets/'voice-ready.sh'
        ready.write_text('#!/bin/sh\n'
                        f'echo observed >>{self.w}/ready-calls\n'
                        f'[ "$(cat {self.ready_control})" = ok ] || exit 3\n'
                        'echo \'{"version":1,"ready":1,"code":0,"age_us":10,"span_us":100}\'\n')
        self.ready_pin = hashlib.sha256(ready.read_bytes()).hexdigest()
        (self.sd/'state-before.txt').write_text(snapshot())
        (self.sd/'state-observed.txt').write_text(snapshot())
        (self.sd/'state.sh').write_text(f'#!/bin/bash\ncat {self.sd}/state-observed.txt\n')
        (self.sd/'state-compare.sh').write_text((support.KIT/'lamp/state-compare.sh').read_text())
        (self.sd/'back.sh').write_text(self.generate('back'))

    def generate(self, name, arg=''):
        script = super().generate(name, arg)
        if self.wrapper_pin:
            script = script.replace('67bda2f6e2d5365bf0278f9889f2ab6060a9ea0af838700119aa78986efa83fb', self.wrapper_pin)
        if self.ready_pin:
            script = script.replace('fe379b395c742b809ce64555fb4185d8292a52b9688898b55236a242b52a52aa', self.ready_pin)
        script = script.replace('/usr/bin/systemctl', str(self.bin/'systemctl'))
        return script

    def test_reconciliation_finishes_before_stage_moves_aside(self):
        result, _ = self.run_script('back')
        self.assert_success(result)
        self.assertEqual((self.w/'reconcile-calls').read_text(), 'locked\n')
        receipts = list((self.w/'var/lib/ee9784-aside').glob('*/staged/recovery-attempt.*/timer-restored.json'))
        self.assertEqual(len(receipts), 1)
        self.assertIn('"state":2', receipts[0].read_text())
        ready = list((self.w/'var/lib/ee9784-aside').glob('*/staged/recovery-attempt.*/voice-ready.json'))
        self.assertEqual(len(ready), 1)
        self.assertIn('"ready":1', ready[0].read_text())

    def test_failed_reconciliation_keeps_watchdog_and_refuses_delayed_work(self):
        self.control.write_text('fail')
        (self.w/'now').write_text('1600')
        result, _ = self.run_script('watch')
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue(self.sd.exists())
        self.assertFalse((self.w/'timer-stopped').exists())
        self.assertTrue((self.sd/'receipts/closed').exists())
        self.assertTrue((self.w/'run/systemd/system/lamp-voice.service.d/zzzz-ee9784-ab.conf').exists())
        for script, arg in [('arm', 'B'), ('heartbeat', '1600')]:
            result, _ = self.run_script(script, arg)
            self.assertNotEqual(result.returncode, 0)
        self.control.write_text('ok')
        result, _ = self.run_script('watch')
        self.assert_success(result)
        self.assertTrue((self.w/'timer-stopped').exists())

    def test_reconciliation_timeout_is_incomplete(self):
        self.control.write_text('hang')
        (self.w/'now').write_text('1600')
        result, _ = self.run_script('watch', FAST_TIMEOUT='1')
        self.assertEqual(result.returncode, 124)
        self.assertTrue(self.sd.exists())
        self.assertFalse((self.w/'timer-stopped').exists())

    def test_wrong_wrapper_pin_never_runs_reconciliation(self):
        self.wrapper.write_text('#!/bin/sh\nexit 0\n')
        result, _ = self.run_script('back')
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((self.w/'reconcile-calls').exists())
        self.assertTrue(self.sd.exists())
        self.assert_closed_to_delayed_work()

    def test_missing_prepared_generation_retains_obligation(self):
        (self.sd/'receipts/generation').rename(self.sd/'receipts/generation-retained')
        result, _ = self.run_script('back')
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((self.w/'reconcile-calls').exists())
        self.assertTrue(self.sd.exists())
        self.assert_closed_to_delayed_work()

    def assert_closed_to_delayed_work(self):
        self.assertTrue((self.sd/'closing').exists())
        self.assertTrue((self.sd/'receipts/closed').exists())
        (self.w/'now').write_text('1600')
        for script, arg in [('arm', 'B'), ('heartbeat', '1500')]:
            result, _ = self.run_script(script, arg)
            self.assertNotEqual(result.returncode, 0)
        self.assertEqual((self.sd/'alive').stat().st_mtime, 1000)

    def test_missing_receipt_directory_still_closes_delayed_work(self):
        (self.sd/'receipts').rename(self.sd/'receipts-retained')
        result, _ = self.run_script('back')
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue((self.sd/'closing').exists())
        for script, arg in [('arm', 'B'), ('heartbeat', '1500')]:
            result, _ = self.run_script(script, arg)
            self.assertNotEqual(result.returncode, 0)

    def test_unprepared_stage_without_dropins_finishes_without_partial_assets(self):
        (self.sd/'receipts').rename(self.sd/'receipts-retained')
        for dropin in (self.w/'run/systemd/system').glob('*.service.d/zzzz-ee9784-ab.conf'):
            dropin.rename(dropin.with_suffix('.retained'))
        self.wrapper.rename(self.wrapper.with_suffix('.retained'))
        (self.sd/'recovery-assets/voice-ready.sh').rename(self.sd/'recovery-assets/voice-ready.retained')
        (self.w/'now').write_text('1600')
        result, _ = self.run_script('watch')
        self.assert_success(result)
        self.assertTrue((self.w/'timer-stopped').exists())
        self.assertFalse((self.w/'reconcile-calls').exists())
        self.assertFalse((self.w/'ready-calls').exists())
        staged = list((self.w/'var/lib/ee9784-aside').glob('*/staged'))
        self.assertEqual(len(staged), 1)
        self.assertTrue((staged[0]/'closing').exists())

    def test_non_directory_receipts_never_count_as_unprepared(self):
        (self.sd/'receipts').rename(self.sd/'receipts-retained')
        (self.sd/'receipts').write_text('preserve')
        result, _ = self.run_script('back')
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue(self.sd.exists())
        self.assertFalse((self.w/'reconcile-calls').exists())
        (self.sd/'receipts').rename(self.sd/'receipts-file-retained')
        (self.sd/'receipts').symlink_to(self.sd/'receipts-retained')
        result, _ = self.run_script('back')
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue(self.sd.exists())
        self.assertFalse((self.w/'reconcile-calls').exists())

    def test_missing_back_script_does_not_stop_watchdog(self):
        (self.sd/'back.sh').rename(self.sd/'back-retained.sh')
        result, _ = self.run_script('watch')
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((self.w/'timer-stopped').exists())

    def test_changed_saved_state_keeps_obligation_without_reverting_user_state(self):
        observed = snapshot().replace('"muted":false', '"muted":true')
        (self.sd/'state-observed.txt').write_text(observed)
        (self.w/'now').write_text('1600')
        result, _ = self.run_script('watch')
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((self.w/'timer-stopped').exists())
        self.assertEqual((self.sd/'state-observed.txt').read_text(), observed)
        self.assertTrue((self.sd/'state-before.txt').exists())

    def test_matching_incomplete_snapshots_never_release_stage(self):
        for name in ('state-before.txt', 'state-observed.txt'):
            (self.sd/name).write_text('build 19817\nSTATE-READ\n')
        result, _ = self.run_script('back')
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue(self.sd.exists())

    def test_input_not_ready_keeps_state_and_watchdog_then_retry_checks_again(self):
        self.ready_control.write_text('incomplete')
        (self.w/'now').write_text('1600')
        result, _ = self.run_script('watch')
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue(self.sd.exists())
        self.assertFalse((self.w/'timer-stopped').exists())
        self.ready_control.write_text('ok')
        result, _ = self.run_script('watch')
        self.assert_success(result)
        self.assertEqual((self.w/'ready-calls').read_text(), 'observed\nobserved\n')
        attempts = list((self.w/'var/lib/ee9784-aside').glob('*/staged/recovery-attempt.*'))
        self.assertEqual(len(attempts), 2)
        self.assertEqual(sum((path/'voice-ready.json').stat().st_size > 0 for path in attempts), 1)

    def test_wrong_readiness_wrapper_pin_never_observes_or_releases(self):
        (self.sd/'recovery-assets/voice-ready.sh').write_text('#!/bin/sh\nexit 0\n')
        result, _ = self.run_script('back')
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((self.w/'ready-calls').exists())
        self.assertTrue(self.sd.exists())

    def test_live_or_pending_manager_work_keeps_recovery_obligation(self):
        for mode in ('manager-active', 'manager-job'):
            result, _ = self.run_script('back', FAIL=mode)
            self.assertNotEqual(result.returncode, 0)
            self.assertTrue(self.sd.exists())
            self.assertFalse((self.w/'ready-calls').exists())

    def test_integrated_budget_and_manager_properties_are_explicit(self):
        source = support.SOURCE
        self.assertIn('DM_RESTORE_S=200', source)
        stage = self.generate('stage')
        self.assertIn('--service-type=oneshot', stage)
        self.assertIn('--property=TimeoutStartSec=120s', stage)  # Legacy fixture's budget.
        self.assertIn('--property=TimeoutStopSec=5s --property=KillMode=control-group', stage)
        self.assertEqual(600 + 30 + 1 + 200 + 5, 836)

    def test_attempt_limit_retains_evidence_and_refuses_more_work(self):
        for index in range(64):
            (self.sd/f'recovery-attempt.{index:08d}').mkdir()
        result, _ = self.run_script('back')
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue((self.sd/'closing').exists())
        self.assertEqual(len(list(self.sd.glob('recovery-attempt.*'))), 64)
        self.assertFalse((self.w/'reconcile-calls').exists())


# Inherited legacy tests belong to Deadman and run separately; this fixture uses
# the new ledger path and supplies only its own integration controls.
for name in unittest.defaultTestLoader.getTestCaseNames(support.Deadman):
    if name not in RecoveryWatchdog.__dict__:
        setattr(RecoveryWatchdog, name, None)

if __name__ == '__main__':
    unittest.main()
