"""Offline tests: fake systemctl, fake proc, temporary files, local flock only."""
import copy
import importlib.util
import io
import json
import os
from pathlib import Path
import signal
import tempfile
import time
import unittest
from unittest import mock

MODULE = Path(__file__).parent / 'lamp' / 'installed-core-loop.py'
spec = importlib.util.spec_from_file_location('installed_core_loop_remote', MODULE)
remote = importlib.util.module_from_spec(spec)
spec.loader.exec_module(remote)
TOKEN = 'a' * 32
SOURCE = '# offline pinned-producer fixture\n'


class FakeSystem(remote.System):
    """Use actual temporary files; all commands and process transitions are fake."""
    def __init__(self, root, world_active=False):
        super().__init__(root)
        self.calls = []
        self.units = {}
        self.baseline = {}
        self.proc_counter = 100
        self.on_show = None
        self.on_unit = None
        self.command_failure = None
        self.path('/run/systemd/system').mkdir(parents=True)
        self.path('/var/lib/lampos-update').mkdir(parents=True)
        boot = self.path('/proc/sys/kernel/random/boot_id')
        boot.parent.mkdir(parents=True)
        boot.write_text('offline-boot-id\n')
        build = {'sequence': 42, 'commit': 'c' * 40}
        self.path('/var/lib/lampos-update/state.json').write_text(json.dumps({'installed': build}))
        for index, name in enumerate(remote.NAMES):
            installed = self.installed_path(name)
            installed.parent.mkdir(parents=True)
            installed.write_bytes(('offline executable ' + name).encode())
            fragment = self.path('/etc/systemd/system/' + name + '.service')
            fragment.parent.mkdir(parents=True, exist_ok=True)
            fragment.write_text('[Service]\nExecStart=' + str(installed) + '\n')
            self.units[name] = {'LoadState': 'loaded', 'ActiveState': 'inactive', 'MainPID': '0',
                                'FragmentPath': str(fragment), 'SourcePath': '', 'DropInPaths': '',
                                'Transient': 'no', 'NeedDaemonReload': 'no'}
            self.baseline[name] = ({'LAMP_ENDPOINT_CALLED_QUESTION': 'on'}
                                   if name == 'lamp-voice' else {})
            if name != 'lamp-world' or world_active:
                self.start(name)
        self.receipt = {'schema': 'installed-core-loop-build/1', 'build': build,
                        'sha256': {n: self.sha(self.installed_path(n)) for n in remote.LOOP_NAMES},
                        'capability': 'core-loop-r0-r/1'}

    def start(self, name):
        self.proc_counter += 1
        pid = self.proc_counter
        proc = self.path('/proc/' + str(pid))
        proc.mkdir(parents=True)
        (proc / 'stat').write_bytes(self.stat_bytes(pid, self.proc_counter * 100))
        (proc / 'exe').symlink_to(self.installed_path(name).resolve())
        values = dict(self.baseline[name])
        own = self.own_path(name)
        if own.exists():
            for line in own.read_text().splitlines():
                if line.startswith('Environment='):
                    key, value = line[len('Environment='):].split('=', 1)
                    values[key] = value
        (proc / 'environ').write_bytes(b'\0'.join((k + '=' + v).encode() for k, v in values.items()) + b'\0')
        (proc / 'cmdline').write_bytes(str(self.installed_path(name)).encode() + b'\0')
        self.units[name].update(MainPID=str(pid), ActiveState='active')

    @staticmethod
    def stat_bytes(pid, started):
        return (str(pid) + ' (name with ) parentheses) S ' + '0 ' * 18 + str(started) + ' 0\n').encode()

    def call(self, *args):
        self.check_deadline()
        self.calls.append(args)
        if self.command_failure is not None and self.command_failure(args):
            remote.fail('command_failed')
        if args[0] == 'bash':
            if self.on_show:
                self.on_show()
            return self.render_show()
        if args[:2] == ('systemctl', 'show'):
            name = args[2].removesuffix('.service')
            if self.on_unit:
                self.on_unit(name)
            return ''.join(key + '=' + value + '\n' for key, value in self.units[name].items())
        if args == ('systemctl', 'daemon-reload'):
            for name in remote.NAMES:
                path = self.own_path(name)
                permanent = [p for p in self.units[name]['DropInPaths'].split()
                             if not self.runtime(p)]
                self.units[name]['DropInPaths'] = ' '.join(permanent + ([str(path)] if path.exists() else []))
                self.units[name]['NeedDaemonReload'] = 'no'
            return ''
        name = args[2].removesuffix('.service')
        if args[:2] == ('systemctl', 'restart'):
            self.start(name)
        elif args[:2] == ('systemctl', 'stop'):
            self.units[name].update(MainPID='0', ActiveState='inactive')
        else:
            raise AssertionError('Unexpected fake command')
        return ''

    def render_show(self):
        # Reproduce the pinned producer's safe output from fake proc/unit data;
        # this is independent of the host parser and of Session.snapshot().
        lines = []
        for name in remote.LOOP_NAMES:
            process, _ = self.process(name, self.units[name])
            flags = {key: process['flags'][key] if process['active'] else 'not-running'
                     for key in remote.FLAGS[name] if key != 'LAMP_ENDPOINT_CALLED_QUESTION'}
            executable = '/opt/lampOS/' + name.removeprefix('lamp-') + '/current/' + name
            lines.append(name + ': ' + ('active' if process['active'] else 'inactive')
                         + ' pid=' + str(process['pid']) + ' path=' + executable
                         + ' running_sha256=' + (process['sha256'] or '-')
                         + ' values_from=' + ('process' if process['active'] else 'none')
                         + ' ' + ' '.join(key + '=' + value for key, value in sorted(flags.items()))
                         + (' gate-by-rule=' + ('on' if process['gate_by_rule'] else 'off')
                            if name == 'lamp-policy' else ''))
        return '\n'.join(lines) + '\n'

    def mutations(self):
        return [args for args in self.calls if args[0] == 'systemctl' and args[1] != 'show']


class Fixture(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='installed-pair-offline-')
        self.addCleanup(self.temp.cleanup)
        self.system = FakeSystem(self.temp.name)
        self.session = remote.Session(self.system)
        self.addCleanup(self.close)
        patch = mock.patch.object(remote, 'SHOW_SHA256', remote.digest(SOURCE.encode()))
        patch.start()
        self.addCleanup(patch.stop)

    def close(self):
        try:
            self.session.close()
        except remote.Refusal:
            pass

    def request(self):
        return {'action': 'begin', 'token': TOKEN, 'receipt': copy.deepcopy(self.system.receipt),
                'show_source': SOURCE, 'show_sha256': remote.digest(SOURCE.encode()),
                'deadline': time.time() + 3600}

    def begin(self):
        return self.session.begin(self.request())['snapshot']

    def arm(self, arm='R'):
        return self.session.arm(arm, self.session.snapshot())['snapshot']

    def assertRefusal(self, code, callback):
        with self.assertRaisesRegex(remote.Refusal, '^' + code + '$'):
            callback()

    def proc(self, name='lamp-voice'):
        return self.system.path('/proc/' + self.system.units[name]['MainPID'])

    def create(self, absolute, data='foreign\n'):
        path = self.system.path(absolute)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(data)
        return path


class HelpersTests(Fixture):
    def test_contents_exact_sorted_switches_no_endpoint_or_execstart(self):
        for arm in ('R0', 'R'):
            values = remote.contents(TOKEN, arm)
            self.assertEqual(set(values), set(remote.LOOP_NAMES))
            for name, raw in values.items():
                lines = raw.decode().splitlines()
                self.assertEqual(lines[:2], ['# installed-core-loop/1 ' + TOKEN, '[Service]'])
                self.assertEqual(lines[2:], sorted(lines[2:]))
                self.assertTrue(raw.endswith(b'\n'))
                self.assertNotIn(b'ExecStart', raw)
                self.assertNotIn(b'ENDPOINT_CALLED_QUESTION', raw)
                self.assertEqual(len(lines[2:]), len(remote.arm_flags(arm)[name]))
            self.assertIn(b'LAMP_SKILLS_ASK=' + (b'policy' if arm == 'R' else b'skip'), values['lamp-skills'])
            self.assertIn(b'LAMP_SECOND_PREPARED=off\n', values['lamp-voice'])
            self.assertIn(b'LAMP_SIMPLE_CALL=on\n', values['lamp-voice'])

    def test_receipt_strict_shape_and_types(self):
        good = self.system.receipt
        self.assertEqual(remote.validate_receipt(good), good)
        invalid = [dict(good, extra=True), dict(good, capability='env-names'),
                   dict(good, build={'sequence': True, 'commit': 'c' * 40}),
                   dict(good, build={'sequence': 0, 'commit': 'c' * 40}),
                   dict(good, build={'sequence': 1, 'commit': 'C' * 40}),
                   dict(good, sha256={'lamp-voice': 'a' * 64})]
        for value in invalid:
            self.assertRefusal('invalid_receipt', lambda: remote.validate_receipt(value))

    def test_duplicate_and_unknown_env_only_safe_summaries(self):
        raw = b'LAMP_SKILLS_ASK=skip\0LAMP_REMINDER_WAITS_FOR_POLICY=secret-value\0SECRET=not-exposed\0'
        self.assertEqual(remote.parse_flags('lamp-skills', raw),
                         {'LAMP_SKILLS_ASK': 'skip', 'LAMP_REMINDER_WAITS_FOR_POLICY': 'other'})
        self.assertEqual(remote.parse_flags('lamp-skills', raw + b'LAMP_SKILLS_ASK=skip\0')['LAMP_SKILLS_ASK'], 'other')
        self.assertEqual(remote.parse_flags('lamp-name', raw), {})
        self.assertEqual(remote.starttime(FakeSystem.stat_bytes(10, 12345)), 12345)

    def test_duplicate_json_keys_and_nonfinite_numbers_refused(self):
        for raw in (b'{"action":"probe","action":"arm"}', b'{"deadline":NaN}', b'{'):
            self.assertRefusal('invalid_request', lambda: remote.decode(raw))

    def test_bad_begin_no_lock_or_mutations(self):
        for key, value, code in [('token', 'A' * 32, 'invalid_begin'),
                                 ('show_source', 'wrong', 'show_producer_unverified'),
                                 ('show_sha256', '0' * 64, 'show_producer_unverified'),
                                 ('deadline', time.time() - 1, 'invalid_deadline'),
                                 ('deadline', time.time() + 10 * 3600, 'invalid_deadline'),
                                 ('deadline', True, 'invalid_deadline')]:
            request = self.request()
            request[key] = value
            self.assertRefusal(code, lambda: self.session.begin(request))
            self.assertIsNone(self.session.lock_fd)
            self.assertFalse(self.session.may_own)
        self.assertEqual(self.system.mutations(), [])


class SnapshotTests(Fixture):
    def test_safe_complete_snapshot_and_real_lock_lifetime(self):
        snapshot = self.begin()
        self.assertEqual(set(snapshot), {'installed', 'installed_sha256', 'installed_paths_sha256',
                                         'boot_sha256', 'updater_lock', 'units', 'running',
                                         'foreign_runtime', 'own', 'expected_own'})
        self.assertEqual(set(snapshot['units']), set(remote.NAMES))
        self.assertEqual(set(snapshot['installed_sha256']), set(remote.NAMES))
        self.assertTrue(snapshot['units']['lamp-world']['installed'])
        self.assertFalse(snapshot['running']['lamp-world']['active'])
        self.assertEqual(snapshot['running']['lamp-world']['flags'], {'LAMP_WORLD': 'unset'})
        self.assertNotIn(str(self.system.root), json.dumps(snapshot))
        self.assertNotIn('ExecStart', json.dumps(snapshot))
        self.assertRefusal('update_lock_busy', self.system.acquire_lock)
        self.assertEqual(self.system.path('/var/lib/lampos-update/lock').stat().st_mode & 0o777, 0o600)
        self.session.close()
        fd = self.system.acquire_lock()
        os.close(fd)

    def test_existing_update_lock_not_truncated(self):
        path = self.system.path('/var/lib/lampos-update/lock')
        path.write_bytes(b'unchanged update lock')
        self.begin()
        self.assertEqual(path.read_bytes(), b'unchanged update lock')

    def test_symlink_update_lock_refused_without_touching_target(self):
        path = self.system.path('/var/lib/lampos-update/lock')
        target = self.create('/lock-target', 'keep')
        path.symlink_to(target)
        with self.assertRaises(OSError):
            self.begin()
        self.assertEqual(target.read_text(), 'keep')
        self.assertEqual(self.system.mutations(), [])

    def test_busy_lock_preflight_is_noop(self):
        fd = self.system.acquire_lock()
        try:
            self.assertRefusal('update_lock_busy', self.begin)
            self.assertFalse(self.session.may_own)
            self.assertEqual(self.system.mutations(), [])
        finally:
            os.close(fd)

    def test_replaced_lock_path_refused(self):
        self.begin()
        path = self.system.path('/var/lib/lampos-update/lock')
        path.unlink()
        path.touch()
        self.assertRefusal('update_lock_changed', self.session.snapshot)

    def test_pending_loaded_shared_control_and_transient_overrides(self):
        self.begin()
        for path in ('/run/systemd/system/lamp-world.service',
                     '/run/systemd/system/lamp-world.service.d/pending.conf',
                     '/run/systemd/system/lamp-.service.d/shared.conf',
                     '/run/systemd/system/service.d/shared.conf',
                     '/etc/systemd/system/service.d/shared.conf',
                     '/run/systemd/system.control/lamp-voice.service.d/control.conf',
                     '/etc/systemd/system.control/lamp-skills.service.d/control.conf',
                     '/run/systemd/transient/lamp-policy.service'):
            item = self.create(path)
            self.assertRefusal('foreign_runtime_override', self.session.snapshot)
            item.unlink()
        foreign = self.create('/run/elsewhere/loaded.conf')
        self.system.units['lamp-voice']['DropInPaths'] = str(foreign)
        self.assertRefusal('foreign_runtime_override', self.session.snapshot)
        self.system.units['lamp-voice']['DropInPaths'] = ''
        self.system.units['lamp-name']['Transient'] = 'yes'
        self.assertRefusal('foreign_runtime_override', self.session.snapshot)

    def test_symlink_dropin_directory_and_file_refused(self):
        self.begin()
        target = self.system.path('/safe-dir')
        target.mkdir()
        directory = self.system.own_path('lamp-voice').parent
        directory.symlink_to(target)
        self.assertRefusal('foreign_runtime_override', self.session.snapshot)
        directory.unlink()
        directory.mkdir()
        file = self.create('/safe-file')
        self.system.own_path('lamp-voice').symlink_to(file)
        self.assertRefusal('foreign_runtime_override', self.session.snapshot)
        self.assertEqual(file.read_text(), 'foreign\n')

    def test_reload_missing_world_and_gate_refused(self):
        self.begin()
        self.system.units['lamp-world']['NeedDaemonReload'] = 'yes'
        self.assertRefusal('unit_reload_pending', self.session.snapshot)
        self.system.units['lamp-world']['NeedDaemonReload'] = 'no'
        self.system.units['lamp-world']['LoadState'] = 'not-found'
        self.assertRefusal('installed_unit_missing', self.session.snapshot)
        self.system.units['lamp-world']['LoadState'] = 'loaded'
        cmdline = self.proc('lamp-policy') / 'cmdline'
        cmdline.write_bytes(b'lamp-policy\0--gate-by-rule-extra\0')
        self.assertFalse(self.session.snapshot()['running']['lamp-policy']['gate_by_rule'])
        cmdline.write_bytes(b'lamp-policy\0--gate-by-rule\0')
        self.assertRefusal('gate_by_rule_present', self.session.snapshot)

    def test_duplicate_process_flags_refused(self):
        self.begin()
        (self.proc() / 'environ').write_bytes(b'LAMP_SIMPLE_CALL=on\0LAMP_SIMPLE_CALL=on\0')
        self.assertRefusal('process_flags_unverified', self.session.snapshot)

    def test_hash_drift_stopped_world_and_build_drift(self):
        self.begin()
        world = self.system.installed_path('lamp-world')
        before = world.read_bytes()
        world.write_bytes(b'drift while stopped')
        self.assertRefusal('installed_hash_mismatch', self.session.snapshot)
        world.write_bytes(before)
        path = self.system.path('/var/lib/lampos-update/state.json')
        path.write_text(json.dumps({'installed': {'sequence': 43, 'commit': 'c' * 40}}))
        self.assertRefusal('installed_build_mismatch', self.session.snapshot)

    def test_same_pid_changed_starttime_inside_process_read(self):
        self.begin()
        original = self.system.read
        path = self.proc() / 'stat'
        count = 0
        def read(p, *args, **kwargs):
            nonlocal count
            if Path(p) == path:
                count += 1
                if count == 2:
                    return FakeSystem.stat_bytes(101, 99999)
            return original(p, *args, **kwargs)
        with mock.patch.object(self.system, 'read', side_effect=read):
            self.assertRefusal('snapshot_changed', self.session.snapshot)

    def test_same_pid_starttime_changed_across_show(self):
        self.begin()
        path = self.proc() / 'stat'
        self.system.on_show = lambda: path.write_bytes(FakeSystem.stat_bytes(101, 99999))
        self.assertRefusal('changed_during_show', self.session.reply)

    def test_boot_name_hash_path_and_config_changes_across_show(self):
        self.begin()
        boot = self.system.path('/proc/sys/kernel/random/boot_id')
        original = boot.read_bytes()
        self.system.on_show = lambda: boot.write_bytes(b'new-boot')
        self.assertRefusal('changed_during_show', self.session.reply)
        boot.write_bytes(original)
        name = self.system.installed_path('lamp-name')
        original_name = name.read_bytes()
        self.system.on_show = lambda: name.write_bytes(b'different installed name')
        self.assertRefusal('changed_during_show', self.session.reply)
        name.write_bytes(original_name)
        config = Path(self.system.units['lamp-name']['FragmentPath'])
        self.system.on_show = lambda: config.write_text('[Service]\nExecStart=changed\n')
        self.assertRefusal('changed_during_show', self.session.reply)

    def test_runtime_observation_rechecked_between_collections(self):
        self.begin()
        original = self.system.override_observations
        count = 0
        def observe():
            nonlocal count
            count += 1
            if count == 2:
                self.create('/run/systemd/system/lamp-policy.service.d/new.conf')
            return original()
        with mock.patch.object(self.system, 'override_observations', side_effect=observe):
            self.assertRefusal('snapshot_changed', self.session.snapshot)

    def test_private_runtime_observation_changed_across_show(self):
        self.begin()
        self.system.on_show = lambda: self.system.own_path('lamp-voice').parent.mkdir()
        self.assertRefusal('changed_during_show', self.session.reply)

    def test_real_installed_path_changed_with_identical_bytes(self):
        self.begin()
        path = self.system.installed_path('lamp-world')
        alternate = self.system.path('/identical-world')
        alternate.write_bytes(path.read_bytes())
        def change_path():
            path.unlink()
            path.symlink_to(alternate)
        self.system.on_show = change_path
        self.assertRefusal('changed_during_show', self.session.reply)

    def test_source_path_content_is_part_of_configuration_fingerprint(self):
        source = self.create('/etc/unit-source', 'first source')
        self.system.units['lamp-voice']['SourcePath'] = str(source)
        self.begin()
        self.system.on_show = lambda: source.write_text('different source')
        self.assertRefusal('changed_during_show', self.session.reply)

    def test_process_env_rechecked_even_for_nonwhitelisted_values(self):
        self.begin()
        original = self.system.process
        count = 0
        def process(name, unit):
            nonlocal count
            if name == 'lamp-voice':
                count += 1
                if count == 2:
                    path = self.proc() / 'environ'
                    path.write_bytes(path.read_bytes() + b'PRIVATE=changed\0')
            return original(name, unit)
        with mock.patch.object(self.system, 'process', side_effect=process):
            self.assertRefusal('snapshot_changed', self.session.snapshot)


class MutationTests(Fixture):
    def test_arm_and_restore_exact_order_and_idempotence(self):
        initial = self.begin()
        for arm in ('R0', 'R', 'R0'):
            self.system.calls.clear()
            snapshot = self.arm(arm)
            self.assertEqual(self.system.mutations(), [
                ('systemctl', 'daemon-reload'), ('systemctl', 'restart', 'lamp-policy.service'),
                ('systemctl', 'restart', 'lamp-skills.service'),
                ('systemctl', 'restart' if arm == 'R' else 'stop', 'lamp-world.service'),
                ('systemctl', 'restart', 'lamp-voice.service')])
            self.assertEqual(snapshot['running']['lamp-world']['active'], arm == 'R')
            for name in remote.LOOP_NAMES:
                self.assertEqual(self.system.own_path(name).read_bytes(), remote.contents(TOKEN, arm)[name])
        self.system.calls.clear()
        reply = self.session.restore()
        self.assertFalse(reply['snapshot']['running']['lamp-world']['active'])
        self.session.verify_restored(reply['snapshot'])
        self.assertEqual(reply['snapshot']['units'], initial['units'])
        mutations = list(self.system.mutations())
        self.session.restore()
        self.assertEqual(self.system.mutations(), mutations)
        self.assertFalse(self.session.may_own)
        self.assertTrue(self.session.lock_fd is not None)

    def test_restore_initially_active_world(self):
        self.system.start('lamp-world')
        self.begin()
        self.arm('R0')
        self.assertFalse(self.session.snapshot()['running']['lamp-world']['active'])
        restored = self.session.restore()['snapshot']
        self.assertTrue(restored['running']['lamp-world']['active'])
        self.assertEqual(restored['running']['lamp-world']['flags'], {'LAMP_WORLD': 'unset'})

    def test_stale_approved_no_writes_no_restarts(self):
        initial = self.begin()
        self.system.start('lamp-voice')
        self.assertRefusal('approved_snapshot_changed', lambda: self.session.arm('R', initial))
        self.session.close()
        self.assertEqual(self.system.mutations(), [])
        self.assertFalse(any(self.system.own_path(n).exists() for n in remote.LOOP_NAMES))

    def test_approval_requires_json_type_identity(self):
        initial = self.begin()
        initial['updater_lock'] = 1
        self.assertRefusal('approved_snapshot_changed', lambda: self.session.arm('R', initial))
        self.assertFalse(self.session.may_own)
        self.assertEqual(self.system.mutations(), [])

    def test_hardlinked_owned_file_is_not_removed(self):
        self.begin()
        self.arm()
        path = self.system.own_path('lamp-voice')
        alias = self.system.path('/hardlink-alias')
        os.link(path, alias)
        original = alias.read_bytes()
        self.assertRefusal('cleanup_failed', self.session.close)
        self.assertEqual(path.read_bytes(), original)
        self.assertEqual(alias.read_bytes(), original)

    def test_restore_before_mutation_noop(self):
        self.begin()
        self.session.restore()
        self.session.close()
        self.assertEqual(self.system.mutations(), [])

    def test_failed_initial_preflight_no_mutation(self):
        self.system.units['lamp-world']['NeedDaemonReload'] = 'yes'
        self.assertRefusal('unit_reload_pending', self.begin)
        self.session.close()
        self.assertEqual(self.system.mutations(), [])
        self.assertFalse(any(self.system.own_path(n).exists() for n in remote.LOOP_NAMES))

    def test_foreign_token_or_marker_only_is_never_removed(self):
        self.begin()
        path = self.system.own_path('lamp-policy')
        path.parent.mkdir()
        path.write_bytes(remote.contents('b' * 32, 'R')['lamp-policy'])
        self.assertRefusal('foreign_runtime_override', self.session.snapshot)
        self.session.close()
        self.assertEqual(path.read_bytes(), remote.contents('b' * 32, 'R')['lamp-policy'])
        self.assertEqual(self.system.mutations(), [])

    def test_drifted_own_file_is_kept_other_own_files_removed(self):
        self.begin()
        self.arm()
        path = self.system.own_path('lamp-policy')
        changed = path.read_bytes() + b'Environment=UNREVIEWED=on\n'
        path.write_bytes(changed)
        self.system.calls.clear()
        self.assertRefusal('cleanup_failed', self.session.close)
        self.assertEqual(path.read_bytes(), changed)
        for name in ('lamp-voice', 'lamp-skills', 'lamp-world'):
            self.assertFalse(self.system.own_path(name).exists())
        self.assertEqual(self.system.mutations(), [])
        self.assertIsNone(self.session.lock_fd)

    def test_failure_between_files_removes_only_completed_own_writes(self):
        self.begin()
        write = self.system.write_owned
        def fail_second(path, data, allowed):
            if path == self.system.own_path('lamp-policy'):
                raise OSError('mock failure must not cross protocol')
            return write(path, data, allowed)
        with mock.patch.object(self.system, 'write_owned', side_effect=fail_second):
            with self.assertRaises(OSError):
                self.arm()
        self.assertTrue(self.session.may_own)
        self.session.close()
        self.assertFalse(any(self.system.own_path(n).exists() for n in remote.LOOP_NAMES))
        self.assertFalse(self.session.may_own)
        self.assertEqual(len(self.system.mutations()), 5)

    def test_partial_file_retained_cleanup_reports_failure(self):
        self.begin()
        original = os.write
        calls = 0
        def short_then_fail(fd, data):
            nonlocal calls
            calls += 1
            if calls == 1:
                return original(fd, data[:20])
            raise OSError('partial mock write')
        with mock.patch.object(remote.os, 'write', side_effect=short_then_fail):
            with self.assertRaises(OSError):
                self.arm()
        path = self.system.own_path('lamp-voice')
        partial = path.read_bytes()
        self.assertEqual(len(partial), 20)
        self.assertRefusal('cleanup_failed', self.session.close)
        self.assertEqual(path.read_bytes(), partial)
        self.assertEqual(self.system.mutations(), [])

    def test_short_writes_are_completed(self):
        self.begin()
        original = os.write
        with mock.patch.object(remote.os, 'write', side_effect=lambda fd, data: original(fd, data[:7])):
            self.arm()
        self.session.restore()

    def test_cleanup_does_not_require_receipt_or_installed_binary(self):
        self.begin()
        self.arm()
        self.system.installed_path('lamp-world').unlink()
        self.session.receipt = None
        self.assertRefusal('cleanup_failed', self.session.close)
        self.assertFalse(any(self.system.own_path(n).exists() for n in remote.LOOP_NAMES))
        self.assertIn(('systemctl', 'stop', 'lamp-world.service'), self.system.mutations())

    def test_unexpected_permanent_config_blocks_restarts_but_not_own_removal(self):
        self.begin()
        self.arm()
        fragment = Path(self.system.units['lamp-policy']['FragmentPath'])
        fragment.write_text('[Service]\nExecStart=unexpected\n')
        self.system.calls.clear()
        self.assertRefusal('cleanup_failed', self.session.close)
        self.assertFalse(any(self.system.own_path(n).exists() for n in remote.LOOP_NAMES))
        self.assertEqual(self.system.mutations(), [])
        self.assertIn('unexpected', fragment.read_text())

    def test_foreign_pending_file_preserved_during_cleanup(self):
        self.begin()
        self.arm()
        path = self.create('/run/systemd/system/lamp-policy.service.d/other-session.conf')
        self.system.calls.clear()
        self.assertRefusal('cleanup_failed', self.session.close)
        self.assertEqual(path.read_text(), 'foreign\n')
        self.assertFalse(any(self.system.own_path(n).exists() for n in remote.LOOP_NAMES))
        self.assertEqual(self.system.mutations(), [])

    def test_ownership_safe_replacement_and_symlink_directory(self):
        self.begin()
        path = self.system.own_path('lamp-voice')
        path.parent.mkdir()
        path.write_bytes(b'foreign')
        self.assertRefusal('ownership_lost', lambda: self.system.write_owned(
            path, self.session.canonical['R']['lamp-voice'], self.session.allowed('lamp-voice')))
        self.assertEqual(path.read_bytes(), b'foreign')
        path.unlink()
        path.parent.rmdir()
        target = self.system.path('/another-directory')
        target.mkdir()
        path.parent.symlink_to(target)
        with self.assertRaises(OSError):
            self.system.write_owned(path, b'data', ())
        self.assertEqual(list(target.iterdir()), [])

    def test_created_file_exclusive_race_preserves_foreign(self):
        self.begin()
        path = self.system.own_path('lamp-voice')
        original = self.system.owned_bytes
        inserted = False
        def insert(directory, filename):
            nonlocal inserted
            if not inserted:
                inserted = True
                path.write_bytes(b'competing session')
                raise FileNotFoundError()
            return original(directory, filename)
        with mock.patch.object(self.system, 'owned_bytes', side_effect=insert):
            with self.assertRaises(FileExistsError):
                self.system.write_owned(path, self.session.canonical['R']['lamp-voice'], self.session.allowed('lamp-voice'))
        self.assertEqual(path.read_bytes(), b'competing session')


class HostContractTests(Fixture):
    def test_real_remote_replies_pass_host_initial_r0_r_restoration(self):
        import installed_pair as host
        from test_installed_pair import TOKEN as host_token
        self.assertEqual(TOKEN, host_token)
        self.assertEqual(host.receipt(self.system.receipt), self.system.receipt)
        for world_active in (False, True):
            with self.subTest(initial_world_active=world_active):
                if world_active:
                    self.system.start('lamp-world')
                self.session = remote.Session(self.system)
                response = self.session.begin(self.request())
                initial = copy.deepcopy(response['snapshot'])
                def verify(reply, observed):
                    proof = host.verify_snapshot(reply['snapshot'], self.system.receipt,
                                                 observed, host_token, initial=initial)
                    self.assertEqual(proof['status'], 'verified')
                    shown = host.verify_show(reply['show'], reply['snapshot'], observed)
                    self.assertEqual(shown['status'], 'verified')
                verify(response, 'initial')
                for arm in ('R0', 'R'):
                    response = self.session.arm(arm, response['snapshot'])
                    verify(response, arm)
                response = self.session.restore()
                verify(response, 'initial')
                self.assertEqual(response['snapshot']['running']['lamp-world']['active'], world_active)
                self.session.close()


class FakeChannel:
    def __init__(self, requests):
        self.requests = iter(requests)
        self.replies = []
        self.deadlines = []

    def read(self, deadline):
        self.deadlines.append(deadline)
        request = next(self.requests, None)
        if isinstance(request, BaseException):
            raise request
        return request() if callable(request) else request

    def write(self, value, deadline=None):
        self.replies.append(value)


class ProtocolTests(Fixture):
    def channel(self, ending=None):
        return FakeChannel([self.request(), lambda: {'action': 'arm', 'arm': 'R',
                                                    'approved': self.session.snapshot()}, ending])

    def test_eof_restores_and_releases_lock(self):
        channel = self.channel()
        self.assertEqual(remote.serve(channel, self.session), 0)
        self.assertEqual(len(channel.replies), 2)
        self.assertTrue(all(set(r) == {'ok', 'snapshot', 'show'} for r in channel.replies))
        self.assertFalse(any(self.system.own_path(n).exists() for n in remote.LOOP_NAMES))
        self.assertIsNone(self.session.lock_fd)
        self.assertEqual(len(self.system.mutations()), 10)
        self.assertFalse(self.system.units['lamp-world']['ActiveState'] == 'active')

    def test_failure_interrupt_and_deadline_cleanup_fixed_codes(self):
        for ending, code in [(ValueError('raw secret'), 'session_failed'),
                             (KeyboardInterrupt(), 'session_failed'),
                             (remote.Refusal('interrupted'), 'interrupted')]:
            # Use a fresh session for each protocol run; fixture files return to baseline.
            self.session = remote.Session(self.system)
            channel = self.channel(ending)
            self.assertEqual(remote.serve(channel, self.session), 1)
            self.assertEqual(channel.replies[-1], {'ok': False, 'reason': code})
            self.assertNotIn('raw secret', json.dumps(channel.replies))
            self.assertFalse(any(self.system.own_path(n).exists() for n in remote.LOOP_NAMES))

    def test_deadline_expiration_still_cleans(self):
        def expired():
            self.system.deadline = time.time() - 1
            return {'action': 'probe'}
        channel = self.channel(expired)
        self.assertEqual(remote.serve(channel, self.session), 1)
        self.assertEqual(channel.replies[-1], {'ok': False, 'reason': 'deadline_expired'})
        self.assertFalse(any(self.system.own_path(n).exists() for n in remote.LOOP_NAMES))

    def test_invalid_operation_cleans_and_initial_failure_is_noop(self):
        channel = self.channel({'action': 'probe', 'extra': True})
        self.assertEqual(remote.serve(channel, self.session), 1)
        self.assertEqual(channel.replies[-1]['reason'], 'invalid_request')
        self.assertFalse(any(self.system.own_path(n).exists() for n in remote.LOOP_NAMES))
        self.session = remote.Session(self.system)
        self.system.calls.clear()
        channel = FakeChannel([{'action': 'arm'}])
        self.assertEqual(remote.serve(channel, self.session), 1)
        self.assertEqual(channel.replies, [{'ok': False, 'reason': 'not_started'}])
        self.assertEqual(self.system.mutations(), [])

    def test_cleanup_failure_never_claims_restored(self):
        def tamper():
            path = self.system.own_path('lamp-voice')
            path.write_bytes(path.read_bytes() + b'drift')
            return {'action': 'restore'}
        channel = self.channel(tamper)
        self.assertEqual(remote.serve(channel, self.session), 1)
        self.assertEqual(channel.replies[-1], {'ok': False, 'reason': 'cleanup_failed'})
        self.assertEqual(len(channel.replies), 3)

    def test_interrupted_partial_write_reports_cleanup_failure_and_preserves_file(self):
        channel = self.channel()
        original = os.write
        count = 0
        def interrupted_write(fd, data):
            nonlocal count
            count += 1
            if count == 1:
                return original(fd, data[:20])
            raise KeyboardInterrupt()
        with mock.patch.object(remote.os, 'write', side_effect=interrupted_write):
            self.assertEqual(remote.serve(channel, self.session), 1)
        self.assertEqual(channel.replies[-1], {'ok': False, 'reason': 'cleanup_failed'})
        self.assertEqual(len(self.system.own_path('lamp-voice').read_bytes()), 20)
        self.assertEqual(self.system.mutations(), [])
        self.assertIsNone(self.session.lock_fd)

    @staticmethod
    def fill_pipe(fd):
        blocking = os.get_blocking(fd)
        os.set_blocking(fd, False)
        try:
            while True:
                os.write(fd, b'x' * 8192)
        except BlockingIOError:
            pass
        finally:
            os.set_blocking(fd, blocking)

    def test_stalled_output_is_deadline_bounded_and_restores_fd_flags(self):
        reader, writer = os.pipe()
        self.addCleanup(os.close, reader)
        self.addCleanup(os.close, writer)
        self.fill_pipe(writer)
        channel = remote.JsonLines(-1, writer)
        started = time.monotonic()
        self.assertRefusal('output_timeout', lambda: channel.write({'ok': True}, deadline=time.time() + 0.03))
        self.assertLess(time.monotonic() - started, 1)
        self.assertTrue(os.get_blocking(writer))
        self.assertTrue(channel.output_failed)
        self.assertRefusal('output_unavailable', lambda: channel.write({'ok': False}))

    def test_stalled_arm_response_triggers_cleanup_before_any_error_output(self):
        reader, writer = os.pipe()
        self.addCleanup(os.close, reader)
        self.addCleanup(os.close, writer)
        transport = remote.JsonLines(-1, writer)
        channel = self.channel()
        count = 0
        def write(value, deadline=None):
            nonlocal count
            count += 1
            if count == 2:
                self.fill_pipe(writer)
            return transport.write(value, deadline=min(deadline, time.time() + 0.03))
        channel.write = write
        self.assertEqual(remote.serve(channel, self.session), 1)
        self.assertTrue(transport.output_failed)
        self.assertFalse(any(self.system.own_path(n).exists() for n in remote.LOOP_NAMES))
        self.assertEqual(len(self.system.mutations()), 10)
        self.assertIsNone(self.session.lock_fd)

    def test_short_output_writes_and_partial_timeout_do_not_append_error_json(self):
        reader, writer = os.pipe()
        self.addCleanup(os.close, reader)
        self.addCleanup(os.close, writer)
        channel = remote.JsonLines(-1, writer)
        original = os.write
        with mock.patch.object(remote.os, 'write', side_effect=lambda fd, data: original(fd, data[:3])):
            channel.write({'ok': True})
        self.assertEqual(json.loads(os.read(reader, 1024)), {'ok': True})
        count = 0
        def partial_then_full(fd, data):
            nonlocal count
            count += 1
            written = original(fd, data[:3])
            # Fill using the saved writer to avoid recursion through the mock.
            try:
                while True:
                    original(fd, b'x' * 8192)
            except BlockingIOError:
                pass
            return written
        with mock.patch.object(remote.os, 'write', side_effect=partial_then_full):
            self.assertRefusal('output_timeout', lambda: channel.write({'ok': True}, deadline=time.time() + 0.03))
        self.assertEqual(count, 1)
        self.assertTrue(channel.output_failed)
        self.assertRefusal('output_unavailable', lambda: channel.write({'ok': False}))

    def test_bounded_input_duplicate_truncated_and_eof(self):
        fd, writer = os.pipe()
        self.addCleanup(os.close, fd)
        os.write(writer, b'{"action":"probe"}\n')
        os.close(writer)
        out = io.StringIO()
        channel = remote.JsonLines(fd, out)
        self.assertEqual(channel.read(time.time() + 10), {'action': 'probe'})
        self.assertIsNone(channel.read(time.time() + 10))
        channel.write({'ok': False, 'reason': 'invalid_request'})
        self.assertEqual(json.loads(out.getvalue()), {'ok': False, 'reason': 'invalid_request'})
        channel.buffer.extend(b'x' * (remote.LIMIT + 1))
        self.assertRefusal('request_too_large', lambda: channel.read(time.time() + 10))
        channel.buffer[:] = b'{'
        self.assertRefusal('incomplete_request', lambda: channel.read(time.time() + 10))
        self.assertRefusal('reply_too_large', lambda: channel.write({'show': 'x' * remote.LIMIT}))

    def test_request_size_includes_newline(self):
        channel = remote.JsonLines(12345, io.StringIO())
        channel.buffer[:] = b' ' * remote.LIMIT + b'\n'
        self.assertRefusal('request_too_large', lambda: channel.read(time.time() + 10))

    def test_bounded_idle_wait_and_deadline(self):
        channel = remote.JsonLines(12345, io.StringIO())
        with mock.patch.object(remote.time, 'time', side_effect=[10, 10, 12]), \
                mock.patch.object(remote.select, 'select', return_value=([], [], [])) as select_mock:
            self.assertRefusal('deadline_expired', lambda: channel.read(11))
        self.assertEqual(select_mock.call_args.args[3], 0.5)

    def test_cleanup_hook_runs_before_close(self):
        events = []
        channel = FakeChannel([])
        with mock.patch.object(self.session, 'close', side_effect=lambda: events.append('close')):
            self.assertEqual(remote.serve(channel, self.session, lambda: events.append('shield')), 0)
        self.assertEqual(events, ['shield', 'close'])

    def test_signal_handlers_registered_and_cleanup_shielded(self):
        registered = {}
        def set_signal(sig, handler):
            previous = registered.get(sig, signal.SIG_DFL)
            registered[sig] = handler
            return previous
        def serve(channel, session, before_cleanup):
            handler = registered[signal.SIGTERM]
            self.assertRefusal('interrupted', lambda: handler(signal.SIGTERM, None))
            self.assertTrue(all(v == signal.SIG_IGN for v in registered.values()))
            before_cleanup()
            return 1
        with mock.patch.object(remote.signal, 'signal', side_effect=set_signal), \
                mock.patch.object(remote, 'serve', side_effect=serve), \
                mock.patch.object(remote, 'Session', return_value=self.session), \
                mock.patch.object(remote, 'JsonLines'):
            self.assertEqual(remote.main(), 1)
        self.assertEqual(set(registered), {signal.SIGTERM, signal.SIGHUP, signal.SIGINT})
        self.assertTrue(all(v == signal.SIG_DFL for v in registered.values()))


class CommandTests(Fixture):
    def fake_process(self, stdout=b'properties\n', stderr=b'', returncode=0):
        out_read, out_write = os.pipe()
        err_read, err_write = os.pipe()
        os.write(out_write, stdout)
        os.write(err_write, stderr)
        os.close(out_write)
        os.close(err_write)
        proc = mock.Mock()
        proc.stdout = os.fdopen(out_read, 'rb')
        proc.stderr = os.fdopen(err_read, 'rb')
        proc.pid = 12345678
        proc.wait.return_value = returncode
        return proc

    def test_bounded_command_success_no_real_subprocess(self):
        proc = self.fake_process()
        with mock.patch.object(remote.subprocess, 'Popen', return_value=proc) as popen, \
                mock.patch.object(remote.os, 'killpg'):
            self.assertEqual(remote.System.call(self.system, 'systemctl', 'show', 'lamp-voice.service'), 'properties\n')
        self.assertTrue(popen.call_args.kwargs['start_new_session'])
        self.assertEqual(popen.call_args.kwargs['stdin'], remote.subprocess.DEVNULL)
        self.assertTrue(all(0 < call.kwargs['timeout'] <= 25 for call in proc.wait.call_args_list))
        self.assertTrue(proc.stdout.closed and proc.stderr.closed)

    def test_command_output_overflow_combined_bound(self):
        proc = self.fake_process(b'12345678', b'12345678')
        with mock.patch.object(remote.subprocess, 'Popen', return_value=proc), \
                mock.patch.object(remote.os, 'killpg') as killed, mock.patch.object(remote, 'LIMIT', 10):
            self.assertRefusal('command_output_too_large', lambda: remote.System.call(self.system, 'mock'))
        killed.assert_called_once_with(proc.pid, signal.SIGKILL)

    def test_command_timeout_and_failure_redacted(self):
        proc = self.fake_process(stderr=b'secret command stderr', returncode=1)
        with mock.patch.object(remote.subprocess, 'Popen', return_value=proc), \
                mock.patch.object(remote.os, 'killpg'):
            self.assertRefusal('command_failed', lambda: remote.System.call(self.system, 'mock'))
        proc = self.fake_process()
        with mock.patch.object(remote.subprocess, 'Popen', return_value=proc), \
                mock.patch.object(remote.os, 'killpg'), \
                mock.patch.object(remote.time, 'monotonic', side_effect=[0, 26]):
            self.assertRefusal('command_timeout', lambda: remote.System.call(self.system, 'mock'))

    def test_file_and_hash_size_limits(self):
        path = self.create('/oversize', '123456')
        self.assertRefusal('file_too_large', lambda: self.system.read(path, 5))
        with mock.patch.object(remote, 'BINARY_LIMIT', 5):
            self.assertRefusal('file_too_large', lambda: self.system.sha(path))


if __name__ == '__main__':
    unittest.main()
