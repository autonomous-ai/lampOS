"""Signal-free controls. Never execute supplied shell suites, cleanup or bwrap."""
import copy
from contextlib import ExitStack, redirect_stdout, nullcontext
import io
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import signal
import socket
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace as NS
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def forbidden(*args, **kwargs):
    raise AssertionError('native execution/signal/network forbidden in pure controls')


def audit(event, args):
    if event in {'subprocess.Popen', 'os.kill', 'os.killpg', 'os.fork', 'os.posix_spawn',
                 'os.exec', 'os.system', 'socket.connect', 'socket.bind', 'socket.getaddrinfo'}:
        forbidden()


sys.addaudithook(audit)


def load(name):
    spec = importlib.util.spec_from_file_location(name, HERE / (name + '.py'))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


runner = load('played_shell_ci')
gate = load('played_ci_gate')
policy = load('played_ci_policy')
MANIFEST = json.loads((HERE / 'played_ci_sources.json').read_text())
HASHES = {r['path']: r['sha256'] for r in MANIFEST['files']}


def good_receipt(root):
    rows = []
    for name in gate.NAMES:
        user, fixture = 'fixture', '/tmp/played-stand-in/tmp.example' if name == 'stand-in' else '/tmp/played-' + name
        raw = ('\n'.join(gate.expected_lines(name, user, fixture)) + '\n').encode()
        (root / (name + '.log')).write_bytes(raw)
        (root / (name + '.deny.log')).write_text('')
        calls = [{'tool': t, 'args': policy.QUERY, 'exit': 1} for t in policy.ORDER] if name == 'desk-kit' else []
        (root / (name + '.process.log')).write_text(''.join(json.dumps(c) + '\n' for c in calls))
        rows.append(dict(name=name, executed=True, exit_code=0, timed_out=False, cleanup_ok=True,
                         elapsed_s=1, nice=19, pools=2, fixture_user=user, fixture_root=fixture,
                         log_sha256=hashlib.sha256(raw).hexdigest()))
    (root / 'deny.log').write_text('')
    receipt = dict(schema=1, revision='a'*40, run_id='123', run_attempt='1',
                   execution_policy='played-linux-v1', platform='linux', source_unchanged=True,
                   source_before=HASHES, source_after=HASHES, parent_revision=runner.PARENT_REVISION,
                   runner_inputs={n: runner.sha(HERE / n) for n in runner.INPUTS}, suites=rows)
    return receipt


class PureControls(unittest.TestCase):
    def setUp(self):
        self.stack = ExitStack()
        self.addCleanup(self.stack.close)
        for module, names in [(subprocess, ('Popen', 'run', 'call', 'check_call', 'check_output')),
                              (os, ('kill', 'killpg', 'fork', 'system', 'posix_spawn', 'execv', 'execve', 'pidfd_open')),
                              (signal, ('signal', 'raise_signal', 'pidfd_send_signal')),
                              (socket, ('socket', 'create_connection', 'getaddrinfo'))]:
            for name in names:
                self.stack.enter_context(patch.object(module, name, forbidden, create=True))
        self.tmp = Path(self.stack.enter_context(tempfile.TemporaryDirectory())).resolve()

    def test_every_row_and_marker_is_mandatory_in_order(self):
        total = 0
        for name in gate.NAMES:
            lines = gate.expected_lines(name)
            total += sum(line.startswith('ok   ') for line in lines)
            text = '\n'.join(lines) + '\n'
            self.assertEqual(gate.check_log(name, text), gate.COUNTS[name])
            for i in range(len(lines)):
                corruptions = (lines[:i] + lines[i+1:], lines[:i] + [lines[i]] + lines[i:],
                               lines[:i] + [lines[i] + ' altered'] + lines[i+1:])
                for bad in corruptions:
                    with self.subTest(name=name, row=i), self.assertRaises(ValueError):
                        gate.check_log(name, '\n'.join(bad) + '\n')
                if i:
                    bad = list(lines); bad[i-1], bad[i] = bad[i], bad[i-1]
                    with self.assertRaises(ValueError): gate.check_log(name, '\n'.join(bad) + '\n')
            for bad in ('', text[:-1], text+text, text+'SKIP absent\n', text+'FAIL outer\n',
                        text+'unexpected diagnostic\n', text.replace('\n', '\r\n'), text+'\0\n'):
                with self.assertRaises(ValueError): gate.check_log(name, bad)
        self.assertEqual(total, 112)
        self.assertEqual(sum(len(gate.EXPECTED[n]) == 1 for n in gate.NAMES), 3)

    def verify(self, receipt):
        (self.tmp / 'execution.json').write_text(json.dumps(receipt))
        return gate.verify(str(self.tmp), 'a'*40, '123', '1')

    def test_receipt_success_and_all_envelope_fields(self):
        good = good_receipt(self.tmp)
        self.assertEqual(sum(r['assertion_rows'] for r in self.verify(good)), 112)
        for key in good:
            bad = copy.deepcopy(good); del bad[key]
            with self.subTest(missing=key), self.assertRaises((ValueError, KeyError)): self.verify(bad)
        for key, value in [('schema', True), ('schema', 2), ('revision', 'b'*40), ('run_id', '122'),
                           ('run_attempt', '2'), ('platform', 'darwin'), ('execution_policy', 'path-only'),
                           ('source_unchanged', False), ('source_before', {}), ('source_after', {}),
                           ('runner_inputs', {}), ('parent_revision', 'wrong'), ('extra', True)]:
            bad = copy.deepcopy(good); bad[key] = value
            with self.subTest(key=key), self.assertRaises(ValueError): self.verify(bad)
        for rows in (good['suites'][:-1], good['suites'][::-1], good['suites'] + good['suites'][:1],
                     [good['suites'][0]] * 6):
            bad = copy.deepcopy(good); bad['suites'] = rows
            with self.assertRaises(ValueError): self.verify(bad)
        with self.assertRaises(ValueError): gate.strict_json('{"schema":1,"schema":1}')

    def test_each_suite_receipt_field_is_required_and_typed(self):
        good = good_receipt(self.tmp)
        mutations = [('name', 'unknown'), ('exit_code', 1), ('exit_code', True), ('exit_code', '0'),
                     ('executed', False), ('executed', 1), ('cleanup_ok', False), ('timed_out', True),
                     ('elapsed_s', 0), ('elapsed_s', 181), ('elapsed_s', True), ('elapsed_s', float('inf')),
                     ('elapsed_s', float('nan')), ('nice', 0), ('nice', '19'), ('pools', 3), ('pools', True),
                     ('fixture_user', 'bad user'), ('fixture_root', '/'), ('fixture_root', '/tmp/foreign'), ('log_sha256', 'x'), ('extra', 1)]
        for i, name in enumerate(gate.NAMES):
            for key in good['suites'][i]:
                bad = copy.deepcopy(good); del bad['suites'][i][key]
                with self.subTest(name=name, missing=key), self.assertRaises((ValueError, KeyError)): self.verify(bad)
            for key, value in mutations:
                bad = copy.deepcopy(good); bad['suites'][i][key] = value
                with self.subTest(name=name, key=key, value=value), self.assertRaises(ValueError): self.verify(bad)

    def test_missing_symlink_dirty_canaries_and_logs(self):
        good = good_receipt(self.tmp)
        for name in ['deny.log'] + [n + suffix for n in gate.NAMES for suffix in ('.log', '.deny.log', '.process.log')]:
            path = self.tmp / name
            raw = path.read_bytes()
            path.unlink()
            with self.subTest(missing=name), self.assertRaises(ValueError): self.verify(good)
            target = self.tmp / 'target'; target.write_bytes(raw); path.symlink_to(target)
            with self.subTest(symlink=name), self.assertRaises(ValueError): self.verify(good)
            path.unlink(); path.write_bytes(b'bad\n')
            with self.subTest(corrupt=name), self.assertRaises(ValueError): self.verify(good)
            path.write_bytes(raw)

    def test_process_policy_exact_no_match_and_nothing_else(self):
        for tool in ('pgrep', 'pkill'):
            self.assertTrue(policy.decision(tool, policy.QUERY, 'desk-kit'))
            for args in ([], ['-f', '.*'], policy.QUERY + ['extra'], ['-9'] + policy.QUERY,
                         ['-f', policy.QUERY[1] + '-other'], ['-f', 'user-data-dir=/tmp/desk-kit-face-chrome']):
                self.assertFalse(policy.decision(tool, args, 'desk-kit'))
            for suite in ('stand-in', '', None): self.assertFalse(policy.decision(tool, policy.QUERY, suite))
        self.assertFalse(policy.decision('ssh', policy.QUERY, 'desk-kit'))
        text = ''.join(json.dumps({'tool': t, 'args': policy.QUERY, 'exit': 1})+'\n' for t in policy.ORDER)
        policy.check_calls('desk-kit', text)
        for bad in ('', text+text, text.replace('pkill', 'pgrep'), text.replace('"exit": 1', '"exit": 0'), text.replace('"exit": 1', '"exit": true')):
            with self.assertRaises(ValueError): policy.check_calls('desk-kit', bad)
        with self.assertRaises(ValueError): policy.check_calls('addon-say', text)
        # Execute only policy.main with file writes redirected, never a process.
        for tool, args, suite, code, log in [('pgrep', policy.QUERY, 'desk-kit', 1, 'process.log'),
                                             ('pkill', ['-9', '123'], 'desk-kit', 97, 'deny.log'),
                                             ('ssh', ['host'], 'addon-say', 97, 'deny.log')]:
            def opened(path, mode):
                self.assertIn(path, ('/policy/process.log', '/policy/deny.log'))
                return (self.tmp / Path(path).name).open(mode)
            with patch.object(policy, 'open', opened, create=True), patch.object(policy.sys, 'argv', ['/usr/bin/'+tool, *args]), \
                 patch.dict(os.environ, {'PLAYED_CI_SUITE': suite}, clear=True):
                self.assertEqual(policy.main(), code)
            self.assertTrue((self.tmp / log).stat().st_size)

    def test_readonly_minimal_boundary_and_no_native_process_tools(self):
        commands = {n: '/resolved/' + n for n in runner.REQUIRED + ['bwrap']}
        for name in gate.NAMES:
            with patch.object(runner.Path, 'is_dir', return_value=True):
                cmd = runner.sandbox_command(name, commands, Path('/frozen'), Path('/guard'),
                                             Path('/deny'), Path('/calls'), Path('/identity'))
            for flag in ('--unshare-user', '--unshare-ipc', '--unshare-pid', '--unshare-net',
                         '--unshare-uts', '--die-with-parent', '--clearenv', '--cap-drop', '--remount-ro'):
                self.assertIn(flag, cmd)
            self.assertNotIn('--new-session', cmd)
            self.assertNotIn('--unshare-all', cmd)
            self.assertNotIn('--unshare-user-try', cmd)
            self.assertNotIn('--share-net', cmd)
            mounts = [cmd[i+1:i+3] for i, x in enumerate(cmd) if x in ('--bind', '--ro-bind')]
            self.assertIn(['/frozen', '/src'], mounts)
            self.assertEqual([cmd[i+1:i+3] for i, x in enumerate(cmd) if x == '--bind'],
                             [['/deny', '/policy/deny.log'], ['/calls', '/policy/process.log']])
            for tool in ('ssh', 'say', 'afplay', 'osascript', 'pgrep', 'pkill'):
                self.assertIn(['/guard', '/usr/bin/'+tool], mounts)
            self.assertFalse(any(src in ('/home', '/etc', '/run', '/dev', '/usr', '/usr/bin', '/bin', '/') for src, _ in mounts))
            self.assertFalse(any(src.endswith(('/pgrep', '/pkill')) for src, _ in mounts))
            self.assertEqual(cmd[-5:], ['/usr/bin/nice', '-n', '19', '/usr/bin/bash', '/src/lampOS/tools/played/'+name+'-test.sh'])
            env = runner.suite_environment(name)
            self.assertTrue(all(env[k] == '2' for k in runner.POOLS))
            self.assertNotIn('LAMP_HOST', env); self.assertNotIn('SSH_AUTH_SOCK', env)
            self.assertNotIn('BASH_ENV', env); self.assertNotIn('PYTHONPATH', env)

    def test_stdin_is_devnull_and_restored_without_real_fd_changes(self):
        for fails in (False, True):
            events = []
            stream = NS(fileno=lambda: 71)
            class Opened:
                def __enter__(self): return stream
                def __exit__(self, *args): pass
            api = NS(dup=lambda fd: events.append(('dup', fd)) or 70,
                     dup2=lambda src, dst: events.append(('dup2', src, dst)),
                     close=lambda fd: events.append(('close', fd)), devnull='/dev/null')
            def opened(path, mode):
                self.assertEqual((path, mode), ('/dev/null', 'rb'))
                return Opened()
            with patch.object(runner, 'os', api), patch.object(runner, 'open', opened, create=True):
                try:
                    with runner.null_stdin():
                        self.assertEqual(events[-1], ('dup2', 71, 0))
                        if fails: raise RuntimeError('modeled suite error')
                except RuntimeError:
                    self.assertTrue(fails)
            self.assertEqual(events, [('dup', 0), ('dup2', 71, 0), ('dup2', 70, 0), ('close', 70)])

    def test_linux_precondition_fails_before_execution(self):
        with patch.object(runner.sys, 'platform', 'darwin'), patch.object(runner, 'load_parent') as parent:
            with self.assertRaisesRegex(ValueError, 'Linux required'):
                runner.run(ROOT, self.tmp/'evidence', 'a'*40, '123', '1')
            parent.assert_not_called()
        self.assertFalse((self.tmp/'evidence').exists())

    def test_linux_prerequisites_each_fail_closed(self):
        def exercise(change=None):
            affinity = [{0, 1, 2, 3}]
            api = NS(pidfd_open=forbidden, waitid=forbidden, WNOWAIT=1,
                     sched_getaffinity=lambda _: affinity[0],
                     sched_setaffinity=lambda _, cpus: affinity.__setitem__(0, set(cpus)),
                     getuid=lambda: 1000, getpriority=lambda *_: 19, PRIO_PROCESS=0)
            sig = NS(pidfd_send_signal=forbidden, getsignal=lambda _: 0, SIGCHLD=17, SIG_DFL=0)
            version = (3, 12)
            missing = None
            if change == 'root': api.getuid = lambda: 0
            if change == 'nice': api.getpriority = lambda *_: 0
            if change == 'child': sig.getsignal = lambda _: 1
            if change == 'pidfd': del api.pidfd_open
            if change == 'waitid': del api.waitid
            if change == 'wnowait': del api.WNOWAIT
            if change == 'signal': del sig.pidfd_send_signal
            if change == 'affinity': api.sched_setaffinity = lambda *_: None
            if change == 'empty_cpu': affinity[0] = set()
            if change == 'python': version = (3, 11)
            if change == 'bwrap': missing = 'bwrap'
            if change == 'zsh': missing = 'zsh'
            if change == 'shasum': missing = 'shasum'
            with patch.object(runner, 'os', api), patch.object(runner, 'signal', sig), \
                 patch.object(runner.sys, 'platform', 'linux'), patch.object(runner.sys, 'version_info', version), \
                 patch.object(runner.shutil, 'which', side_effect=lambda n, path: None if n == missing else '/usr/bin/'+n), \
                 patch.object(runner.Path, 'resolve', lambda p, **kw: Path(str(p).replace('/bin', '/usr/bin', 1)) if str(p) == '/bin' else Path('/usr/lib') if str(p) == '/lib' else p), \
                 patch.object(runner.Path, 'is_dir', return_value=change != 'perl'):
                return runner.prerequisites(), affinity[0]
        commands, affinity = exercise()
        self.assertEqual(affinity, {0, 1})
        self.assertIn('bwrap', commands)
        for failure in ('root','nice','child','pidfd','waitid','wnowait','signal','affinity',
                        'empty_cpu','python','bwrap','zsh','shasum','perl'):
            with self.subTest(failure=failure), self.assertRaises(ValueError): exercise(failure)

    def test_parent_and_all_source_hashes(self):
        self.assertEqual(runner.sha(HERE/'mocked_controls_ci.py'), runner.PARENT_SHA256)
        self.assertEqual(runner.source_hashes(ROOT, MANIFEST), HASHES)
        with patch.object(runner, 'sha', return_value='bad'):
            with self.assertRaises(ValueError): runner.load_parent()
        root = self.tmp/'source'
        for row in MANIFEST['files']:
            dest = root/row['path']; dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes((ROOT/row['path']).read_bytes()); dest.chmod(int(row['mode'], 8) & 0o777)
        self.assertEqual(runner.source_hashes(root, MANIFEST), HASHES)
        path = root/MANIFEST['files'][0]['path']; original = path.read_bytes()
        path.write_bytes(original+b'\n')
        with self.assertRaises(ValueError): runner.source_hashes(root, MANIFEST)
        path.write_bytes(original); path.chmod(0o644)
        with self.assertRaises(ValueError): runner.source_hashes(root, MANIFEST)
        path.unlink(); path.symlink_to(ROOT/MANIFEST['files'][0]['path'])
        with self.assertRaises(ValueError): runner.source_hashes(root, MANIFEST)

    def modeled_run(self, mode):
        parent = runner.load_parent()
        commands = {n:'/usr/bin/'+n for n in runner.REQUIRED+['bwrap']}
        seen = []
        def run_suite(command, env, log, seconds, bash):
            name = gate.NAMES[len(seen)]; seen.append(name)
            self.assertEqual(seconds, 180)
            self.assertEqual(env, {'LANG':'C', 'LC_ALL':'C'})
            user = runner.pwd.getpwuid(os.getuid()).pw_name
            fixture = '/tmp/played-stand-in/tmp.example' if name == 'stand-in' else '/tmp/played-'+name
            log.write_text('\n'.join(gate.expected_lines(name, user, fixture))+'\n')
            calls = [{'tool': t, 'args': policy.QUERY, 'exit':1} for t in policy.ORDER] if name == 'desk-kit' else []
            (log.parent/(name+'.process.log')).write_text(''.join(json.dumps(c)+'\n' for c in calls))
            if mode == 'timeout': raise TimeoutError('mock timeout')
            if mode == 'cleanup': raise RuntimeError('mock cleanup failure')
            if mode == 'cancel': raise InterruptedError('mock cancellation')
            if mode == 'group': raise ExceptionGroup('mock timeout and cleanup', [TimeoutError(), OSError()])
            if mode == 'deny': (log.parent/(name+'.deny.log')).write_text('ssh\n')
            if mode == 'transcript': log.write_text('all passed\n')
            return 7 if mode == 'nonzero' else 0
        evidence = self.tmp / ('evidence-'+mode)
        with patch.object(runner, 'prerequisites', return_value=commands), patch.object(runner, 'load_parent', return_value=parent), \
             patch.object(parent, 'run_suite', side_effect=run_suite), patch.object(runner, 'null_stdin', nullcontext), patch.object(runner.Path, 'is_dir', return_value=True), redirect_stdout(io.StringIO()):
            if mode == 'pass':
                runner.run(ROOT, evidence, 'a'*40, '123', '1')
            else:
                with self.assertRaises((ValueError, RuntimeError, OSError, ExceptionGroup)):
                    runner.run(ROOT, evidence, 'a'*40, '123', '1')
        receipt = json.loads((evidence/'execution.json').read_text())
        self.assertEqual(seen, list(gate.NAMES) if mode == 'pass' else [gate.NAMES[0]])
        self.assertEqual(receipt['suites'][0]['cleanup_ok'], mode in ('pass','deny','transcript','nonzero'))
        self.assertEqual(receipt['suites'][0]['timed_out'], mode in ('timeout','group'))
        self.assertEqual((evidence/'verified.json').exists(), mode == 'pass')
        return receipt

    def test_composition_six_success_receipts_only_from_parent_returns(self):
        self.modeled_run('pass')

    def test_exit_timeout_cleanup_cancellation_and_swallowed_denial_fail_closed(self):
        for mode in ('timeout','cleanup','cancel','group','deny','transcript','nonzero'):
            with self.subTest(mode=mode): self.modeled_run(mode)

    def test_standin_fixture_binding(self):
        good = '\n'.join(gate.expected_lines('stand-in', 'fixture', '/tmp/played-stand-in/tmp.123'))+'\n'
        self.assertEqual(runner.fixture_identity('stand-in', good, 'fixture'), ('fixture','/tmp/played-stand-in/tmp.123'))
        for bad in ('', good.replace('/tmp/played-stand-in/', '/elsewhere/')):
            with self.assertRaises(ValueError): runner.fixture_identity('stand-in', bad, 'fixture')


if __name__ == '__main__':
    unittest.main()
