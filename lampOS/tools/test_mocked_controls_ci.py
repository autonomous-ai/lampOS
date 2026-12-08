"""Ownership schedules are modeled: this suite must never spawn or signal."""
import importlib.util
import pathlib
import signal
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace as NS
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('runner', pathlib.Path(__file__).with_name('mocked_controls_ci.py'))
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)


def no_native_operations(event, args):
    if event in {'subprocess.Popen', 'os.kill', 'os.killpg', 'os.fork', 'socket.connect', 'socket.bind'}:
        raise AssertionError('native operation forbidden: ' + event)


sys.addaudithook(no_native_operations)


class OwnershipTests(unittest.TestCase):
    def test_handle_pins_old_generation_after_discovery(self):
        calls, closed = [], []
        # Descriptor71 belongs to the old owned process. Numeric201 is reused
        # by a foreign process after selection; descriptor signaling cannot hit it.
        old = {'session': 200, 'dead': False}
        numeric = {201: old}
        handles = {}
        api = NS(getsid=lambda pid: 99 if pid == 0 else numeric[pid]['session'],
                 pidfd_open=lambda pid: handles.setdefault(71, numeric[pid]) and 71,
                 close=closed.append)
        proc = NS(iterdir=lambda: [NS(name='201'), NS(name='self')])
        def send(fd, sig):
            calls.append((handles[fd], sig))
            if handles[fd]['dead']:
                raise ProcessLookupError()
        with patch.object(runner, 'os', api), patch.object(runner, 'pathlib', NS(Path=lambda _: proc)), \
             patch.object(runner, 'exited', side_effect=lambda fd: handles[fd]['dead']), \
             patch.object(runner, 'signal', NS(pidfd_send_signal=send)):
            selected = runner.session_handles(200)
            self.assertEqual(selected, [71])
            old['dead'] = True
            foreign = {'session': 300, 'dead': False}
            numeric[201] = foreign
            runner.send_handles(selected, signal.SIGTERM)
        self.assertEqual(closed, [71])
        self.assertTrue(all(process is old for process, _ in calls))
        self.assertFalse(any(process is foreign for process, _ in calls))

    def test_reuse_before_handle_open_is_rejected(self):
        closed = []
        sid_calls = iter([99, 200, 300])
        api = NS(getsid=lambda _: next(sid_calls), pidfd_open=lambda _: 72, close=closed.append)
        with patch.object(runner, 'os', api), \
             patch.object(runner, 'pathlib', NS(Path=lambda _: NS(iterdir=lambda: [NS(name='201')]))), \
             patch.object(runner, 'exited', return_value=False):
            self.assertEqual(runner.session_handles(200), [])
        self.assertEqual(closed, [72])

    def test_bad_sessions_never_scan(self):
        for sid in (0, 1, 99):
            with self.subTest(sid=sid), patch.object(runner, 'os', NS(getsid=lambda _: 99)), \
                 patch.object(runner, 'pathlib') as paths:
                with self.assertRaises(AssertionError):
                    runner.session_handles(sid)
                paths.Path.assert_not_called()

    def test_scan_error_closes_already_selected_handles(self):
        closed = []
        def sid(pid):
            if pid == 0: return 99
            if pid == 202: raise PermissionError('scan')
            return 200
        with patch.object(runner, 'os', NS(getsid=sid, pidfd_open=lambda _: 71, close=closed.append)), \
             patch.object(runner, 'pathlib', NS(Path=lambda _: NS(iterdir=lambda: [NS(name='201'), NS(name='202')]))), \
             patch.object(runner, 'exited', return_value=False):
            with self.assertRaises(PermissionError): runner.session_handles(200)
        self.assertEqual(closed, [71])

    def test_signal_failure_attempts_other_handles_and_closes_all(self):
        calls, closed = [], []
        def send(fd, sig):
            calls.append(fd)
            if fd == 71: raise PermissionError('signal')
        with patch.object(runner, 'signal', NS(pidfd_send_signal=send)), \
             patch.object(runner, 'os', NS(close=closed.append)):
            with self.assertRaises(ExceptionGroup): runner.send_handles([71, 72], signal.SIGKILL)
        self.assertEqual(calls, [71, 72]); self.assertEqual(closed, [71, 72])

    def test_cleanup_rescans_and_has_finite_deadline(self):
        now, sent = [0.0], []
        timer = NS(monotonic=lambda: now[0], sleep=lambda seconds: now.__setitem__(0, now[0]+seconds))
        with patch.object(runner, 'time', timer), patch.object(runner, 'session_handles', return_value=[71]), \
             patch.object(runner, 'send_handles', side_effect=lambda fds, sig: sent.append(sig)):
            with self.assertRaises(TimeoutError): runner.clean_session(200)
        self.assertEqual(sent[0], signal.SIGTERM)
        self.assertTrue(all(sig == signal.SIGKILL for sig in sent[1:]))
        self.assertLess(now[0], 3.3)

    def exercise_run(self, mode):
        state = NS(now=0.0, reaped=False, calls=[], handlers={}, statuses=0, cleanup=False)
        constants = dict(SIGTERM=signal.SIGTERM, SIGINT=signal.SIGINT,
                         SIGKILL=signal.SIGKILL, SIGCONT=signal.SIGCONT)
        def set_handler(sig, handler): state.handlers[sig] = handler
        def send(fd, sig):
            self.assertFalse(state.reaped, 'signaling after leader reap')
            state.calls.append(('signal', fd, sig))
        def wait(timeout):
            state.calls.append(('wait', timeout))
            if mode == 'reap_error': raise subprocess.TimeoutExpired('fake', timeout)
            state.reaped = True
            return 0
        child = NS(pid=200, kill=lambda: state.calls.append(('child-kill',)), wait=wait)
        def pidfd(pid):
            if mode == 'open_error': raise OSError('pidfd open')
            return 70
        def waitid(kind, pid, flags):
            self.assertTrue(flags & 16, 'must preserve waitable leader')
            state.calls.append(('observe', flags))
            if flags & 4:  # WSTOPPED bootstrap
                return NS(si_code=2 if mode != 'bootstrap' else 1, si_status=19)
            if mode in ('timeout', 'timeout_scan_error'): return None
            if mode == 'cancel':
                state.handlers[signal.SIGTERM](signal.SIGTERM, None)
                return None
            return NS(si_code=1, si_status=7 if mode == 'nonzero' else 0)
        def cleanup(sid):
            self.assertEqual(sid, 200)
            self.assertFalse(state.reaped, 'SID can be reused before cleanup')
            state.calls.append(('cleanup', sid)); state.cleanup = True
            if mode in ('scan_error', 'signal_error', 'timeout_scan_error'): raise PermissionError(mode)
            if mode == 'cancel_cleanup': state.handlers[signal.SIGTERM](signal.SIGTERM, None)
        api = NS(pidfd_open=pidfd, getsid=lambda _: 300 if mode == 'wrong_session' else 200,
                 waitid=waitid, P_PID=1, WSTOPPED=4, WEXITED=8, WNOHANG=2, WNOWAIT=16,
                 CLD_STOPPED=2, CLD_EXITED=1, close=lambda fd: state.calls.append(('close',fd)))
        sig = NS(**constants, getsignal=lambda _: 'original', signal=set_handler, pidfd_send_signal=send)
        with tempfile.TemporaryDirectory() as tmp, patch.object(runner, 'os', api), \
             patch.object(runner, 'signal', sig), patch.object(runner, 'subprocess', NS(Popen=lambda *a,**kw: child, STDOUT=subprocess.STDOUT)), \
             patch.object(runner, 'time', NS(monotonic=lambda: state.now, sleep=lambda t: setattr(state,'now',state.now+t))), \
             patch.object(runner, 'clean_session', side_effect=cleanup):
            if mode in ('normal', 'nonzero'):
                code = runner.run_suite(['fake'], {}, pathlib.Path(tmp)/'log', .2, 'bash')
                self.assertEqual(code, 7 if mode == 'nonzero' else 0)
            else:
                with self.assertRaises((AssertionError, OSError, BaseExceptionGroup, subprocess.TimeoutExpired)):
                    runner.run_suite(['fake'], {}, pathlib.Path(tmp)/'log', .2, 'bash')
        self.assertEqual(state.reaped, mode != 'reap_error', mode)
        self.assertEqual(state.handlers, {signal.SIGTERM:'original', signal.SIGINT:'original'})
        if mode == 'open_error': self.assertIn(('child-kill',), state.calls)
        else: self.assertIn(('signal',70,signal.SIGKILL), state.calls)
        if mode in ('wrong_session','bootstrap','open_error'): self.assertFalse(state.cleanup)
        else: self.assertTrue(state.cleanup)
        self.assertEqual(sum(c[0]=='wait' for c in state.calls),1)
        return state

    def test_normal_exit_pins_session_until_cleanup_and_then_reaps(self):
        self.exercise_run('normal')

    def test_nonzero_exit_preserved(self):
        self.exercise_run('nonzero')

    def test_timeouts_and_cleanup_failures_always_attempt_child_stop_and_reap(self):
        for mode in ('timeout','scan_error','signal_error','reap_error','timeout_scan_error'):
            with self.subTest(mode=mode): self.exercise_run(mode)

    def test_unverified_bootstrap_never_scans_a_session(self):
        for mode in ('wrong_session','bootstrap','open_error'):
            with self.subTest(mode=mode): self.exercise_run(mode)

    def test_sigterm_during_run_or_cleanup_never_returns_success(self):
        for mode in ('cancel','cancel_cleanup'):
            with self.subTest(mode=mode): self.exercise_run(mode)


class GateTests(unittest.TestCase):
    def test_each_suite_rejects_incomplete_or_changed_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            log = pathlib.Path(tmp)/'log'
            for name, count, terminal, _ in runner.SUITES:
                text = ''.join('ok: '+label+'\n' for label in runner.EXPECTED_NAMES[name])+terminal+'\n'
                log.write_text(text)
                self.assertEqual(runner.check_log(name,count,terminal,log),count)
                for bad in (text.replace('ok: ','lost: ',1), 'ok: extra\n'+text,
                            text.replace('ok: ','ok: renamed ',1), text.rsplit(terminal,1)[0],
                            text+'late\n', terminal+'\n'+text, 'FAIL injected\n'+text,
                            'SKIP absent\n'+text, 'optional branch skipped\n'+text, 'TODO\n'+text, ''):
                    with self.subTest(suite=name,bad=bad[:30]):
                        log.write_text(bad)
                        with self.assertRaises(AssertionError): runner.check_log(name,count,terminal,log)

    def test_summary_requires_all_successful_suites_in_order(self):
        rows = [dict(suite=n,exit=0,status='passed',named_assertions=c,expected=c,
                     deadline_s=s,elapsed_s=1,coverage='base only' if n=='air-trace' else 'mock suite')
                for n,c,t,s in runner.SUITES]
        runner.check_report(rows)
        for bad in (rows[:-1], rows+rows[:1], rows[::-1]):
            with self.assertRaises(AssertionError): runner.check_report(bad)
        for field,value in (('suite','live'),('exit',97),('status','skipped'),('named_assertions',0),
                            ('expected',0),('deadline_s',999),('elapsed_s',999),('coverage','full replay')):
            bad = [dict(row) for row in rows]; bad[0][field] = value
            with self.subTest(field=field), self.assertRaises(AssertionError): runner.check_report(bad)

    def test_missing_or_swallowed_external_call_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = pathlib.Path(tmp)/'guard'
            with self.assertRaises(AssertionError): runner.check_guard(p)
            p.write_text(''); runner.check_guard(p)
            p.write_text('ssh\n')
            with self.assertRaises(AssertionError): runner.check_guard(p)


if __name__ == '__main__':
    unittest.main()
