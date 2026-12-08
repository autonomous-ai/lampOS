"""Pure/mock probe controls: no native child, cleanup, signal or socket operations."""
import ast
import copy
from contextlib import ExitStack, nullcontext, redirect_stdout
import importlib.util
import io
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import tempfile
import time
from types import SimpleNamespace as NS
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parent


def forbidden(*args, **kwargs):
    raise AssertionError('native process/signal/network forbidden in pure controls')


def audit(event, args):
    if event in {'subprocess.Popen', 'os.kill', 'os.killpg', 'os.fork', 'os.posix_spawn',
                 'os.exec', 'os.system', 'socket.connect', 'socket.bind', 'socket.getaddrinfo'}:
        forbidden()


sys.addaudithook(audit)
spec = importlib.util.spec_from_file_location('native_probe', HERE / 'played_ci_native_probe.py')
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)
runner = probe.load_runner()


def rows():
    return [dict(host_pid=host, pid_namespace='pid:[222]', nspid=[host, inner],
                 status={'Uid': '1001 1001 1001 1001', 'Gid': '1002 1002 1002 1002', 'State': 'S (sleeping)'})
            for host, inner in ((900, 1), (901, 2), (902, 3))]


def readiness():
    return {'ready': True, 'pid': 2, 'child_namespace_pid': 3, 'namespaces': {'pid': 'pid:[222]'}}


class PureControls(unittest.TestCase):
    def setUp(self):
        self.stack = ExitStack()
        self.addCleanup(self.stack.close)
        for module, names in [(subprocess, ('Popen', 'run', 'call', 'check_call', 'check_output')),
                              (os, ('kill', 'killpg', 'fork', 'system', 'posix_spawn', 'execv', 'execve', 'pidfd_open', 'waitid')),
                              (signal, ('signal', 'raise_signal', 'pidfd_send_signal')),
                              (socket, ('socket', 'create_connection', 'getaddrinfo'))]:
            for name in names:
                self.stack.enter_context(patch.object(module, name, forbidden, create=True))
        self.tmp = Path(self.stack.enter_context(tempfile.TemporaryDirectory()))
        self.commands = {name: '/usr/bin/'+name for name in runner.REQUIRED+['bwrap']}

    def test_mac_refuses_before_diagnostics_or_parent(self):
        with patch.object(probe.sys, 'platform', 'darwin'), patch.object(probe, 'load_runner') as load:
            with self.assertRaisesRegex(ValueError, 'Linux required'):
                probe.run(self.tmp / 'evidence')
            load.assert_not_called()
        self.assertFalse((self.tmp / 'evidence').exists())

    def test_payload_and_child_compile_only(self):
        compile(probe.PAYLOAD, '<native-payload>', 'exec')
        compile(probe.CHILD, '<native-child>', 'exec')
        ast.parse(probe.PAYLOAD, feature_version=(3, 10))
        ast.parse(probe.CHILD, feature_version=(3, 10))

    def test_launch_parity_and_refusal_changes_only_source_bind(self):
        command = runner.sandbox_command('addon-say', self.commands, Path('/source'),
                        Path('/policy'), Path('/deny'), Path('/calls'), Path('/identity'))
        cut = command.index('--')
        positive = probe.probe_command(command, {}, 'normal', Path('/missing'))
        self.assertEqual(positive[:cut+4], command[:cut+4])
        wanted = json.loads(positive[-2])
        self.assertIn('/src', wanted['readonly'])
        self.assertIn('/usr/lib', wanted['readonly'])
        self.assertIn('/usr/bin/python3', wanted['readonly'])
        negative = probe.probe_command(command, {}, 'missing-bind', Path('/missing'))
        differences = [(a, b) for a, b in zip(positive[:cut+4], negative[:cut+4]) if a != b]
        self.assertEqual(differences, [('/source', '/missing')])
        self.assertEqual(negative[cut+1:cut+4], ['/usr/bin/nice', '-n', '19'])
        broken = command.copy(); broken[cut+3] = '0'
        with self.assertRaises(ValueError): probe.probe_command(broken, {}, 'normal', Path('/missing'))

    def test_exact_child_identity_not_count_or_numeric_pid(self):
        good = rows()
        chosen = probe.select_roles(good, readiness(), 1001, 1002)
        self.assertEqual(chosen['sleeping_child']['host_pid'], 902)
        for bad in (good[:-1], good + [good[-1]], [dict(r, pid_namespace='pid:[333]') for r in good]):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                probe.select_roles(bad, readiness(), 1001, 1002)
        for change in ('nspid', 'root', 'saved-root', 'gid', 'awake', 'same-inner-pid'):
            bad, ready = copy.deepcopy(good), readiness()
            if change == 'nspid': bad[-1]['nspid'] = [3]
            if change == 'root': bad[-1]['status']['Uid'] = '0 0 0 0'
            if change == 'saved-root': bad[-1]['status']['Uid'] = '1001 1001 0 1001'
            if change == 'gid': bad[-1]['status']['Gid'] = '1002 0 1002 1002'
            if change == 'awake': bad[-1]['status']['State'] = 'R (running)'
            if change == 'same-inner-pid': ready['child_namespace_pid'] = 2
            with self.subTest(change=change), self.assertRaises(ValueError):
                probe.select_roles(bad, ready, 1001, 1002)
        # Arbitrarily many launcher/foreign rows cannot replace the actual child.
        with self.assertRaises(ValueError):
            probe.select_roles(good[:-1] + [dict(good[-1], pid_namespace='pid:[444]')]*10,
                               readiness(), 1001, 1002)

    def test_capture_roles_reads_pinned_identities_and_rejects_exited_child(self):
        records = rows()
        def read(path):
            parts = str(path).split('/')
            if 'fdinfo' in parts:
                return 'Pid:\t' + str({10:900, 11:901, 12:902, 13:900}[int(parts[-1])]) + '\n'
            record = next(r for r in records if r['host_pid'] == int(parts[2]))
            if parts[-1] == 'status':
                return ''.join(k+': '+v+'\n' for k,v in record['status'].items()) + 'NSpid: '+' '.join(map(str,record['nspid']))+'\n'
            return '1001 1001 1\n'
        with patch.object(probe.Path, 'read_text', read), \
             patch.object(probe.os, 'readlink', return_value='pid:[222]'):
            selected = probe.capture_roles(NS(exited=lambda fd: False), [10,11,12,13], readiness(), 1001, 1002)
            self.assertEqual(selected['sleeping_child']['host_pid'], 902)
            with self.assertRaises(ValueError):
                probe.capture_roles(NS(exited=lambda fd: fd == 12), [10,11,12], readiness(), 1001, 1002)
            seen = []
            def exits_during_read(fd):
                seen.append(fd)
                return fd == 12 and seen.count(fd) == 2
            with self.assertRaises(ValueError):
                probe.capture_roles(NS(exited=exits_during_read), [10,11,12], readiness(), 1001, 1002)

    def test_refusal_requires_real_failure_diagnostic_and_no_payload_effect(self):
        good = dict(mode='missing-bind', code=1, caught=None, ready=[], calls='', deny='',
                    log='bwrap: /missing: No such file or directory\n', missing=Path('/missing'))
        probe.check_outcome(**good)
        for key, value in [('code', 0), ('code', True), ('caught', 'TimeoutError'),
                           ('ready', [readiness()]), ('calls', 'entered'), ('deny', 'entry'),
                           ('log', 'bwrap: loopback: Failed RTM_NEWADDR'),
                           ('log', 'bwrap: /other: No such file or directory')]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                probe.check_outcome(**dict(good, **{key: value}))

    def modeled_case(self, mode, fault=None):
        evidence = self.tmp / (mode + '-' + str(fault)); evidence.mkdir()
        source = self.tmp / 'source'; source.mkdir(exist_ok=True)
        wanted = {'uid': 1001, 'gid': 1002}
        state = {'cleaned': False, 'closed': [], 'injected': None}
        def original(pid, flags, deadline, cancelled):
            state['injected'] = cancelled[0]
            if mode == 'timeout': raise TimeoutError('modeled timeout')
            if mode == 'injected-cancel': raise InterruptedError('modeled injected state')
        parent = NS(observe_child=original, session_handles=lambda pid: [20],
                    exited=lambda fd: state['cleaned'] and fault != 'survivor')
        def run_suite(command, env, log, seconds, bash):
            self.assertEqual(seconds, 30)
            self.assertEqual(command[command.index('--')+1:command.index('--')+4], ['/usr/bin/nice','-n','19'])
            self.assertIn('PLAYED_HOST_SECRET', env)
            if mode == 'missing-bind':
                log.write_text('bwrap: '+str(source.parent/'deliberately-absent-source')+': No such file or directory\n')
            else:
                log.write_text(json.dumps(readiness())+'\n')
                (evidence/(mode+'.process.log')).write_text('entered')
                (evidence/(mode+'.deny.log')).write_text(''.join(
                    json.dumps({'tool': t, 'args': ['native-boundary-probe']})+'\n' for t in probe.TOOLS))
            try:
                parent.observe_child(800, 4, time.monotonic()+(1 if fault == 'late' else 60), [0])
            finally:
                state['cleaned'] = True
            return {'normal':0, 'failure':17, 'missing-bind':1}.get(mode)
        parent.run_suite = run_suite
        def waitid(*args):
            if fault == 'unreaped': return None
            raise ChildProcessError()
        with patch.object(runner, 'null_stdin', nullcontext), \
             patch.object(probe, 'capture_roles', return_value={'sleeping_child': {'host_pid': 902}}), \
             patch.object(probe.os, 'pidfd_open', return_value=10), \
             patch.object(probe.os, 'close', side_effect=state['closed'].append), \
             patch.object(probe.os, 'waitid', side_effect=waitid), \
             patch.object(probe.os, 'WEXITED', 4, create=True), \
             patch.object(probe.os, 'WSTOPPED', 2, create=True), \
             patch.object(probe.os, 'WNOWAIT', 8, create=True), \
             patch.object(probe.os, 'P_PID', 1, create=True):
            if fault:
                with self.assertRaises(ValueError):
                    probe.run_case(runner, parent, self.commands, evidence, source, self.tmp, wanted, mode)
            else:
                probe.run_case(runner, parent, self.commands, evidence, source, self.tmp, wanted, mode)
        self.assertIs(parent.observe_child, original)
        self.assertEqual(state['closed'], [10] if mode == 'missing-bind' else [10,20])
        result = json.loads((evidence/(mode+'.json')).read_text())
        self.assertEqual(result['qualified'], not bool(fault))
        return result, state

    def test_mocked_normal_failure_timeout_cancel_and_mount_refusal(self):
        for mode in probe.MODES:
            with self.subTest(mode=mode):
                row, state = self.modeled_case(mode)
                self.assertFalse(row['external_signal_tested'])
                self.assertEqual(row['ready_reached'], mode != 'missing-bind')
                self.assertEqual(row['barrier_released'], mode != 'missing-bind')
                self.assertEqual(state['injected'], signal.SIGTERM if mode == 'injected-cancel' else 0)
                self.assertTrue(row['leader_reaped'])

    def test_slow_readiness_survivor_and_unreaped_leader_fail(self):
        for fault in ('late', 'survivor', 'unreaped'):
            self.modeled_case('normal', fault)

    def test_provenance_precedes_prerequisites_and_failing_case_never_qualifies(self):
        for fails in (False, True):
            evidence = self.tmp / str(fails)
            order = []
            def case(*args):
                order.append(args[-1])
                self.assertTrue((evidence/'provenance.json').is_file())
                if fails: raise ValueError('modeled setup failure')
                return {'mode': args[-1], 'qualified': True}
            with patch.object(probe.sys, 'platform', 'linux'), patch.object(probe, 'load_runner', return_value=runner), \
                 patch.object(probe, 'provenance', side_effect=lambda _: order.append('provenance') or {'bwrap': {'mode': '0o755', 'security.capability': None}}), \
                 patch.object(runner, 'prerequisites', side_effect=lambda: order.append('prerequisites') or self.commands), \
                 patch.object(runner, 'load_parent', return_value=NS()), \
                 patch.object(probe, 'runtime_evidence', return_value={}), \
                 patch.object(probe, 'check_runtime'), \
                 patch.object(probe.os, 'readlink', return_value='ns:[11]'), \
                 patch.object(probe, 'run_case', side_effect=case), \
                 patch.object(probe, 'policy_evidence', return_value={}), \
                 patch.object(probe, 'diagnostic', return_value={}), redirect_stdout(io.StringIO()):
                if fails:
                    with self.assertRaises(ValueError): probe.run(evidence)
                else: probe.run(evidence)
            report = json.loads((evidence/'native.json').read_text())
            self.assertEqual(report['qualified'], not fails)
            self.assertEqual(order[:2], ['provenance', 'prerequisites'])
            self.assertEqual(order[2:], ['normal'] if fails else list(probe.MODES))
            self.assertFalse((evidence/'verified.json').exists())
            self.assertIn('no external signal delivery test; cancellation state injected', report['limitations'])

    def test_optional_diagnostics_and_candidate_diagnosis_are_honest(self):
        self.assertIn('unavailable', probe.optional_read(self.tmp/'absent'))
        with patch.object(probe.subprocess, 'run', side_effect=PermissionError('denied')):
            self.assertIn('unavailable', probe.diagnostic(['/usr/bin/dmesg']))
        message = probe.setup_error('bwrap: loopback: Failed RTM_NEWADDR: Operation not permitted')
        self.assertIn('candidate', message)
        self.assertIn('No fixture was started', message)

    def test_runtime_rejects_missing_flags_and_old_sandbox_python(self):
        command = runner.sandbox_command('addon-say', self.commands, Path('/source'),
                        Path('/policy'), Path('/deny'), Path('/calls'), Path('/identity'))
        flags = sorted({part for part in command if part.startswith('--') and part != '--'})
        good = {'bwrap_help': {'exit':0, 'stdout':' '.join(flags), 'stderr':''},
                'sandbox_python': {'exit':0, 'stdout':'Python 3.10.12\n'}}
        probe.check_runtime(good)
        for flag in flags:
            bad = copy.deepcopy(good); bad['bwrap_help']['stdout'] = ' '.join(f for f in flags if f != flag)
            with self.subTest(flag=flag), self.assertRaises(ValueError): probe.check_runtime(bad)
        for version in ('Python 3.9.20', '', 'Python 3.10.bad'):
            bad = copy.deepcopy(good); bad['sandbox_python']['stdout'] = version
            with self.assertRaises(ValueError): probe.check_runtime(bad)

    def test_workflow_order_target_interpreter_and_separate_artifacts(self):
        text = (HERE.parents[1]/'.github/workflows/lampos-played-shell.yml').read_text()
        self.assertIn('runs-on: ubuntu-22.04', text)
        self.assertIn("python-version: '3.12'", text)
        self.assertNotIn('nice -n 19 /usr/bin/python3', text)
        self.assertEqual(text.count("'lampOS/tools/test_played_ci_native_probe.py'"), 2)
        self.assertLess(text.index('- name: Native namespace preflight'), text.index('- name: Six isolated suites'))
        self.assertIn('--evidence "$RUNNER_TEMP/played-native-evidence"', text)
        self.assertIn('path: ${{ runner.temp }}/played-native-evidence', text)
        self.assertIn('path: ${{ runner.temp }}/played-evidence', text)
        self.assertIn('played_ci_native_probe.py', runner.INPUTS)
        self.assertEqual(runner.sha(HERE/'mocked_controls_ci.py'), runner.PARENT_SHA256)


if __name__ == '__main__':
    unittest.main()
