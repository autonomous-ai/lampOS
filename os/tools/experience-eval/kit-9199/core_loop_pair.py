"""Opt-in R0/R adapter. Construction and parsing never contact a device.

Only complete, explicit, whitelisted process show values establish switch
state. Unset and unknown defaults fail closed; unset skills ASK is never skip.
No raw shell output, environment dumps, arguments or journal text are retained.
"""
import copy
import hashlib
import json
import re
from pathlib import Path
import subprocess

import build_guard as guard
import run as runner

HERE = Path(__file__).resolve().parent
CORE = HERE.parent / 'core-loop-ab-1201/lamp-core-loop.sh'
# Set only after reviewing the producer for process-read/PID race handling.
SHOW_SCRIPT_SHA256 = 'c62258cd50e46ff73625090aa53b4d2b211b2da50696e575a7a1b4d32fb784cf'
ARMS = {'baseline': 'R0', 'new': 'R'}
PHASES = {'before_transition', 'after_transition', 'before_playback',
          'before_diagnostics', 'after_block'}
VOICE = ('LAMP_HEARD_CALL_TAKES_NEXT_LINE', 'LAMP_REMINDER_WAITS_FOR_POLICY',
         'LAMP_VOICE_WORLD_CONTEXT', 'LAMP_VOICE_ASK_POLICY', 'LAMP_VOICE_GOALS')
REMINDER = 'LAMP_REMINDER_WAITS_FOR_POLICY'
SECOND = 'LAMP_SECOND_PREPARED'
SIMPLE = 'LAMP_SIMPLE_CALL'
SKILLS = 'LAMP_SKILLS_ASK'
WORLD = 'LAMP_WORLD'
KEYS = {'lamp-voice': set(VOICE) | {SECOND, SIMPLE}, 'lamp-policy': {REMINDER},
        'lamp-skills': {REMINDER, SKILLS}, 'lamp-world': {WORLD}}
PATHS = {n: '/var/lib/lampos-core-loop-1201/'+n[5:]+'/'+n for n in guard.NAMES}
INSTALLED = {n: '/opt/lampOS/'+n[5:]+'/current/'+n for n in guard.NAMES}


def parse_show(text):
    """Strict parser for lamp-core-loop.sh's actual counts/state-only show.

    Neither a missing token nor explicit unset is interpreted as a default.
    The producer explicitly sets R0/R switches and reports process values.
    """
    if not isinstance(text, str) or len(text) > 8192:
        raise guard.Refusal('core_loop_show_invalid')
    units = {}
    lines = text.splitlines()
    if len(lines) != 4:
        raise guard.Refusal('core_loop_show_four_units_required')
    for line in lines:
        tokens = line.split()
        if len(tokens) < 2 or tokens[0] not in {n+':' for n in guard.NAMES}:
            raise guard.Refusal('core_loop_show_invalid_unit')
        name = tokens[0][:-1]
        if name in units or tokens[1] not in ('active', 'inactive', 'unknown', 'failed'):
            raise guard.Refusal('core_loop_show_invalid_state')
        fields = {}
        required = {'pid', 'path', 'running_sha256', 'values_from'} | KEYS[name]
        if name == 'lamp-policy':
            required.add('gate-by-rule')
        for token in tokens[2:]:
            key, sep, value = token.partition('=')
            if not sep or key not in required or key in fields:
                raise guard.Refusal('core_loop_show_unknown_or_duplicate_token')
            if key == 'pid':
                valid = re.fullmatch(r'0|[1-9][0-9]{0,9}', value) is not None
            elif key == 'path':
                valid = value in (PATHS[name], INSTALLED[name], '-')
            elif key == 'running_sha256':
                valid = value == '-' or guard.digest(value, 64)
            elif key == 'values_from':
                valid = value in ('process', 'none')
            elif key == 'gate-by-rule':
                valid = value in ('on', 'off')
            elif key == SKILLS:
                valid = value in ('skip', 'policy', 'unset')
            else:
                valid = value in ('on', 'off', 'unset', 'not-running')
            if not valid:
                raise guard.Refusal('core_loop_show_invalid_value')
            fields[key] = value
        if set(fields) != required:
            raise guard.Refusal('core_loop_show_missing_fields')
        units[name] = {'state': tokens[1], 'pid': int(fields['pid']),
                       'path': None if fields['path'] == '-' else fields['path'],
                       'running_sha256': None if fields['running_sha256'] == '-' else fields['running_sha256'],
                       'values_from': fields['values_from'],
                       'gate_by_rule': fields.get('gate-by-rule') == 'on',
                       'switches': {k: fields[k] for k in sorted(KEYS[name])}}
    return {'schema': 'core-loop-show/1', 'unit_count': len(units),
            'switch_count': sum(len(u['switches']) for u in units.values()), 'units': units}


def verify_show(show, proof, arm):
    if arm not in ('R0', 'R') or proof.get('status') != 'verified' or proof.get('arm') != arm:
        raise guard.Refusal('core_loop_show_requires_hash_proof')
    if 'running' not in proof:
        raise guard.Refusal('core_loop_show_requires_running_proof')
    on = arm == 'R'
    for name in guard.NAMES:
        unit = show['units'][name]
        running = proof['running'][name]
        if unit['pid'] != running['pid'] or unit['running_sha256'] != running['sha256']:
            raise guard.Refusal('core_loop_show_process_mismatch')
        if name == 'lamp-world' and not on:
            if (unit['state'] not in ('inactive', 'unknown') or running['active']
                    or running['pid'] != 0 or unit['values_from'] != 'none'):
                raise guard.Refusal('core_loop_show_world_not_stopped')
            if unit['switches'][WORLD] != 'not-running':
                raise guard.Refusal('core_loop_show_world_switch_contradiction')
            continue
        if (unit['state'] != 'active' or not running['active'] or unit['path'] != PATHS[name]
                or unit['values_from'] != 'process'):
            raise guard.Refusal('core_loop_show_running_state_mismatch')
        wanted = {k: 'on' if on else 'off' for k in KEYS[name]}
        if name == 'lamp-voice':
            wanted[SECOND] = 'off'
            wanted[SIMPLE] = 'on'
        if name == 'lamp-skills':
            wanted[SKILLS] = 'policy' if on else 'skip'
        if 'unset' in unit['switches'].values():
            raise guard.Refusal('core_loop_show_defaults_unverified')
        if unit['switches'] != wanted or unit['gate_by_rule']:
            raise guard.Refusal('core_loop_show_switch_contradiction')
    return {'status': 'verified', 'arm': arm, 'loop': 'on' if on else 'off',
            'show': show, 'integration_commit': proof['integration']['commit'],
            'running_sha256': {n: proof['running'][n]['sha256'] for n in guard.NAMES}}


def _unique_keys(pairs):
    value = {}
    for key, item in pairs:
        if key in value:
            raise ValueError('duplicate manifest key')
        value[key] = item
    return value


class Session:
    identity_key = 'integration'

    def __init__(self, *, manifest=guard.MANIFEST, repo=guard.REPO, core=CORE):
        self.manifest = Path(manifest)
        self.repo = Path(repo)
        self.core = Path(core)
        self._integration = None
        self._manifest_sha256 = None
        self.restoration = None

    def _refuse(self, reason, arm, phase, proof=None):
        evidence = copy.deepcopy(proof) if proof else {
            'integration': copy.deepcopy(self._integration), 'installed': None}
        evidence.pop('arm_verification', None)
        evidence.update(status='refused', reason=reason, arm=arm, phase=phase)
        raise guard.Refusal(reason, evidence) from None

    def _check_manifest(self, arm, phase):
        try:
            raw = self.manifest.read_bytes()
            value = guard.receipt(json.loads(raw, object_pairs_hook=_unique_keys))
            sha = hashlib.sha256(raw).hexdigest()
            if self._integration is None:
                guard.ancestry(value, self.repo)
                self._integration = copy.deepcopy(value)
                self._manifest_sha256 = sha
            elif sha != self._manifest_sha256 or value != self._integration:
                self._refuse('integration_receipt_changed_during_session', arm, phase)
        except guard.Refusal as error:
            self._refuse(error.reason, arm, phase)
        except (OSError, ValueError, subprocess.SubprocessError):
            self._refuse('integration_receipt_unavailable', arm, phase)
        return value

    def _shell(self, path, args, *, capture=False):
        # Arguments are fixed constants selected internally, never arbitrary input.
        script = path.read_bytes()
        if path == self.core and (SHOW_SCRIPT_SHA256 is None
                or hashlib.sha256(script).hexdigest() != SHOW_SCRIPT_SHA256):
            raise guard.Refusal('core_loop_show_producer_unverified')
        return subprocess.run(runner.SSH + ['bash -s -- '+ ' '.join(args)],
                              input=script.decode(), text=True, timeout=120, check=True,
                              stdout=subprocess.PIPE if capture else subprocess.DEVNULL,
                              stderr=subprocess.DEVNULL)

    def verify(self, arm, phase):
        if arm not in ARMS or phase not in PHASES:
            self._refuse('invalid_arm_or_phase', arm, phase)
        actual = ARMS[arm]
        proof = None
        try:
            self._check_manifest(arm, phase)
            proof = guard.verify(actual, phase, self._integration,
                                 manifest=self.manifest, repo=self.repo)
            if phase != 'before_transition':
                show = parse_show(self._shell(self.core, ['show'], capture=True).stdout)
                # Bracket show with binary/PID checks to reject a restart or arm change.
                after = guard.verify(actual, phase, self._integration,
                                     manifest=self.manifest, repo=self.repo)
                if proof.get('running') != after.get('running'):
                    self._refuse('core_loop_changed_during_show', arm, phase, proof)
                proof['arm_verification'] = verify_show(show, proof, actual)
                proof['arm_verification']['show_script_sha256'] = SHOW_SCRIPT_SHA256
            self._check_manifest(arm, phase)
            proof.update(arm=arm, observed_arm=actual, manifest_sha256=self._manifest_sha256)
            return proof
        except guard.Refusal as error:
            self._refuse(error.reason, arm, phase, error.evidence or proof)
        except (OSError, ValueError, subprocess.SubprocessError):
            self._refuse('core_loop_observation_failed', arm, phase, proof)

    def transition(self, arm):
        if arm not in ARMS:
            self._refuse('invalid_arm', arm, 'transition')
        self.verify(arm, 'before_transition')
        try:
            self._shell(self.core, ['arm', ARMS[arm]])
        except guard.Refusal as error:
            self._refuse(error.reason, arm, 'transition')
        except (OSError, subprocess.SubprocessError):
            self._refuse('core_loop_transition_failed', arm, 'transition')
        return self.verify(arm, 'after_transition')

    def restore(self):
        # Cleanup must run even when the manifest has drifted or disappeared.
        # This is installed-product restoration, never an R0 transition.
        proof = None
        self.restoration = None
        try:
            self._shell(HERE / 'lamp/baseline-core-loop.sh', [])
            self._shell(HERE / 'lamp/verify-core-loop.sh', ['baseline'])
            if self._integration is None:
                self._check_manifest('baseline', 'after_restore')
            remote = subprocess.run(runner.SSH + ['sudo -n python3 -'], input=guard.PROBE,
                                    capture_output=True, text=True, timeout=90, check=True)
            proof = guard.verify_snapshot(json.loads(remote.stdout), self._integration,
                                          'baseline', 'after_restore', self._integration)
            proof['restoration'] = 'installed_product'
            self.restoration = copy.deepcopy(proof)
            self._check_manifest('baseline', 'after_restore')
            return proof
        except guard.Refusal as error:
            self._refuse(error.reason, 'baseline', 'after_restore', proof or error.evidence)
        except (OSError, ValueError, subprocess.SubprocessError):
            self._refuse('core_loop_restore_failed', 'baseline', 'after_restore', proof)
