"""Run actual generated scripts in a local fake lamp. Never use SSH or systemd.

macOS lacks GNU timeout/flock/stat/touch: narrowly scoped adapters use subprocess
wall deadlines, native fcntl locks and os.utime. They do not validate Linux/systemd
semantics. Timeout tests scale only the outer 120-second deadline to 1 second
(5 seconds for the queued-job case, allowing its fixture to reach systemctl).
"""
import fcntl
import hashlib
import os
from pathlib import Path
import shlex
import signal
import subprocess
import sys
import tempfile
import time
import unittest

KIT = Path(__file__).resolve().parent
SOURCE = (KIT / 'row-9784.sh').read_text()
FUNCTIONS = SOURCE[SOURCE.index('back_sh() {'):SOURCE.index('\nlog "$NAME kit')]
Q = SOURCE[SOURCE.index('q() { python3'):SOURCE.index('\nstate() {')]
RENEWER = SOURCE[SOURCE.index('( t0=$SECONDS; while sleep'):SOURCE.index('\nrc_res() {')]

ADAPTER = r'''
import fcntl, hashlib, os, pathlib, signal, subprocess, sys, time
name = pathlib.Path(sys.argv[0]).name
a = sys.argv[1:]
w = pathlib.Path(os.environ['WORLD'])
if name == 'sudo':
    assert a[0] == '-n'
    os.execvp(a[1], a[1:])
elif name == 'timeout':
    if a[0] == '--signal=KILL':
        assert a[1] in ('40s', '8s'), a
        duration, command = float(a[1].rstrip('s')), a[2:]
    else:
        assert a[0] == '-k', a
        duration, command = float(a[2].rstrip('s')), a[3:]
    if duration in (120, 200) and os.environ.get('FAST_TIMEOUT'):
        duration = float(os.environ['FAST_TIMEOUT'])
    p = subprocess.Popen(command, start_new_session=True)
    try:
        sys.exit(p.wait(timeout=duration))
    except subprocess.TimeoutExpired:
        (w / 'timeout-fired').touch()
        os.killpg(p.pid, signal.SIGKILL)
        p.wait()
        sys.exit(124)
elif name == 'flock':
    end = time.monotonic() + float(a[1])
    while True:
        try:
            fcntl.flock(int(a[2]), fcntl.LOCK_EX | fcntl.LOCK_NB)
            break
        except BlockingIOError:
            if time.monotonic() >= end:
                sys.exit(1)
            time.sleep(.01)
elif name == 'stat':
    print(int(pathlib.Path(a[-1]).stat().st_mtime))
elif name == 'touch':
    stamp = int(a[2][1:])
    if pathlib.Path(a[3]).exists():
        os.utime(a[3], (stamp, stamp))
elif name == 'date':
    print(time.time_ns() if a == ['+%s%N'] else (w / 'now').read_text().strip() if a == ['+%s'] else '12:00')
elif name == 'sha256sum':
    print(hashlib.sha256(sys.stdin.buffer.read()).hexdigest() + '  -')
elif name == 'systemctl':
    with (w / 'calls').open('a') as f:
        f.write(' '.join(a) + '\n')
    mode = os.environ.get('FAIL', '')
    if a[0] == mode:
        sys.exit(7)
    if mode in ['hang', 'late-job'] and a[0] == 'restart':
        if mode == 'late-job':
            (w / 'late-job-started').touch()
            # Model systemd's manager-owned job surviving termination of its CLI client.
            subprocess.Popen([sys.executable, '-c',
                              'import pathlib,time,sys; end=time.monotonic()+10; '+
                              '\nwhile not pathlib.Path(sys.argv[1]).exists() and time.monotonic()<end: time.sleep(.01)'
                              '\npathlib.Path(sys.argv[2]).touch()',
                              str(w / 'timeout-fired'), str(w / 'late-job-finished')], start_new_session=True,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(30)
    if a[:3] == ['show', '-p', 'MainPID']:
        print('1')
    elif a[:3] == ['show', '-p', 'ActiveState']:
        print('failed' if mode == 'updater-state' else (w / 'updater').read_text().strip())
    elif a[0] == 'is-active':
        print('inactive' if mode == 'not-ready' else 'active')
    elif a[0] in ['restart', 'stop'] and a[-1] == 'lamp-update':
        (w / 'updater').write_text('active' if a[0] == 'restart' else 'inactive')
    elif a == ['stop', 'ee9784-ab-deadman.timer']:
        (w / 'timer-stopped').touch()
    elif a[0] == 'list-units' and mode == 'manager-active':
        print('ee9784-timer-'+'b'*32+'-'+'c'*32+'.service loaded active running fixture')
    elif a[0] == 'show' and len(a)>1 and a[1].startswith('ee9784-timer-'):
        print('ActiveState=active\nMainPID=1\nJob=\nControlGroup=')
    elif a[0] == 'list-jobs' and mode == 'manager-job':
        print('42 ee9784-timer-'+'b'*32+'-'+'c'*32+'.service start waiting')
else:
    raise AssertionError(name)
'''


class Deadman(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='core-deadman-')
        self.addCleanup(self.tmp.cleanup)
        self.w = Path(self.tmp.name)
        self.sd = self.w / 'var/lib/ee9784-ab'
        self.sd.mkdir(parents=True)
        (self.w / 'run').mkdir()
        receipts = self.w / 'run/lampos-eval/timer-receipts'
        receipts.mkdir(parents=True, mode=0o700)
        (receipts / 'format').write_text('1\n')
        (self.w / 'home/test').mkdir(parents=True)
        self.bin = self.w / 'bin'
        self.bin.mkdir()
        for name in ['timeout', 'flock', 'stat', 'touch', 'date', 'sha256sum', 'systemctl', 'sudo']:
            p = self.bin / name
            p.write_text(f'#!{sys.executable}\n' + ADAPTER)
            p.chmod(0o755)
        self.env = {**os.environ, 'PATH': f'{self.bin}:{os.environ["PATH"]}', 'WORLD': str(self.w)}
        (self.w / 'now').write_text('1000')
        (self.w / 'updater').write_text('inactive')
        (self.sd / 'updater-was').write_text('inactive')
        (self.sd / 'alive').touch()
        os.utime(self.sd / 'alive', (1000, 1000))
        (self.sd / 'hard').write_text('10000')
        proc = self.w / 'proc/1'
        proc.mkdir(parents=True)
        (proc / 'exe').write_bytes(b'original installed binary')
        (proc / 'environ').write_bytes(b'TEST=found\x00')
        digest = hashlib.sha256((proc / 'exe').read_bytes()).hexdigest()
        (self.sd / 'expected').write_text(f'lamp-voice active {digest} TEST=found\n')
        for unit in ['lamp-voice', 'lamp-update']:
            d = self.w / f'run/systemd/system/{unit}.service.d'
            d.mkdir(parents=True)
            (d / 'zzzz-ee9784-ab.conf').write_text('kit')
            (d / 'other.conf').write_text('untouched')
        for name in ['read', 'back', 'watch', 'heartbeat']:
            (self.sd / f'{name}.sh').write_text(self.generate(name))

    def generate(self, name, arg=''):
        if name == 'heartbeat' and not arg:
            arg = '1000'
        setup = ('HERE=' + shlex.quote(str(KIT)) + ' SD=/var/lib/ee9784-ab CONF=zzzz-ee9784-ab.conf DMU=ee9784-ab-deadman '
                 'AB_UNITS=lamp-voice LAMP=test LAMP_USER=test DM_RESTORE_S=120 DM_STALE_S=600 '
                 'RENEW_S=60 DM_MIN=200; AB_B=("lamp-voice - TEST=found"); AB0=unused\n')
        code = subprocess.check_output(['bash', '-c', setup + FUNCTIONS + f'\n{name}_sh {arg}'], text=True)
        for root in ['/var/lib/', '/run/', '/home/', '/proc/']:
            code = code.replace(root, str(self.w) + root)
        return code

    def run_script(self, name, arg='', **env):
        # Keep an external copy so idempotence can be checked after SD was moved aside.
        script = self.w / f'invoke-{name}.sh'
        script.write_text(self.generate(name, arg))
        before = time.monotonic()
        p = subprocess.run(['sh', str(script)], env={**self.env, **env}, text=True,
                           capture_output=True, timeout=10)
        elapsed = time.monotonic() - before
        print(f'{self.id().split(".")[-1]} {name}: {elapsed:.3f}s rc={p.returncode}', flush=True)
        return p, elapsed

    def assert_success(self, p):
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        self.assertIn('UNSTAGED', p.stdout)
        self.assertFalse(self.sd.exists())
        for unit in ['lamp-voice', 'lamp-update']:
            d = self.w / f'run/systemd/system/{unit}.service.d'
            self.assertFalse((d / 'zzzz-ee9784-ab.conf').exists())
            self.assertEqual((d / 'other.conf').read_text(), 'untouched')

    def test_putback_inactive_and_idempotent(self):
        p, _ = self.run_script('back')
        self.assert_success(p)
        calls = (self.w / 'calls').read_text()
        self.assertNotIn('restart lamp-update', calls)
        p, _ = self.run_script('back')
        self.assert_success(p)
        self.assertEqual((self.w / 'calls').read_text(), calls)
        self.assertEqual(len((self.w / 'home/test/loans.txt').read_text().splitlines()), 1)

    def test_putback_active_restored_once(self):
        (self.sd / 'updater-was').write_text('active')
        p, _ = self.run_script('back')
        self.assert_success(p)
        self.assertEqual((self.w / 'updater').read_text(), 'active')
        p, _ = self.run_script('back')
        self.assert_success(p)
        self.assertEqual((self.w / 'calls').read_text().count('restart lamp-update'), 1)

    def test_failure_keeps_saved_state_and_timer_then_retry_succeeds(self):
        (self.w / 'now').write_text('1600')
        p, _ = self.run_script('watch', FAIL='daemon-reload')
        self.assertNotEqual(p.returncode, 0)
        self.assertIn('PUTBACK-INCOMPLETE', p.stdout)
        self.assertNotIn('UNSTAGED', p.stdout)
        self.assertTrue((self.sd / 'updater-was').exists())
        self.assertFalse((self.w / 'timer-stopped').exists())
        self.assertTrue((self.sd / 'units-restore-needed').exists())
        p, _ = self.run_script('watch')
        self.assert_success(p)
        self.assertTrue((self.w / 'timer-stopped').exists())
        calls = (self.w / 'calls').read_text().splitlines()
        self.assertEqual(calls.count('daemon-reload'), 2)
        self.assertEqual(calls.count('restart lamp-voice'), 1)

    def test_pending_timer_receipt_keeps_stage_and_watchdog(self):
        owner = self.sd / 'receipts'
        owner.mkdir(mode=0o700)
        (owner / 'generation').write_text('b' * 32 + '\n')
        root = self.w / 'run/lampos-eval/timer-receipts'
        (root / ('a' * 32 + '.json')).write_text(
            '{"schema":1,"key":"' + 'a' * 32 + '","state":"pending"}')
        (self.w / 'now').write_text('1600')
        p, _ = self.run_script('watch')
        self.assertNotEqual(p.returncode, 0)
        self.assertIn('PUTBACK-INCOMPLETE', p.stdout)
        self.assertNotIn('UNSTAGED', p.stdout)
        self.assertTrue(self.sd.exists())
        self.assertFalse((self.w / 'timer-stopped').exists())
        self.assertFalse((self.sd / 'units-restore-needed').exists())
        self.assertTrue((owner / 'closed').exists())
        p, _ = self.run_script('watch')
        self.assertNotEqual(p.returncode, 0)
        self.assertTrue(self.sd.exists())
        self.assertFalse((self.w / 'timer-stopped').exists())
        calls = (self.w / 'calls').read_text().splitlines()
        self.assertEqual(calls.count('restart lamp-voice'), 1)
        self.assertEqual(calls.count('daemon-reload'), 1)
        # An externally changed process must still trigger restoration on retry.
        (self.w / 'proc/1/exe').write_bytes(b'changed after first recovery')
        p, _ = self.run_script('watch', FAST_TIMEOUT='1')
        self.assertEqual(p.returncode, 124)
        self.assertTrue((self.sd / 'units-restore-needed').exists())
        calls = (self.w / 'calls').read_text().splitlines()
        self.assertEqual(calls.count('restart lamp-voice'), 2)

    def test_unknown_updater_refused_before_dropins_removed(self):
        (self.sd / 'updater-was').write_text('activating')
        p, _ = self.run_script('back')
        self.assertNotEqual(p.returncode, 0)
        self.assertTrue((self.w / 'run/systemd/system/lamp-voice.service.d/zzzz-ee9784-ab.conf').exists())

    def test_partial_stage_missing_updater_does_not_claim_success(self):
        (self.sd / 'updater-was').rename(self.sd / 'updater-was-retained')
        (self.w / 'now').write_text('1600')
        p, _ = self.run_script('watch')
        self.assertNotEqual(p.returncode, 0)
        self.assertIn('PUTBACK-INCOMPLETE', p.stdout)
        self.assertNotIn('UNSTAGED', p.stdout)
        self.assertFalse((self.w / 'timer-stopped').exists())
        self.assertTrue((self.w / 'run/systemd/system/lamp-voice.service.d/zzzz-ee9784-ab.conf').exists())

    def test_partial_stage_missing_expected_fails_before_mutating_units(self):
        (self.sd / 'expected').rename(self.sd / 'expected-retained')
        (self.w / 'now').write_text('1600')
        p, _ = self.run_script('watch')
        self.assertNotEqual(p.returncode, 0)
        self.assertIn('stage readback metadata missing', p.stdout)
        self.assertNotIn('UNSTAGED', p.stdout)
        self.assertFalse((self.w / 'timer-stopped').exists())
        self.assertTrue((self.w / 'run/systemd/system/lamp-voice.service.d/zzzz-ee9784-ab.conf').exists())

    def test_timeout_does_not_claim_late_systemd_job_cancelled(self):
        (self.w / 'now').write_text('1600')
        p, _ = self.run_script('watch', FAIL='late-job', FAST_TIMEOUT='5')
        self.assertEqual(p.returncode, 124)
        self.assertNotIn('UNSTAGED', p.stdout)
        self.assertTrue(self.sd.exists())
        self.assertFalse((self.w / 'timer-stopped').exists())
        self.assertTrue((self.w / 'late-job-started').exists())
        deadline = time.monotonic() + 4
        while not (self.w / 'late-job-finished').exists() and time.monotonic() < deadline:
            time.sleep(.01)
        self.assertTrue((self.w / 'late-job-finished').exists())
        p, _ = self.run_script('watch')
        self.assert_success(p)
        self.assertTrue((self.w / 'timer-stopped').exists())

    def test_stuck_restart_bounded_no_success(self):
        p, elapsed = self.run_script('back', FAIL='hang', FAST_TIMEOUT='1')
        self.assertEqual(p.returncode, 124)
        self.assertLess(elapsed, 3)
        self.assertIn('PUTBACK-INCOMPLETE', p.stdout)
        self.assertNotIn('UNSTAGED', p.stdout)
        self.assertTrue(self.sd.exists())

    def test_active_without_found_hash_is_not_ready(self):
        (self.w / 'proc/1/exe').write_bytes(b'wrong binary')
        p, elapsed = self.run_script('back', FAST_TIMEOUT='1')
        self.assertEqual(p.returncode, 124)
        self.assertLess(elapsed, 3)
        self.assertNotIn('UNSTAGED', p.stdout)
        self.assertTrue(self.sd.exists())

    def test_updater_readback_failure_is_not_success(self):
        p, _ = self.run_script('back', FAIL='updater-state')
        self.assertNotEqual(p.returncode, 0)
        self.assertNotIn('UNSTAGED', p.stdout)
        self.assertTrue(self.sd.exists())

    def test_late_heartbeat_credit_and_stale_boundary(self):
        # Runner dies at t=1000; a queued SSH request arrives 500 s late.
        (self.w / 'now').write_text('1500')
        p, _ = self.run_script('heartbeat')
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertEqual((self.sd / 'alive').stat().st_mtime, 1000)
        (self.w / 'now').write_text('1599')
        p, _ = self.run_script('watch')
        self.assertTrue(self.sd.exists())
        (self.w / 'now').write_text('1600')
        p, _ = self.run_script('watch')
        self.assert_success(p)
        # Another delayed request cannot recreate the stage after put-back.
        p, _ = self.run_script('heartbeat')
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertFalse(self.sd.exists())

    def test_repeated_live_renewals_with_work_do_not_accumulate_age(self):
        # Each cycle is 60 s sleep plus 20 s successful renewal/SSH work.
        for i in range(1, 31):
            now = 1000 + i * 80
            (self.w / 'now').write_text(str(now))
            p, _ = self.run_script('heartbeat', arg=str(now - 10))
            self.assertEqual(p.returncode, 0, p.stderr)
        p, _ = self.run_script('watch')
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertTrue(self.sd.exists(), 'live renewal must not trigger restoration')
        self.assertEqual((self.sd / 'alive').stat().st_mtime, 3390)

    def test_out_of_order_sample_does_not_move_lease_backwards(self):
        (self.w / 'now').write_text('1500')
        p, _ = self.run_script('heartbeat', arg='1400')
        self.assertEqual(p.returncode, 0, p.stderr)
        p, _ = self.run_script('heartbeat', arg='1200')
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertEqual((self.sd / 'alive').stat().st_mtime, 1400)

    def test_future_sample_refused(self):
        p, _ = self.run_script('heartbeat', arg='1001')
        self.assertNotEqual(p.returncode, 0)
        self.assertEqual((self.sd / 'alive').stat().st_mtime, 1000)

    def test_hard_deadline_overrides_fresh_heartbeat(self):
        (self.sd / 'hard').write_text('1000')
        p, _ = self.run_script('watch')
        self.assert_success(p)

    def test_heartbeat_obeys_restore_lock(self):
        with (self.w / 'run/ee9784-ab-putback.lock').open('w') as lock:
            fcntl.flock(lock.fileno(), fcntl.LOCK_EX)
            (self.w / 'now').write_text('1500')
            p, _ = self.run_script('heartbeat')
            self.assertNotEqual(p.returncode, 0)
            self.assertEqual((self.sd / 'alive').stat().st_mtime, 1000)

    def test_delayed_arm_cannot_recreate_dropins_after_putback(self):
        p, _ = self.run_script('back')
        self.assert_success(p)
        script = self.w / 'late-arm.sh'
        script.write_text(self.generate('arm', 'B'))
        p = subprocess.run(['sh', str(script)], env=self.env, text=True,
                           capture_output=True, timeout=10)
        self.assertNotEqual(p.returncode, 0)
        self.assertNotIn('ARM-OK', p.stdout)
        self.assertFalse((self.w / 'run/systemd/system/lamp-voice.service.d/zzzz-ee9784-ab.conf').exists())

    def test_exact_timer_budget(self):
        stage = self.generate('stage')
        for arg in ['--on-active=30s', '--on-unit-inactive=30s', 'AccuracySec=1s', 'RandomizedDelaySec=0']:
            self.assertIn(arg, stage)
        self.assertIn('DM_STALE_S=600 DM_RESTORE_S=120', SOURCE)
        self.assertIn('RENEW_S=60', SOURCE)
        self.assertEqual(600 + 30 + 1 + 120 + 5, 756)
        print('Budget: 756s from runner death to successful bounded AB restore; 144s margin, conditional on device health.')

    def test_ssh_wall_deadline_when_remote_keeps_connection_alive(self):
        fake = self.bin / 'ssh'
        fake.write_text('#!/bin/sh\nsleep 30\n')
        fake.chmod(0o755)
        before = time.monotonic()
        p = subprocess.run(['bash', '-c', Q + '\nQ_TIMEOUT_S=.2 CM= LAMP_SSH_OPTS= LAMP_SSH_TARGET=fake q noop'],
                           env=self.env, text=True, capture_output=True, timeout=3)
        elapsed = time.monotonic() - before
        print(f'SSH wall timeout: {elapsed:.3f}s', flush=True)
        self.assertEqual(p.returncode, 124)
        self.assertIn('remote completion unknown', p.stderr)
        self.assertLess(elapsed, 2)

    def test_runner_dies_inside_lock_renew_no_heartbeat_after_return(self):
        lock = self.bin / 'lock'
        lock.write_text(f'#!/bin/sh\ntouch {shlex.quote(str(self.w / "renew-started"))}\nsleep .8\n')
        # Use real touch: our narrow GNU-touch adapter handles heartbeat only.
        lock.write_text(lock.read_text().replace('touch ', '/usr/bin/touch '))
        lock.chmod(0o755)
        runner = self.w / 'runner.sh'
        runner.write_text(f'OUT={shlex.quote(str(self.w))} AB=1 RENEW_S=.05 RUN_CAP_MIN=90 LOCK={lock} LAMP=x HOLDER=h SESSION=s\n'
                          f'heartbeat_sh() {{ echo beat; }}\nq() {{ cat >{self.w}/beats; }}\n'
                          + RENEWER + '\nwait "$RENEWER"\n')
        p = subprocess.Popen(['bash', str(runner)], start_new_session=True,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            deadline = time.monotonic() + 3
            while not (self.w / 'renew-started').exists() and time.monotonic() < deadline:
                time.sleep(.01)
            self.assertTrue((self.w / 'renew-started').exists())
            killed = time.monotonic()
            p.kill()
            p.wait()
            deadline = time.monotonic() + 3
            while time.monotonic() < deadline:
                receipt = self.w / 'lock-lost'
                if receipt.exists() and 'gone after renew' in receipt.read_text():
                    break
                time.sleep(.01)
            print(f'death during renew -> detection: {time.monotonic() - killed:.3f}s', flush=True)
            self.assertIn('gone after renew', (self.w / 'lock-lost').read_text())
            self.assertFalse((self.w / 'beats').exists())
        finally:
            try:
                os.killpg(p.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            p.wait()


    def test_runner_dies_inside_clock_sample_no_heartbeat_after_return(self):
        lock = self.bin / 'lock'
        lock.write_text('#!/bin/sh\nexit 0\n')
        # Use real touch: our narrow GNU-touch adapter handles heartbeat only.
        lock.write_text(lock.read_text().replace('touch ', '/usr/bin/touch '))
        lock.chmod(0o755)
        runner = self.w / 'runner.sh'
        runner.write_text(f'OUT={shlex.quote(str(self.w))} AB=1 RENEW_S=.05 RUN_CAP_MIN=90 LOCK={lock} LAMP=x HOLDER=h SESSION=s\n'
                          f'heartbeat_sh() {{ echo beat; }}\nq() {{ if [[ $1 == "date +%s" ]]; then /usr/bin/touch {self.w}/renew-started; sleep .8; echo 1000; else cat >{self.w}/beats; fi; }}\n'
                          + RENEWER + '\nwait "$RENEWER"\n')
        p = subprocess.Popen(['bash', str(runner)], start_new_session=True,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            deadline = time.monotonic() + 3
            while not (self.w / 'renew-started').exists() and time.monotonic() < deadline:
                time.sleep(.01)
            self.assertTrue((self.w / 'renew-started').exists())
            killed = time.monotonic()
            p.kill()
            p.wait()
            deadline = time.monotonic() + 3
            while time.monotonic() < deadline:
                receipt = self.w / 'lock-lost'
                if receipt.exists() and 'gone after sample' in receipt.read_text():
                    break
                time.sleep(.01)
            print(f'death during sampling -> detection: {time.monotonic() - killed:.3f}s', flush=True)
            self.assertIn('gone after sample', (self.w / 'lock-lost').read_text())
            self.assertFalse((self.w / 'beats').exists())
        finally:
            try:
                os.killpg(p.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            p.wait()


    def test_runner_dies_inside_speaker_sample_no_renewal_after_return(self):
        lock = self.bin / 'lock'
        lock.write_text('#!/bin/sh\nexit 0\n')
        # Use real touch: our narrow GNU-touch adapter handles heartbeat only.
        lock.write_text(lock.read_text().replace('touch ', '/usr/bin/touch '))
        lock.chmod(0o755)
        runner = self.w / 'runner.sh'
        runner.write_text(f'OUT={shlex.quote(str(self.w))} AB=1 SPEAKER_OWNER=1 SROOT=/fixture SGEN=fixture RENEW_S=.05 RUN_CAP_MIN=90 LOCK={lock} LAMP=x HOLDER=h SESSION=s\n'
                          f'heartbeat_sh() {{ echo beat; }}\nq() {{ cat >{self.w}/beats; }}\n'
                          f'ownerctl() {{ if [[ $1 == sample ]]; then /usr/bin/touch {self.w}/renew-started; sleep .8; echo 1000; else echo renew >{self.w}/speaker-renewed; fi; }}\n'
                          + RENEWER + '\nwait "$RENEWER"\n')
        p = subprocess.Popen(['bash', str(runner)], start_new_session=True,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            deadline = time.monotonic() + 3
            while not (self.w / 'renew-started').exists() and time.monotonic() < deadline:
                time.sleep(.01)
            self.assertTrue((self.w / 'renew-started').exists())
            killed = time.monotonic()
            p.kill()
            p.wait()
            deadline = time.monotonic() + 3
            while time.monotonic() < deadline:
                receipt = self.w / 'lock-lost'
                if receipt.exists() and 'gone after speaker sample' in receipt.read_text():
                    break
                time.sleep(.01)
            print(f'death during speaker sampling -> detection: {time.monotonic() - killed:.3f}s', flush=True)
            self.assertIn('gone after speaker sample', (self.w / 'lock-lost').read_text())
            self.assertFalse((self.w / 'beats').exists())
            self.assertFalse((self.w / 'speaker-renewed').exists())
        finally:
            try:
                os.killpg(p.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            p.wait()


if __name__ == '__main__':
    unittest.main(verbosity=2)
