"""Offline guard tests: subprocess and all remote mutations are mocked."""
import copy
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import MagicMock, patch

import voice_arm as arm


def candidate(world=False):
    return {'schema': 'voice-arm/1', 'repo': 'autonomous-ai/physical-ai', 'pr': 9199,
            'artifact_id': 123, 'commit': 'a'*40,
            'base': {'sequence': 17100, 'commit': 'b'*40},
            'sha256': {'lamp-voice': 'c'*64}, 'switches': dict(arm.SWITCH_SETS[bool(world)])}


def snapshot(current='baseline', world=False, world_active=False):
    value = candidate(world)
    result = {'installed': value['base'].copy(), 'foreign_runtime': False,
              'staged_sha256': 'c'*64, 'staged_arm64': True,
              'installed_sha256': {n: 'd'*64 for n in arm.NAMES},
              'units': {n: {'installed': True, 'reload_needed': False, 'config_sha256': 'e'*64}
                        for n in arm.NAMES}, 'own': {}, 'running': {},
              'expected_own': {n: 'f'*64 for n in ('lamp-voice', 'lamp-world') if n == 'lamp-voice' or world}}
    for i, name in enumerate(arm.NAMES):
        active = name != 'lamp-world' or world_active or (world and current == 'new')
        flags = dict.fromkeys(arm.FLAGS, 'unset')
        if current == 'new':
            flags.update({k: v for k, v in value['switches'].items()
                          if name == ('lamp-world' if k == 'LAMP_WORLD' else 'lamp-voice')})
        is_candidate = current == 'new' and name == 'lamp-voice'
        result['running'][name] = {'pid': 100+i if active else 0, 'active': active,
                                   'sha256': ('c'*64 if is_candidate else 'd'*64) if active else None,
                                   'source': ('candidate' if is_candidate else 'installed') if active else 'none',
                                   'starttime': 3000+i if active else None, 'flags': flags}
    if current == 'new':
        result['own'] = {n: {'owned': True, 'sha256': h} for n, h in result['expected_own'].items()}
    return result


def remote_namespace(value=None):
    request = {'token': '1'*32, 'candidate': value or candidate(), 'action': 'probe',
               'approved': None, 'world_active': False}
    namespace = {'request': request}
    # Define the actual transmitted helpers without invoking its dispatch block.
    exec(compile(arm.REMOTE.rsplit('\ntry:\n', 1)[0], 'remote-test', 'exec'), namespace)
    return namespace


def mocked_probe():
    """Virtual remote filesystem: no SSH, /proc access or systemd operation."""
    header = bytearray(64)
    header[:7] = b'\x7fELF\x02\x01\x01'
    header[16:20] = b'\x02\x00\xb7\x00'
    value = candidate(); value['sha256']['lamp-voice'] = hashlib.sha256(header).hexdigest()
    ns = remote_namespace(value)
    files = {ns['staged']: bytes(header)}
    units = {}
    processes = snapshot()['running']

    class VirtualPath(PurePosixPath):
        def read_text(self): return files[str(self)].decode()
        def read_bytes(self): return files[str(self)]
        def is_symlink(self): return False
        def is_file(self): return str(self) in files
        def exists(self): return self.is_file() or any(p.startswith(str(self)+'/') for p in files)
        def glob(self, pattern):
            return [VirtualPath(p) for p in files if VirtualPath(p).parent == self and p.endswith('.conf')]

    for name in arm.NAMES:
        path = '/usr/lib/systemd/system/'+name+'.service'
        binary = '/opt/lampOS/'+name.removeprefix('lamp-')+'/current/'+name
        files[path] = ('[Service]\nExecStart='+binary+' --credential %d/key\n').encode()
        files[binary] = b'installed-'+name.encode()
        units[name] = {'LoadState': 'loaded', 'ActiveState': 'active' if processes[name]['active'] else 'inactive',
                       'MainPID': str(processes[name]['pid']), 'FragmentPath': path,
                       'SourcePath': '', 'DropInPaths': '', 'Transient': 'no', 'NeedDaemonReload': 'no'}
    ns['Path'] = VirtualPath; ns['ROOT'] = VirtualPath('/run/systemd/system')
    ns['os'] = SimpleNamespace(path=SimpleNamespace(realpath=lambda p: str(PurePosixPath(p)),
                                                   isfile=lambda p: str(p) in files,
                                                   lexists=lambda p: str(p) in files),
                               access=lambda p, mode: True, X_OK=1)
    ns['open'] = lambda p, mode: io.BytesIO(files[str(p)])
    ns['sha'] = lambda p: hashlib.sha256(files[str(p)]).hexdigest()
    ns['show'] = lambda name: copy.deepcopy(units[name])
    ns['process'] = lambda name, unit: copy.deepcopy(processes[name])
    ns['installed'] = lambda: value['base'].copy()
    return ns, files, units


class ReceiptTests(unittest.TestCase):
    def test_two_exact_switch_sets(self):
        for world in (False, True):
            self.assertEqual(arm.receipt(candidate(world)), candidate(world))

    def test_session_loads_a_kept_receipt_from_before_the_repository_rename(self):
        original = {**candidate(), 'repo': 'autonomous-ai/lampOS'}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'receipt.json'
            data = json.dumps(original).encode()
            path.write_bytes(data)
            with patch.object(arm, 'ancestry') as check:
                session = arm.Session(path)
            check.assert_called_once_with(original, arm.REPO)
            self.assertEqual(session.candidate, original)
            self.assertEqual(path.read_bytes(), data)

    def test_strict_schema_and_hashes(self):
        changes = [lambda v: v.update(schema='core-loop-build/1'),
                   lambda v: v.update(repo='other/lampOS'), lambda v: v.update(pr=True),
                   lambda v: v.update(pr=0), lambda v: v.update(artifact_id=False),
                   lambda v: v.update(artifact_id=-1), lambda v: v.update(commit='abc123'),
                   lambda v: v['base'].update(sequence=True), lambda v: v['base'].update(commit='b'*39),
                   lambda v: v.update(path='/tmp/arbitrary'),
                   lambda v: v['base'].update(untrusted='PRIVATE_CANARY'),
                   lambda v: v['sha256'].update({'lamp-world': 'd'*64}),
                   lambda v: v['sha256'].update({'lamp-voice': 'X'*64})]
        for change in changes:
            value = candidate(); change(value)
            with self.subTest(change=change), self.assertRaises(arm.Refusal):
                arm.receipt(value)

    def test_no_extra_switches_or_partial_world_or_shell_values(self):
        for flags in ({}, {'LAMP_WORLD': 'on'}, {'LAMP_VOICE_WORLD_CONTEXT': 'on'},
                      {'LAMP_ENDPOINT_CALLED_QUESTION': 'off'},
                      {**arm.SWITCH_SETS[0], **arm.SWITCH_SETS[1]},
                      {'LAMP_ENDPOINT_CALLED_QUESTION': 'on\nExecStart=/bin/sh'},
                      {**arm.SWITCH_SETS[0], 'LAMP_VOICE_GOALS': 'on'}, []):
            with self.subTest(flags=flags), self.assertRaisesRegex(arm.Refusal, 'unsupported'):
                arm.receipt({**candidate(), 'switches': flags})

    def test_ancestry_checks_only_recorded_base_and_candidate_locally(self):
        with patch.object(arm.subprocess, 'run', return_value=SimpleNamespace(returncode=0)) as run:
            arm.ancestry(candidate(), Path('/checkout'))
        self.assertEqual(run.call_args.args[0], ['git', '-C', '/checkout', 'merge-base',
                                               '--is-ancestor', 'b'*40, 'a'*40])
        with patch.object(arm.subprocess, 'run', return_value=SimpleNamespace(returncode=1)):
            with self.assertRaisesRegex(arm.Refusal, 'ancestry_unverified'):
                arm.ancestry(candidate(), Path('/checkout'))


class SnapshotTests(unittest.TestCase):
    def check(self, state, current='baseline', world=False, initial=None, **kw):
        return arm.verify_snapshot(state, candidate(world), current, 'before_playback',
                                   initial=initial, own=current == 'new', **kw)

    def test_baseline_and_new_for_both_variants(self):
        for world in (False, True):
            for active in (False, True):
                initial = snapshot(world=world, world_active=active)
                for current in ('baseline', 'new'):
                    with self.subTest(world=world, active=active, current=current):
                        result = self.check(snapshot(current, world, active), current, world, initial)
                        self.assertEqual(result['status'], 'verified')
                        self.assertEqual(set(result['running']), set(arm.NAMES))

    def test_missing_world_allowed_only_without_world_new_mode(self):
        initial = snapshot(world=True)
        initial['units']['lamp-world']['installed'] = False
        initial['installed_sha256']['lamp-world'] = None
        self.assertEqual(self.check(initial)['status'], 'verified')
        with self.assertRaisesRegex(arm.Refusal, 'installed_unit_or_binary_missing'):
            self.check(initial, world=True, require_candidate=True)

    def test_wrong_installed_build(self):
        for key, value in (('sequence', 17101), ('commit', '0'*40)):
            data = snapshot(); data['installed'][key] = value
            with self.assertRaisesRegex(arm.Refusal, 'does_not_equal') as caught:
                self.check(data)
            self.assertEqual(caught.exception.evidence['installed'], data['installed'])

    def test_artifact_proof_required_for_new_but_baseline_recovery_independent(self):
        for key, value in (('staged_sha256', None), ('staged_sha256', '0'*64), ('staged_arm64', False)):
            data = snapshot(); data[key] = value
            self.assertEqual(self.check(data)['status'], 'verified')
            with self.assertRaises(arm.Refusal):
                self.check(data, require_candidate=True)

    def test_every_running_program_including_name_is_checked(self):
        for name in arm.NAMES:
            for key, value in (('sha256', '0'*64), ('source', 'other'), ('active', False),
                               ('pid', 0), ('starttime', None)):
                data = snapshot('new', world=True); data['running'][name][key] = value
                with self.subTest(name=name, field=key), self.assertRaises(arm.Refusal):
                    self.check(data, 'new', world=True)

    def test_installed_hash_and_unit_configuration_stay_pinned(self):
        initial = snapshot(world_active=True)
        for name in arm.NAMES:
            for field in ('hash', 'config'):
                data = snapshot('new', world_active=True)
                if field == 'hash':
                    data['installed_sha256'][name] = '0'*64
                else:
                    data['units'][name]['config_sha256'] = '0'*64
                with self.subTest(name=name, field=field), self.assertRaisesRegex(arm.Refusal, 'product_changed'):
                    self.check(data, 'new', initial=initial)

    def test_process_flags_not_systemctl_environment_are_required(self):
        for world in (False, True):
            for flag in candidate(world)['switches']:
                data = snapshot('new', world)
                target = 'lamp-world' if flag == 'LAMP_WORLD' else 'lamp-voice'
                data['running'][target]['flags'][flag] = 'unset'
                with self.assertRaisesRegex(arm.Refusal, 'process_switches_mismatch'):
                    self.check(data, 'new', world)
        data = snapshot('new')
        data['running']['lamp-policy']['flags']['LAMP_VOICE_GOALS'] = 'on'
        with self.assertRaisesRegex(arm.Refusal, 'process_switches_mismatch'):
            self.check(data, 'new', initial=snapshot())

    def test_baseline_feature_on_is_not_a_comparator(self):
        data = snapshot(); data['running']['lamp-voice']['flags']['LAMP_ENDPOINT_CALLED_QUESTION'] = 'on'
        with self.assertRaisesRegex(arm.Refusal, 'baseline_candidate_switch_enabled'):
            self.check(data)

    def test_world_initial_active_state_restored(self):
        for active in (False, True):
            for current in ('baseline', 'new'):
                with self.assertRaisesRegex(arm.Refusal, 'world_baseline_state_changed'):
                    self.check(snapshot(current, world_active=not active), current,
                               initial=snapshot(world_active=active))

    def test_malformed_probe_mappings_use_refusal(self):
        for field in ('units', 'running', 'installed_sha256'):
            data = snapshot(); data[field] = None
            with self.subTest(field=field), self.assertRaises(arm.Refusal):
                self.check(data)

    def test_foreign_own_and_pending_overrides_refused(self):
        for current in ('baseline', 'new'):
            data = snapshot(current); data['foreign_runtime'] = True
            with self.assertRaisesRegex(arm.Refusal, 'foreign_runtime_override'):
                self.check(data, current)
        for key, value in (('owned', False), ('sha256', '0'*64)):
            data = snapshot('new'); data['own']['lamp-voice'][key] = value
            with self.assertRaisesRegex(arm.Refusal, 'dropin_changed'):
                self.check(data, 'new')
        data = snapshot(); data['own'] = snapshot('new')['own']
        with self.assertRaisesRegex(arm.Refusal, 'unexpected_voice_arm_dropin'):
            self.check(data)
        data = snapshot(); data['units']['lamp-policy']['reload_needed'] = True
        with self.assertRaisesRegex(arm.Refusal, 'unit_reload_pending'):
            self.check(data)

    def test_evidence_does_not_echo_untrusted_payload_or_flag_values(self):
        data = snapshot(); data['private'] = 'PRIVATE_CANARY'
        data['running']['lamp-voice']['private'] = 'PRIVATE_CANARY'
        self.assertNotIn('PRIVATE_CANARY', json.dumps(self.check(data)))
        data['running']['lamp-voice']['flags']['LAMP_WORLD'] = 'PRIVATE_CANARY'
        with self.assertRaises(arm.Refusal) as caught:
            self.check(data)
        self.assertNotIn('PRIVATE_CANARY', json.dumps(caught.exception.evidence))


class SessionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name)/'receipt.json'
        self.path.write_text(json.dumps(candidate()))
        self.git = patch.object(arm, 'ancestry').start()
        self.addCleanup(patch.stopall)

    def session(self, world=False):
        self.path.write_text(json.dumps(candidate(world)))
        return arm.Session(self.path)

    def test_constructor_never_contacts_lamp_and_candidate_is_immutable(self):
        with patch.object(arm.subprocess, 'run') as run:
            session = self.session()
        run.assert_not_called()
        value = session.candidate; value['sha256']['lamp-voice'] = '0'*64
        self.assertEqual(session.candidate, candidate())

    def test_missing_malformed_duplicate_receipts_do_not_contact_lamp(self):
        for text in (None, 'bad', '{"schema":"voice-arm/1","schema":"other"}'):
            if text is None: self.path.unlink(missing_ok=True)
            else: self.path.write_text(text)
            with patch.object(arm.subprocess, 'run') as run, self.assertRaises(arm.Refusal) as caught:
                arm.Session(self.path)
            run.assert_not_called()
            self.assertEqual(caught.exception.evidence['status'], 'refused')

    def test_byte_level_receipt_pin_before_each_regular_check(self):
        session = self.session()
        self.path.write_text(json.dumps(candidate(), indent=2))
        with patch.object(session, '_remote') as remote, self.assertRaisesRegex(arm.Refusal, 'receipt_changed'):
            session.verify('baseline', 'before_transition')
        remote.assert_not_called()

    def test_initial_transition_refusal_cannot_remove_foreign_dropin(self):
        session = self.session()
        data = snapshot(); data['foreign_runtime'] = True
        data['own'] = {'lamp-voice': {'owned': False, 'sha256': 'f'*64}}
        with patch.object(session, '_remote', return_value=data) as remote:
            with self.assertRaisesRegex(arm.Refusal, 'foreign_runtime'):
                session.transition('new')
            with self.assertRaisesRegex(arm.Refusal, 'foreign_runtime'):
                session.transition('baseline')
        self.assertEqual([call.args[0] for call in remote.call_args_list], ['probe', 'probe'])
        self.assertFalse(session._may_own)

    def test_first_baseline_is_noop_new_and_restore_are_owned(self):
        for world in (False, True):
            session = self.session(world)
            state = snapshot(world=world)
            def remote(action, **kw):
                nonlocal state
                if action == 'new': state = snapshot('new', world)
                if action == 'restore': state = snapshot(world=world)
                return copy.deepcopy(state)
            with patch.object(session, '_remote', side_effect=remote) as call:
                session.transition('baseline')
                self.assertEqual([c.args[0] for c in call.call_args_list], ['probe', 'probe'])
                result = session.transition('new')
                self.assertEqual(result['status'], 'verified')
                result = session.verify('baseline', 'before_transition')
                self.assertEqual(result['arm'], 'baseline')
                self.assertEqual(result['observed_arm'], 'new')
                session.transition('baseline')
            self.assertFalse(session._may_own)
            self.assertEqual(session._current, 'baseline')

    def test_failed_mutation_restores_with_changed_receipt_and_missing_candidate(self):
        session = self.session()
        def remote(action, **kw):
            if action == 'new': raise arm.Refusal('simulated_partial_mutation')
            value = snapshot(); value['staged_sha256'] = None
            return value if action == 'restore' or session._initial else snapshot()
        with patch.object(session, '_remote', side_effect=remote) as call:
            with self.assertRaisesRegex(arm.Refusal, 'simulated_partial'):
                session.transition('new')
            self.assertTrue(session._may_own)
            self.path.unlink()
            with self.assertRaisesRegex(arm.Refusal, 'receipt_changed') as caught:
                session.transition('baseline')
        self.assertTrue(caught.exception.evidence['baseline_verified'])
        self.assertIn('restore', [c.args[0] for c in call.call_args_list])
        self.assertFalse(session._may_own)

    def test_receipt_change_during_probe_refuses(self):
        session = self.session()
        def remote(*args, **kwargs):
            self.path.write_text('changed')
            return snapshot()
        with patch.object(session, '_remote', side_effect=remote), self.assertRaisesRegex(arm.Refusal, 'receipt_changed'):
            session.verify('baseline', 'before_transition')

    def test_subprocess_uses_static_command_and_sanitizes_failure(self):
        session = self.session()
        with patch.object(arm.subprocess, 'run', return_value=SimpleNamespace(stdout=json.dumps(snapshot()))) as run:
            self.assertEqual(session.verify('baseline', 'before_playback')['status'], 'verified')
        self.assertEqual(run.call_args.args[0], arm.runner.SSH+['sudo -n python3 -'])
        compile(run.call_args.kwargs['input'], 'transmitted', 'exec')
        self.assertTrue(run.call_args.kwargs['capture_output'])
        with patch.object(arm.subprocess, 'run', side_effect=subprocess.CalledProcessError(1, [], stderr='PRIVATE_CANARY')):
            with self.assertRaises(arm.Refusal) as caught:
                session.verify('new', 'before_transition')
        self.assertEqual(caught.exception.evidence['arm'], 'new')
        self.assertEqual(caught.exception.evidence['phase'], 'before_transition')
        self.assertNotIn('PRIVATE_CANARY', json.dumps(caught.exception.evidence))


class RemoteTests(unittest.TestCase):
    def test_full_probe_checks_arm64_header_and_exact_fixed_staged_file(self):
        ns, files, units = mocked_probe()
        state, contents = ns['snapshot']()
        self.assertTrue(state['staged_arm64'])
        self.assertEqual(state['staged_sha256'], ns['candidate']['sha256']['lamp-voice'])
        self.assertFalse(state['foreign_runtime'])
        self.assertEqual(set(contents), {'lamp-voice'})
        self.assertIn(ns['staged']+' --credential %d/key', contents['lamp-voice'])
        self.assertEqual(contents['lamp-voice'].splitlines(),
                         ['# voice-arm/1 '+'1'*32, '[Service]', 'ExecStart=',
                          'ExecStart='+ns['staged']+' --credential %d/key',
                          'Environment=LAMP_ENDPOINT_CALLED_QUESTION=on'])
        original = files[ns['staged']]
        for offset, replacement in ((0, b'NOPE'), (4, b'\x01'), (5, b'\x02'), (18, b'\x3e\x00')):
            bad = bytearray(original); bad[offset:offset+len(replacement)] = replacement
            files[ns['staged']] = bytes(bad)
            with self.subTest(offset=offset): self.assertFalse(ns['snapshot']()[0]['staged_arm64'])
        files[ns['staged']] = original[:20]
        self.assertFalse(ns['snapshot']()[0]['staged_arm64'])
        files[ns['staged']] = original
        ns['os'].path.realpath = lambda p: '/somewhere/else' if str(p) == ns['staged'] else str(p)
        self.assertFalse(ns['snapshot']()[0]['staged_arm64'])

    def test_full_probe_detects_pending_foreign_and_other_session_same_name(self):
        for path in ('/run/systemd/system/lamp-policy.service.d/unloaded.conf',
                     '/run/systemd/system/lamp-world.service',
                     '/run/systemd/system/service.d/global.conf',
                     '/run/systemd/system/lamp-.service.d/global.conf',
                     '/run/systemd/system.control/lamp-name.service.d/override.conf',
                     '/run/systemd/system/lamp-voice.service.d/zzzz-eval-voice.conf'):
            ns, files, units = mocked_probe(); files[path] = b'# another session\n[Service]\n'
            with self.subTest(path=path): self.assertTrue(ns['snapshot']()[0]['foreign_runtime'])

    def test_full_probe_checks_all_pid_generations_and_identity_across_probe(self):
        for name in arm.NAMES:
            ns, files, units = mocked_probe(); original = ns['show']; counts = {}
            def show(target):
                counts[target] = counts.get(target, 0)+1
                item = original(target)
                if target == name and counts[target] > 1: item['MainPID'] = '999'
                return item
            ns['show'] = show
            with self.subTest(name=name), self.assertRaisesRegex(RuntimeError, 'changed during probe'):
                ns['snapshot']()
        ns, files, units = mocked_probe()
        ns['installed'] = MagicMock(side_effect=[candidate()['base'], {**candidate()['base'], 'sequence': 20000}])
        with self.assertRaisesRegex(RuntimeError, 'installed build changed'): ns['snapshot']()
        ns, files, units = mocked_probe(); original = ns['process']; counts = {}
        def process(name, unit):
            counts[name] = counts.get(name, 0)+1
            item = original(name, unit)
            if name == 'lamp-voice' and counts[name] > 1: item['starttime'] += 1
            return item
        ns['process'] = process
        with self.assertRaisesRegex(RuntimeError, 'changed during probe'): ns['snapshot']()

    def test_cleanup_probe_ignores_unreadable_candidate_and_dead_processes(self):
        ns, files, units = mocked_probe()
        ns['installed'] = MagicMock(side_effect=RuntimeError('state unavailable'))
        ns['process'] = MagicMock(side_effect=RuntimeError('process gone'))
        ns['sha'] = MagicMock(side_effect=RuntimeError('candidate unavailable'))
        state, contents = ns['snapshot'](cleanup=True)
        self.assertFalse(state['foreign_runtime'])
        ns['installed'].assert_not_called(); ns['process'].assert_not_called(); ns['sha'].assert_not_called()

    def test_new_mutation_exclusively_writes_one_dropin_and_restarts_only_voice(self):
        ns, files, units = mocked_probe()
        state, contents = ns['snapshot']()
        ns['request'].update(action='new', approved=copy.deepcopy(state))
        ns['snapshot'] = MagicMock(return_value=(state, contents))
        path = MagicMock(); path.parent.is_symlink.return_value = False
        path.parent.stat.return_value = SimpleNamespace(st_mode=0o40755)
        ns['own_path'] = MagicMock(return_value=path)
        real_os = __import__('os')
        ns['os'] = MagicMock()
        for key in ('O_WRONLY', 'O_CREAT', 'O_EXCL', 'O_NOFOLLOW'):
            setattr(ns['os'], key, getattr(real_os, key))
        ns['os'].open.return_value = 7
        stream = ns['os'].fdopen.return_value.__enter__.return_value
        ns['call'] = MagicMock()
        ns['mutate']()
        ns['own_path'].assert_called_once_with('lamp-voice')
        flags = ns['os'].open.call_args.args[1]
        self.assertTrue(flags & real_os.O_EXCL); self.assertTrue(flags & real_os.O_NOFOLLOW)
        stream.write.assert_called_once_with(contents['lamp-voice'])
        self.assertEqual([c.args for c in ns['call'].call_args_list],
                         [('systemctl', 'daemon-reload'), ('systemctl', 'restart', 'lamp-voice.service')])

    def test_exact_execstart_suffix_preserves_credential_specifiers(self):
        ns = remote_namespace()
        suffix = ' serve --key %d/provider --config "a b" ${INVOCATION_ID} $OPTIONS'
        text = '[Service]\nExecStart=/bin/old\nExecStart=\nExecStart=/opt/lampOS/voice/current/lamp-voice'+suffix+'\n'
        self.assertEqual(ns['executable'](text), ns['staged']+suffix)
        continuation = '[Service]\nExecStart=/opt/lampOS/voice/current/lamp-voice \\\n --key %d/provider\n'
        self.assertEqual(ns['executable'](continuation), ns['staged']+'  --key %d/provider')
        for bad in ('[Service]\nExecStart=/bin/sh -c bad',
                    '[Unit]\nExecStart=/opt/lampOS/voice/current/lamp-voice',
                    text+'ExecStart=/bin/other\n'):
            with self.assertRaises(RuntimeError): ns['executable'](bad)

    def test_partial_or_failed_process_does_not_block_owned_cleanup(self):
        ns = remote_namespace(candidate(True)); ns['request'].update(action='restore', world_active=False)
        state = {'foreign_runtime': False,
                 'own': {'lamp-voice': {'owned': True}, 'lamp-world': {'owned': True}}}
        ns['snapshot'] = MagicMock(return_value=(state, {}))
        paths = {n: MagicMock() for n in ('lamp-voice', 'lamp-world')}
        ns['own_path'] = paths.__getitem__; ns['call'] = MagicMock()
        ns['mutate']()
        ns['snapshot'].assert_called_once_with(cleanup=True)
        for path in paths.values(): path.unlink.assert_called_once_with()
        self.assertEqual([c.args for c in ns['call'].call_args_list],
                         [('systemctl', 'daemon-reload'), ('systemctl', 'stop', 'lamp-world.service'),
                          ('systemctl', 'restart', 'lamp-voice.service')])

    def test_active_world_restored_without_touching_other_programs(self):
        ns = remote_namespace(candidate(True)); ns['request'].update(action='restore', world_active=True)
        ns['snapshot'] = MagicMock(return_value=({'foreign_runtime': False, 'own': {}}, {}))
        ns['call'] = MagicMock(); ns['mutate']()
        self.assertEqual([c.args for c in ns['call'].call_args_list],
                         [('systemctl', 'daemon-reload'), ('systemctl', 'restart', 'lamp-world.service'),
                          ('systemctl', 'restart', 'lamp-voice.service')])

    def test_foreign_overrides_and_preflight_drift_fail_before_any_mutation(self):
        for operation in ('new', 'restore'):
            ns = remote_namespace(); ns['request']['action'] = operation
            ns['snapshot'] = MagicMock(return_value=({'foreign_runtime': True}, {}))
            ns['own_path'] = MagicMock(); ns['call'] = MagicMock()
            with self.assertRaisesRegex(RuntimeError, 'foreign'): ns['mutate']()
            ns['own_path'].assert_not_called(); ns['call'].assert_not_called()
        ns = remote_namespace(); ns['request'].update(action='new', approved={'old': True})
        ns['snapshot'] = MagicMock(return_value=({'foreign_runtime': False}, {}))
        ns['call'] = MagicMock(); ns['own_path'] = MagicMock()
        with self.assertRaisesRegex(RuntimeError, 'preflight changed'): ns['mutate']()
        ns['own_path'].assert_not_called(); ns['call'].assert_not_called()

    def test_proc_reading_emits_only_named_enums_and_detects_deleted_exe(self):
        ns = remote_namespace()
        proc = MagicMock()
        files = {}
        files['stat'] = SimpleNamespace(read_text=lambda: '100 (voice ) test) '+' '.join(['S']+['0']*18+['789']))
        files['environ'] = SimpleNamespace(read_bytes=lambda: b'PRIVATE_SECRET=PRIVATE_CANARY\0LAMP_WORLD=on\0LAMP_VOICE_GOALS=PRIVATE_CANARY\0')
        files['exe'] = '/proc/100/exe'
        proc.__truediv__.side_effect = files.__getitem__
        root = MagicMock(); root.__truediv__.return_value = proc
        ns['Path'] = lambda p: root
        ns['sha'] = lambda p: 'd'*64
        with patch.object(ns['os'], 'readlink', return_value='/opt/lampOS/voice/current/lamp-voice (deleted)'):
            item = ns['process']('lamp-voice', {'MainPID': '100', 'ActiveState': 'active'})
        self.assertEqual(item['source'], 'other')
        self.assertEqual(item['starttime'], 789)
        self.assertEqual(item['flags']['LAMP_WORLD'], 'on')
        self.assertEqual(item['flags']['LAMP_VOICE_GOALS'], 'other')
        self.assertNotIn('PRIVATE_CANARY', json.dumps(item))

    def test_optional_absent_world_show_supported_and_other_query_failure_refused(self):
        ns = remote_namespace()
        with patch.object(ns['subprocess'], 'run', return_value=SimpleNamespace(returncode=1, stdout='LoadState=not-found\n')):
            self.assertEqual(ns['show']('lamp-world')['MainPID'], '0')
            with self.assertRaises(RuntimeError): ns['show']('lamp-voice')

    def test_wrapper_never_prints_error_details(self):
        ns = {'request': {'candidate': candidate(), 'token': '1'*32, 'action': 'probe'}}
        with patch('pathlib.Path.read_text', side_effect=RuntimeError('PRIVATE_CANARY')), \
                patch('sys.stdout', io.StringIO()) as output:
            exec(compile(arm.REMOTE, 'mocked-remote', 'exec'), ns)
        self.assertEqual(json.loads(output.getvalue()), {'probe_error': True})
        self.assertNotIn('PRIVATE_CANARY', output.getvalue())


if __name__ == '__main__':
    unittest.main()
