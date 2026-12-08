"""Offline installed-pair evidence tests; no SSH, audio or real systemctl."""
import copy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

import build_guard as guard
import core_loop_pair as pair
import installed_pair as installed

TOKEN = 'a'*32


def receipt():
    return {'schema': 'installed-core-loop-build/1',
            'build': {'sequence': 18000, 'commit': 'a'*40},
            'sha256': {n: str(i+1)*64 for i, n in enumerate(guard.NAMES)},
            'capability': 'core-loop-r0-r/1'}


def snapshot(arm='initial', *, world=False):
    hashes = {**receipt()['sha256'], 'lamp-name': '5'*64}
    state = {'installed': receipt()['build'], 'installed_sha256': hashes,
             'installed_paths_sha256': {n: '6'*64 for n in installed.NAMES},
             'boot_sha256': '7'*64, 'updater_lock': True, 'foreign_runtime': False,
             'units': {n: {'installed': True, 'reload_needed': False, 'config_sha256': '8'*64}
                       for n in installed.NAMES}, 'running': {},
             'own': {}, 'expected_own': installed.dropin_hashes(TOKEN)}
    for i, name in enumerate(installed.NAMES):
        active = name != 'lamp-world' or (world if arm == 'initial' else arm == 'R')
        flags = {k: 'unset' for k in installed.FLAGS[name]}
        if active and arm != 'initial' and name in guard.NAMES:
            flags.update(installed.switches(arm)[name])
        state['running'][name] = {'pid': 100+i if active else 0, 'active': active,
            'source': 'installed' if active else 'none', 'sha256': hashes[name] if active else None,
            'starttime': 500 if active else None, 'flags': flags, 'gate_by_rule': False}
    if arm != 'initial':
        state['own'] = {n: {'owned': True, 'sha256': state['expected_own'][arm][n]} for n in guard.NAMES}
    return state


def show(state):
    lines = []
    for name in guard.NAMES:
        p = state['running'][name]
        values = {k: p['flags'][k] if p['active'] else 'not-running' for k in pair.KEYS[name]}
        lines.append(name+': '+('active' if p['active'] else 'inactive')+
            ' pid='+str(p['pid'])+' path='+pair.INSTALLED[name]+
            ' running_sha256='+(p['sha256'] or '-')+' values_from='+('process' if p['active'] else 'none')+
            ' '+ ' '.join(k+'='+v for k,v in sorted(values.items()))+
            (' gate-by-rule=off' if name == 'lamp-policy' else ''))
    return '\n'.join(lines)+'\n'


class InstalledProofTests(unittest.TestCase):
    def verify(self, state, arm='R0', initial=None):
        return installed.verify_snapshot(state, receipt(), arm, TOKEN, initial=initial or snapshot())

    def test_same_build_r0_r_and_both_initial_world_states(self):
        for world in (False, True):
            initial = snapshot(world=world)
            for arm in ('initial', 'R0', 'R'):
                state = initial if arm == 'initial' else snapshot(arm)
                proof = self.verify(state, arm, initial)
                self.assertEqual(proof['installed_pair'], receipt())
                self.assertEqual(installed.verify_show(show(state), state, arm)['status'], 'verified')

    def test_each_binary_and_path_are_pinned_even_stopped_world(self):
        for name in installed.NAMES:
            for key in ('installed_sha256', 'installed_paths_sha256'):
                state = snapshot('R0'); state[key][name] = 'f'*64
                with self.subTest(key=key,name=name), self.assertRaises(guard.Refusal): self.verify(state)

    def test_build_boot_exclusion_and_configuration_drift_refuse(self):
        changes = [lambda s: s['installed'].update(sequence=18001),
                   lambda s: s.update(boot_sha256='f'*64), lambda s: s.update(updater_lock=False),
                   lambda s: s.update(foreign_runtime=True),
                   lambda s: s['units']['lamp-name'].update(config_sha256='f'*64),
                   lambda s: s['units']['lamp-voice'].update(reload_needed=True)]
        for change in changes:
            state = snapshot('R0'); change(state)
            with self.assertRaises(guard.Refusal): self.verify(state)

    def test_all_switches_required_and_endpoint_covariate_unchanged(self):
        for arm in ('R0', 'R'):
            for name in guard.NAMES:
                if name == 'lamp-world' and arm == 'R0': continue
                for key in installed.FLAGS[name]:
                    state = snapshot(arm)
                    state['running'][name]['flags'][key] = 'other'
                    with self.subTest(arm=arm,key=key), self.assertRaises(guard.Refusal): self.verify(state,arm)
            state = snapshot(arm); state['running']['lamp-voice']['flags'][installed.ENDPOINT] = 'on'
            with self.assertRaises(guard.Refusal): self.verify(state,arm)
        self.assertEqual(installed.switches('R')['lamp-voice'][pair.SECOND], 'off')
        self.assertNotIn(installed.ENDPOINT, installed.switches('R')['lamp-voice'])

    def test_process_and_ownership_failures(self):
        for change in ({'source':'other'}, {'sha256':'f'*64}, {'pid':0}, {'starttime':None},
                       {'gate_by_rule':True}, {'active':False}):
            state = snapshot('R0'); state['running']['lamp-policy'].update(change)
            with self.assertRaises(guard.Refusal): self.verify(state)
        for own in ({}, {'lamp-voice': {'owned':False,'sha256':'f'*64}}):
            state = snapshot('R0'); state['own'] = own
            with self.assertRaises(guard.Refusal): self.verify(state)
        state=snapshot('R0');state['running']['lamp-world']=snapshot('R')['running']['lamp-world']
        with self.assertRaises(guard.Refusal):self.verify(state)

    def test_show_must_match_installed_process_and_switches(self):
        state = snapshot('R')
        for old,new in [('pid=100','pid=999'),(pair.INSTALLED['lamp-voice'],pair.PATHS['lamp-voice']),
                        (pair.WORLD+'=on',pair.WORLD+'=off'),('gate-by-rule=off','gate-by-rule=on'),
                        ('1'*64,'f'*64)]:
            with self.assertRaises(guard.Refusal): installed.verify_show(show(state).replace(old,new),state,'R')
        with self.assertRaises(guard.Refusal) as error:
            installed.verify_show(show(state)+'PRIVATE_CANARY',state,'R')
        self.assertNotIn('PRIVATE_CANARY',str(error.exception))

    def test_capability_cannot_be_inferred_from_sequence_or_env(self):
        for key in ('capability','sha256','build'):
            value = receipt(); value.pop(key)
            with self.assertRaises(guard.Refusal): installed.receipt(value)
        value=receipt();value['capability']='other'
        with self.assertRaises(guard.Refusal):installed.receipt(value)


class InstalledSessionTests(unittest.TestCase):
    def test_constructor_is_inert_and_missing_receipt_fails_before_ssh(self):
        with patch('subprocess.Popen') as popen:
            session=installed.Session('/missing/receipt')
            with self.assertRaises(guard.Refusal):session.verify('baseline','before_transition')
        popen.assert_not_called()
        self.assertEqual(session.restore()['restoration'],'not_mutated')
        session.close()

    def test_restore_uses_frozen_state_even_if_receipt_is_gone(self):
        session=installed.Session('/missing/receipt');session._token=TOKEN
        session._receipt=receipt();session._initial=snapshot();session._may_own=True
        response={'ok':True,'snapshot':snapshot(),'show':show(snapshot())}
        with patch.object(session,'_check_files',side_effect=AssertionError('cleanup must not read receipt')), \
             patch.object(session,'_exchange',return_value=response) as exchange:
            proof=session.restore()
        exchange.assert_called_once_with({'action':'restore'})
        self.assertEqual(proof['restoration'],'initial_installed_configuration_and_world_state')
        self.assertFalse(session._may_own)

    def test_lost_arm_reply_keeps_cleanup_obligation(self):
        session=installed.Session();session._snapshot=snapshot()
        with patch.object(session,'verify'),patch.object(session,'_exchange',side_effect=guard.Refusal('lost_reply')):
            with self.assertRaises(guard.Refusal):session.transition('baseline')
        self.assertTrue(session._may_own)

    def test_eof_closes_controller_even_without_mutation(self):
        session=installed.Session();process=Mock();process.wait.return_value=0;session._process=process
        session.close();process.stdin.close.assert_called_once();process.wait.assert_called_once_with(timeout=180)
        process.stdout.close.assert_called_once()
        session.close()

    def test_cleanup_unknown_never_claims_restore(self):
        session=installed.Session();process=Mock();process.wait.return_value=0;session._process=process;session._may_own=True
        with self.assertRaises(guard.Refusal):session.close()

    def test_broken_pipe_still_waits_for_cleanup(self):
        session=installed.Session();process=Mock();process.wait.return_value=0;session._process=process
        process.stdin.close.side_effect=BrokenPipeError()
        session.close();process.wait.assert_called_once_with(timeout=180)

    def test_receipt_and_controller_sources_are_frozen_for_session(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);manifest=root/'receipt.json';script=root/'controller.py'
            manifest.write_text(json.dumps(receipt()));script.write_text('# offline controller')
            session=installed.Session(manifest,script=script)
            session._check_files()
            script.write_text('# changed')
            with self.assertRaises(guard.Refusal):session._check_files()
            script.write_text('# offline controller');manifest.write_text(json.dumps(receipt())+'\n')
            with self.assertRaises(guard.Refusal):session._check_files()

    def test_duplicate_receipt_keys_refuse_before_start(self):
        with tempfile.TemporaryDirectory() as directory,patch('subprocess.Popen') as process:
            manifest=Path(directory)/'receipt.json';manifest.write_text('{"schema":1,"schema":2}')
            with self.assertRaises(guard.Refusal):installed.Session(manifest).verify('baseline','before_transition')
        process.assert_not_called()

    def test_receipt_writer_requires_explicit_attestation_and_real_format(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);output=root/'receipt.json'
            header=bytearray(64);header[:7]=b'\x7fELF\x02\x01\x01';header[16:18]=(3).to_bytes(2,'little');header[18:20]=(183).to_bytes(2,'little')
            for name in guard.NAMES:(root/name).write_bytes(header)
            with self.assertRaises(guard.Refusal):installed.write_receipt(root,18000,'a'*40,output)
            value=installed.write_receipt(root,18000,'a'*40,output,attested=True)
            self.assertEqual(value['sha256']['lamp-world'],hashlib.sha256(header).hexdigest())
            with self.assertRaises(FileExistsError):installed.write_receipt(root,18000,'a'*40,output,attested=True)
            (root/'lamp-world').write_text('not an ELF')
            with self.assertRaises(guard.Refusal):installed.write_receipt(root,18000,'a'*40,root/'other',attested=True)


if __name__=='__main__': unittest.main()
