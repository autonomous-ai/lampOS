"""Pure/synthetic R0/R tests. No SSH, playback, device, build or GitHub calls."""
import copy
import hashlib
import shlex
import json
from pathlib import Path
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import build_guard as guard
import core_loop_pair as pair


def manifest():
    return {'schema': 'core-loop-build/1', 'branch': guard.BRANCH, 'commit': guard.MINIMUM_COMMIT,
            'base': {'sequence': 17097, 'commit': 'a'*40},
            'sha256': {n: str(i+1)*64 for i, n in enumerate(guard.NAMES)}}


def snapshot(arm='R'):
    m = manifest()
    installed = {n: '9'*64 for n in guard.NAMES}
    running = {n: {'pid': 100+i, 'active': True, 'source': 'integration',
                   'sha256': m['sha256'][n]} for i, n in enumerate(guard.NAMES)}
    if arm == 'baseline':
        for n in guard.NAMES:
            running[n].update(source='installed', sha256=installed[n])
    if arm in ('R0', 'baseline'):
        running['lamp-world'] = {'pid': 0, 'active': False, 'source': 'none', 'sha256': None}
    return {'installed': m['base'], 'installed_sha256': installed, 'staged': m['sha256'], 'running': running}


def show(arm='R'):
    lines = []
    for n in guard.NAMES:
        running = snapshot(arm)['running'][n]
        stopped = n == 'lamp-world' and arm == 'R0'
        values = {k: 'on' if arm == 'R' else 'off' for k in pair.KEYS[n]}
        if stopped: values[pair.WORLD] = 'not-running'
        if n == 'lamp-voice':
            values[pair.SECOND] = 'off'
            values[pair.SIMPLE] = 'on'
        if n == 'lamp-skills': values[pair.SKILLS] = 'policy' if arm == 'R' else 'skip'
        lines.append(n+': '+('inactive' if stopped else 'active')+
                     ' pid='+str(running['pid'])+' path='+('-' if stopped else pair.PATHS[n])+
                     ' running_sha256='+(running['sha256'] or '-')+
                     ' values_from='+('none' if stopped else 'process')+' '+
                     ' '.join(k+'='+v for k, v in sorted(values.items()))+
                     (' gate-by-rule=off' if n == 'lamp-policy' else ''))
    return '\n'.join(lines)+'\n'


def proof(arm='R', phase='before_playback'):
    return guard.verify_snapshot(snapshot(arm), manifest(), arm, phase)


class GuardPairTests(unittest.TestCase):
    def test_same_three_integration_binaries_and_world_rule(self):
        for arm in ('R0', 'R'):
            got = proof(arm)
            self.assertEqual(got['status'], 'verified')
            for n in guard.NAMES[:3]: self.assertEqual(got['running'][n]['source'], 'integration')
        for arm in ('R0', 'R'):
            for n in guard.NAMES[:3]:
                for change in ({'source': 'installed'}, {'sha256': 'f'*64}, {'pid': 0}, {'active': False}):
                    data = snapshot(arm); data['running'][n].update(change)
                    with self.subTest(arm=arm, name=n, change=change), self.assertRaises(guard.Refusal):
                        guard.verify_snapshot(data, manifest(), arm, 'before_playback')

    def test_world_running_in_r0_or_missing_in_r_rejected(self):
        for arm, other in [('R0', 'R'), ('R', 'R0')]:
            data = snapshot(arm); data['running']['lamp-world'] = snapshot(other)['running']['lamp-world']
            with self.assertRaises(guard.Refusal): guard.verify_snapshot(data, manifest(), arm, 'after_block')
        for change in ({'pid': 1}, {'active': True}, {'sha256': '4'*64}, {'source': 'integration'}):
            data = snapshot('R0'); data['running']['lamp-world'].update(change)
            with self.assertRaises(guard.Refusal): guard.verify_snapshot(data, manifest(), 'R0', 'after_block')

    def test_installed_base_and_all_staged_hash_gates_remain(self):
        for arm in ('R0', 'R'):
            for phase in ('before_transition', 'before_playback'):
                for n in guard.NAMES:
                    data = snapshot(arm); data['staged'][n] = None
                    with self.assertRaises(guard.Refusal): guard.verify_snapshot(data, manifest(), arm, phase)
                data = snapshot(arm); data['installed']['commit'] = 'b'*40
                with self.assertRaises(guard.Refusal): guard.verify_snapshot(data, manifest(), arm, phase)

    def test_mixed_manifest_rejected(self):
        other = manifest(); other['commit'] = 'b'*40
        with self.assertRaisesRegex(guard.Refusal, 'receipt_changed'):
            guard.verify_snapshot(snapshot('R0'), other, 'R0', 'before_transition', manifest())


class ShowTests(unittest.TestCase):
    def test_labels_require_both_show_and_hash_proof(self):
        for arm, label in [('R0', 'off'), ('R', 'on')]:
            got = pair.verify_show(pair.parse_show(show(arm)), proof(arm), arm)
            self.assertEqual(got['loop'], label)
            self.assertEqual(got['show']['unit_count'], 4)
            with self.assertRaises(guard.Refusal):
                pair.verify_show(pair.parse_show(show(arm)), proof(arm, 'before_transition'), arm)

    def test_missing_default_or_contradictory_switch_refuses(self):
        for arm in ('R0', 'R'):
            value = 'off' if arm == 'R0' else 'on'
            for key in pair.VOICE:
                for replacement in ('', key+'='+('on' if value == 'off' else 'off')):
                    text = show(arm).replace(key+'='+value, replacement, 1)
                    with self.assertRaises(guard.Refusal): pair.verify_show(pair.parse_show(text), proof(arm), arm)
            text = show(arm).replace(pair.SECOND+'=off', '')
            with self.assertRaisesRegex(guard.Refusal, 'missing_fields'):
                pair.verify_show(pair.parse_show(text), proof(arm), arm)

    def test_actual_legacy_show_format_missing_values_is_not_proof(self):
        text = '\n'.join(n+': active path='+pair.PATHS[n] for n in guard.NAMES)+'\n'
        with self.assertRaisesRegex(guard.Refusal, 'missing_fields'):
            pair.verify_show(pair.parse_show(text), proof(), 'R')

    def test_duplicate_missing_extra_unknown_and_secret_tokens_refused(self):
        cases = [show()+'PRIVATE_CANARY\n', show().replace('=on', '=PRIVATE_CANARY', 1),
                 show().replace('lamp-policy:', 'lamp-voice:'), '\n'.join(show().splitlines()[:3]),
                 show().replace(pair.SECOND+'=off', pair.SECOND+'=off '+pair.SECOND+'=on'),
                 show().replace(pair.SECOND+'=off', 'SECRET=PRIVATE_CANARY'),
                 show().replace(pair.PATHS['lamp-voice'], '/private/PRIVATE_CANARY')]
        for text in cases:
            with self.assertRaises(guard.Refusal) as caught: pair.parse_show(text)
            self.assertNotIn('PRIVATE_CANARY', str(caught.exception)+json.dumps(caught.exception.evidence))

    def test_world_and_gate_contradictions(self):
        cases = [('R0', show('R0').replace('lamp-world: inactive', 'lamp-world: active')),
                 ('R0', show('R0').replace('LAMP_WORLD=not-running', 'LAMP_WORLD=on')),
                 ('R', show().replace('lamp-world: active', 'lamp-world: inactive')),
                 ('R', show().replace('gate-by-rule=off', 'gate-by-rule=on')),
                 ('R0', show('R0').replace('LAMP_SKILLS_ASK=skip', 'LAMP_SKILLS_ASK=policy'))]
        for arm, text in cases:
            with self.assertRaises(guard.Refusal): pair.verify_show(pair.parse_show(text), proof(arm), arm)

    def test_pid_hash_provenance_and_unreadable_fail_closed(self):
        for old, new in [('pid=100', 'pid=999'), ('running_sha256='+'1'*64, 'running_sha256='+'f'*64),
                         ('values_from=process', 'values_from=none'),
                         ('values_from=process', 'values_from=unreadable'),
                         ('LAMP_SECOND_PREPARED=off', 'LAMP_SECOND_PREPARED=unreadable'),
                         ('LAMP_SIMPLE_CALL=on', 'LAMP_SIMPLE_CALL=off')]:
            with self.assertRaises(guard.Refusal):
                pair.verify_show(pair.parse_show(show().replace(old, new, 1)), proof(), 'R')

    def test_unset_always_refuses_including_known_source_and_skills_skip(self):
        for arm in ('R0', 'R'):
            for name in guard.NAMES:
                if arm == 'R0' and name == 'lamp-world':
                    continue
                for key in pair.KEYS[name]:
                    observed = pair.parse_show(show(arm))
                    observed['units'][name]['switches'][key] = 'unset'
                    with self.assertRaisesRegex(guard.Refusal, 'defaults_unverified'):
                        pair.verify_show(observed, proof(arm), arm)


class ActualShowContractTests(unittest.TestCase):
    def test_actual_local_show_with_mocked_processes_and_failed_read(self):
        source = pair.CORE.read_text()
        self.assertEqual(hashlib.sha256(source.encode()).hexdigest(), pair.SHOW_SCRIPT_SHA256)
        # Extract only show's definitions. Never execute the arm/install/restore cases.
        source = source[source.index('SW_VOICE='):source.index('\ncase "${1:-}" in')]
        for arm, fail_read in [('R0', False), ('R', False), ('R', True)]:
            data = snapshot(arm)
            unit_cases = []
            proc_cases = []
            for n in guard.NAMES:
                r = data['running'][n]
                unit_cases.append(n+') pid='+str(r['pid'])+'; ex='+shlex.quote(pair.PATHS[n])+';;')
                if not r['pid']:
                    continue
                values = pair.parse_show(show(arm))['units'][n]['switches']
                env = [k+'='+v for k, v in values.items() if v != 'unset']+['PRIVATE_TOKEN=PRIVATE_CANARY']
                proc_cases.append('/proc/'+str(r['pid'])+'/environ) '+
                                  ('return 1' if fail_read else "printf '%s\\0' "+' '.join(map(shlex.quote, env)))+';;')
                proc_cases.append("/proc/"+str(r["pid"])+"/exe) echo "+shlex.quote(r["sha256"])+";;")
            preamble = """
systemctl() {
  local op=$1 name=$2 pid ex
  case "$name" in
UNIT_CASES
    *) return 90;;
  esac
  if [ "$op" = is-active ]; then
    if [ "$pid" = 0 ]; then echo inactive; else echo active; fi
  elif [ "$op" = show ] && [ "$4" = MainPID ]; then echo "$pid"
  elif [ "$op" = show ] && [ "$4" = ExecStart ]; then echo "path=$ex ;"
  else return 91; fi
}
sudo() {
  [ "$1" = -n ] || return 92
  [ "$2" = cat ] || [ "$2" = sha256sum ] || return 93
  case "$3" in
PROC_CASES
    /proc/*/stat) echo '1 (lamp) S 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 123';;
    /proc/*/cmdline) printf '/synthetic/program\\0';;
    *) return 94;;
  esac
}
""".replace('UNIT_CASES', '\n'.join(unit_cases)).replace('PROC_CASES', '\n'.join(proc_cases))
            result = subprocess.run(['/bin/bash'], input=preamble+source+'\nshow\n',
                                    text=True, capture_output=True, check=True, timeout=15)
            self.assertNotIn('PRIVATE_CANARY', result.stdout+result.stderr)
            if fail_read:
                with self.assertRaises(guard.Refusal): pair.parse_show(result.stdout)
            else:
                got = pair.verify_show(pair.parse_show(result.stdout), proof(arm), arm)
                self.assertEqual(got['loop'], 'off' if arm == 'R0' else 'on')


class SessionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name)/'manifest.json'
        self.path.write_text(json.dumps(manifest()))
        self.session = pair.Session(manifest=self.path)
        self.ancestry = patch.object(guard, 'ancestry').start()
        self.addCleanup(patch.stopall)
        # Tripwire: every test must explicitly replace all executable subprocess paths.
        self.remote = patch.object(pair.subprocess, 'run', side_effect=AssertionError('unexpected subprocess')).start()

    def mocked_verify(self, arm, phase, expected, **kwargs):
        self.assertEqual(expected, manifest())
        return proof(arm, phase)

    def test_constructor_has_no_io(self):
        with patch.object(Path, 'read_bytes', side_effect=AssertionError('read')):
            pair.Session()
        self.remote.assert_not_called()

    def test_preflight_does_not_label_or_call_show(self):
        with patch.object(guard, 'verify', side_effect=self.mocked_verify), patch.object(self.session, '_shell') as shell:
            got = self.session.verify('baseline', 'before_transition')
        self.assertNotIn('arm_verification', got); shell.assert_not_called()

    def test_transition_mapping_and_closed_labels(self):
        for arm, actual in pair.ARMS.items():
            with patch.object(guard, 'verify', side_effect=self.mocked_verify), \
                 patch.object(self.session, '_shell', return_value=SimpleNamespace(stdout=show(actual))) as shell:
                got = self.session.transition(arm)
            self.assertEqual(shell.call_args_list[0].args, (self.session.core, ['arm', actual]))
            self.assertEqual(got['arm_verification']['loop'], 'off' if arm == 'baseline' else 'on')
            self.assertEqual(got['integration'], manifest())

    def test_manifest_bytes_or_identity_drift_and_duplicate_keys_refuse(self):
        self.session._check_manifest('baseline', 'before_transition')
        original = self.path.read_text()
        for text in (original+'\n', original.replace('"commit": "'+guard.MINIMUM_COMMIT, '"commit": "'+'b'*40),
                     original.replace('"schema":', '"schema": "x", "schema":')):
            self.path.write_text(text)
            with self.assertRaises(guard.Refusal): self.session.verify('new', 'before_transition')
        self.path.unlink()
        with self.assertRaises(guard.Refusal): self.session.verify('new', 'before_transition')
        self.remote.assert_not_called()

    def test_drift_during_observation_removes_label(self):
        def shell(*args, **kwargs):
            self.path.write_text(self.path.read_text()+'\n')
            return SimpleNamespace(stdout=show())
        with patch.object(guard, 'verify', side_effect=self.mocked_verify), patch.object(self.session, '_shell', side_effect=shell):
            with self.assertRaisesRegex(guard.Refusal, 'receipt_changed') as caught:
                self.session.verify('new', 'before_playback')
        self.assertNotIn('arm_verification', caught.exception.evidence)

    def test_restart_during_show_is_not_labelled(self):
        changed = proof(); changed['running']['lamp-voice']['pid'] += 1
        with patch.object(guard, 'verify', side_effect=[proof(), changed]), \
             patch.object(self.session, '_shell', return_value=SimpleNamespace(stdout=show())):
            with self.assertRaisesRegex(guard.Refusal, 'changed_during_show'):
                self.session.verify('new', 'after_block')

    def test_restore_runs_installed_script_and_verifies_installed_not_r0(self):
        self.session._check_manifest('baseline', 'before_transition')
        with patch.object(self.session, '_shell') as shell, \
             patch.object(pair.subprocess, 'run', return_value=SimpleNamespace(stdout=json.dumps(snapshot('baseline')))):
            got = self.session.restore()
        self.assertEqual(shell.call_args_list[0].args, (pair.HERE/'lamp/baseline-core-loop.sh', []))
        self.assertEqual(got['restoration'], 'installed_product')
        self.assertNotIn('arm_verification', got)
        for name in guard.NAMES[:3]: self.assertEqual(got['running'][name]['source'], 'installed')
        with patch.object(self.session, '_shell'), \
             patch.object(pair.subprocess, 'run', return_value=SimpleNamespace(stdout=json.dumps(snapshot('R0')))):
            with self.assertRaises(guard.Refusal): self.session.restore()

    def test_restore_still_runs_on_manifest_drift_and_retains_installed_observation(self):
        self.session._check_manifest('baseline', 'before_transition'); self.path.unlink()
        with patch.object(self.session, '_shell') as shell, \
             patch.object(pair.subprocess, 'run', return_value=SimpleNamespace(stdout=json.dumps(snapshot('baseline')))):
            with self.assertRaises(guard.Refusal) as caught: self.session.restore()
        self.assertEqual(caught.exception.evidence['restoration'], 'installed_product')
        self.assertEqual(shell.call_count, 2)
        self.assertEqual(self.session.restoration['status'], 'verified')

    def test_unreviewed_show_producer_never_runs(self):
        script = Path(self.temp.name)/'core.sh'; script.write_text('echo unreviewed')
        session = pair.Session(manifest=self.path, core=script)
        with self.assertRaisesRegex(guard.Refusal, 'producer_unverified'):
            session._shell(script, ['show'], capture=True)
        self.remote.assert_not_called()

    def test_remote_failure_does_not_leak_raw_output(self):
        with patch.object(guard, 'verify', side_effect=self.mocked_verify), \
             patch.object(self.session, '_shell', side_effect=subprocess.CalledProcessError(1, [], output='PRIVATE_CANARY')):
            with self.assertRaises(guard.Refusal) as caught: self.session.transition('new')
        self.assertNotIn('PRIVATE_CANARY', json.dumps(caught.exception.evidence))


if __name__ == '__main__': unittest.main()
