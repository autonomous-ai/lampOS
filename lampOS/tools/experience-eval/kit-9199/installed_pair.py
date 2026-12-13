"""Installed R0/R evaluation with artifact attestation and an owned controller.

Construction/plan mode is local and inert. Only explicit execution opens SSH.
The remote controller holds lamp-update's existing lock and owns its drop-ins.
"""
import argparse
import copy
import datetime
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import select
import shlex
import subprocess
import sys
import time

import build_guard as guard
import core_loop_pair as pair
import run as runner

HERE = Path(__file__).resolve().parent
SCRIPT = HERE / 'lamp/installed-core-loop.py'
MANIFEST = HERE / 'installed-core-loop-build.json'
NAMES = (*guard.NAMES, 'lamp-name')
ENDPOINT = 'LAMP_ENDPOINT_CALLED_QUESTION'
FLAGS = {**pair.KEYS, 'lamp-voice': pair.KEYS['lamp-voice'] | {ENDPOINT}, 'lamp-name': set()}
LIMIT = 128 * 1024


def receipt(value):
    if (not isinstance(value, dict) or set(value) != {'schema', 'build', 'sha256', 'capability'}
            or value.get('schema') != 'installed-core-loop-build/1'
            or value.get('capability') != 'core-loop-r0-r/1'):
        raise guard.Refusal('installed_loop_capability_receipt_required')
    identity = guard.build(value.get('build'))
    if set(value['build']) != {'sequence', 'commit'}:
        raise guard.Refusal('invalid_installed_loop_build')
    hashes = value.get('sha256')
    if not isinstance(hashes, dict) or set(hashes) != set(guard.NAMES):
        raise guard.Refusal('four_installed_loop_hashes_required')
    if any(not guard.digest(hashes[n], 64) for n in guard.NAMES):
        raise guard.Refusal('invalid_installed_loop_hash')
    return {**copy.deepcopy(value), 'build': identity}


def switches(arm):
    if arm not in ('R0', 'R'):
        raise guard.Refusal('invalid_installed_loop_arm')
    values = {n: {key: 'on' if arm == 'R' else 'off' for key in pair.KEYS[n]}
              for n in guard.NAMES}
    values['lamp-voice'].update({pair.SECOND: 'off', pair.SIMPLE: 'on'})
    values['lamp-skills'][pair.SKILLS] = 'policy' if arm == 'R' else 'skip'
    return values


def dropin_hashes(token):
    return {arm: {name: hashlib.sha256(
        ('# installed-core-loop/1 '+token+'\n[Service]\n'+
         ''.join('Environment='+k+'='+v+'\n' for k, v in sorted(values.items()))).encode()).hexdigest()
        for name, values in switches(arm).items()} for arm in ('R0', 'R')}


def verify_snapshot(state, attestation, observed, token, *, initial=None):
    """Return a safe proof only after validating identity, ownership and process state."""
    wanted_fields = {'installed', 'installed_sha256', 'installed_paths_sha256', 'boot_sha256',
                     'updater_lock', 'units', 'running', 'foreign_runtime', 'own', 'expected_own'}
    if observed not in ('initial', 'R0', 'R') or not isinstance(state, dict) or set(state) != wanted_fields:
        raise guard.Refusal('invalid_installed_loop_snapshot')
    if guard.build(state['installed']) != attestation['build'] or state['installed'] != attestation['build']:
        raise guard.Refusal('installed_build_does_not_equal_loop_receipt')
    if state['updater_lock'] is not True or state['foreign_runtime'] is not False:
        raise guard.Refusal('installed_loop_exclusion_unverified')
    if not guard.digest(state['boot_sha256'], 64):
        raise guard.Refusal('installed_loop_boot_unverified')
    for key in ('installed_sha256', 'installed_paths_sha256', 'units', 'running'):
        if not isinstance(state[key], dict) or set(state[key]) != set(NAMES):
            raise guard.Refusal('installed_loop_five_units_required')
    expected = dropin_hashes(token)
    if state['expected_own'] != expected or not isinstance(state['own'], dict):
        raise guard.Refusal('installed_loop_dropin_contract_mismatch')
    if observed == 'initial':
        if state['own']:
            raise guard.Refusal('unexpected_installed_loop_dropin')
    else:
        if set(state['own']) != set(guard.NAMES):
            raise guard.Refusal('installed_loop_dropins_missing')
        for name in guard.NAMES:
            if state['own'][name] != {'owned': True, 'sha256': expected[observed][name]}:
                raise guard.Refusal('installed_loop_dropin_changed')
    if initial is not None:
        for key in ('installed', 'installed_sha256', 'installed_paths_sha256', 'boot_sha256', 'units'):
            if state[key] != initial[key]:
                raise guard.Refusal('installed_product_changed_during_pair')
    for name in NAMES:
        disk = state['installed_sha256'][name]
        unit = state['units'][name]
        item = state['running'][name]
        if (not guard.digest(disk, 64) or not guard.digest(state['installed_paths_sha256'][name], 64)
                or not isinstance(unit, dict) or set(unit) != {'installed', 'reload_needed', 'config_sha256'}
                or unit['installed'] is not True or unit['reload_needed'] is not False
                or not guard.digest(unit['config_sha256'], 64)):
            raise guard.Refusal('installed_loop_unit_or_binary_unverified')
        if name in guard.NAMES and disk != attestation['sha256'][name]:
            raise guard.Refusal(name+'_installed_sha256_mismatch')
        if (not isinstance(item, dict) or set(item) != {'pid', 'active', 'source', 'sha256', 'starttime', 'flags', 'gate_by_rule'}
                or type(item['pid']) is not int or item['pid'] < 0 or type(item['active']) is not bool
                or type(item['gate_by_rule']) is not bool or not isinstance(item['flags'], dict)
                or set(item['flags']) != FLAGS[name]
                or any(v not in ('on', 'off', 'unset', 'skip', 'policy') for v in item['flags'].values())):
            raise guard.Refusal('installed_loop_process_unverified')
        if item['gate_by_rule']:
            raise guard.Refusal('installed_loop_gate_by_rule_conflict')
        active = (observed == 'R' if observed != 'initial' else
                  initial['running'][name]['active'] if initial else item['active']) if name == 'lamp-world' else True
        if not active:
            if item != {'pid': 0, 'active': False, 'source': 'none', 'sha256': None,
                        'starttime': None, 'flags': {k: 'unset' for k in FLAGS[name]}, 'gate_by_rule': False}:
                raise guard.Refusal('installed_loop_world_not_stopped')
            continue
        if (not item['active'] or item['pid'] <= 0 or type(item['starttime']) is not int
                or item['starttime'] < 0 or item['source'] != 'installed' or item['sha256'] != disk):
            raise guard.Refusal(name+'_installed_process_mismatch')
        want = dict(initial['running'][name]['flags']) if initial else dict(item['flags'])
        if observed != 'initial' and name in guard.NAMES:
            want.update(switches(observed)[name])
        if item['flags'] != want:
            raise guard.Refusal(name+'_installed_switch_mismatch')
    return {'status': 'verified', 'installed': copy.deepcopy(state['installed']),
            'installed_pair': copy.deepcopy(attestation), 'running': copy.deepcopy(state['running']),
            'installed_sha256': copy.deepcopy(state['installed_sha256']),
            'boot_sha256': state['boot_sha256'], 'updater_lock': True}


def verify_show(text, state, observed):
    show = pair.parse_show(text)
    for name in guard.NAMES:
        unit, proc = show['units'][name], state['running'][name]
        if unit['pid'] != proc['pid'] or unit['running_sha256'] != proc['sha256']:
            raise guard.Refusal('installed_loop_show_process_mismatch')
        if unit['path'] != pair.INSTALLED[name]:
            raise guard.Refusal('installed_loop_show_not_installed')
        if not proc['active']:
            if (name != 'lamp-world' or unit['state'] != 'inactive' or unit['values_from'] != 'none'
                    or unit['switches'] != {pair.WORLD: 'not-running'}):
                raise guard.Refusal('installed_loop_show_world_mismatch')
        elif (unit['state'] != 'active' or unit['values_from'] != 'process'
              or unit['switches'] != {k: proc['flags'][k] for k in pair.KEYS[name]}):
            raise guard.Refusal('installed_loop_show_switch_mismatch')
        if unit['gate_by_rule']:
            raise guard.Refusal('installed_loop_show_gate_conflict')
    return {'status': 'verified', 'arm': observed,
            'loop': 'off' if observed == 'R0' else 'on' if observed == 'R' else 'initial',
            'show': show, 'show_script_sha256': pair.SHOW_SCRIPT_SHA256}


class Session:
    identity_key = 'installed_pair'

    def __init__(self, manifest=MANIFEST, *, script=SCRIPT, core=pair.CORE):
        self.path, self.script, self.core = Path(manifest), Path(script), Path(core)
        self._receipt = self._receipt_hash = None
        self._source = self._source_hash = self._show = None
        self._initial = self._snapshot = self._process = None
        self._current = 'initial'
        self._may_own = False
        self._token = secrets.token_hex(16)
        self.restoration = None

    def _refuse(self, reason, arm, phase):
        raise guard.Refusal(reason, {'status': 'refused', 'reason': reason, 'arm': arm, 'phase': phase,
            'installed': copy.deepcopy(self._snapshot['installed']) if self._snapshot else None,
            'installed_pair': copy.deepcopy(self._receipt)}) from None

    def _check_files(self):
        try:
            with self.path.open('rb') as stream:
                data = stream.read(16385)
            if len(data) > 16384:
                raise guard.Refusal('installed_loop_receipt_too_large')
            value = receipt(json.loads(data, object_pairs_hook=pair._unique_keys))
            digest = hashlib.sha256(data).hexdigest()
            source, show = self.script.read_text(), self.core.read_text()
            if hashlib.sha256(show.encode()).hexdigest() != pair.SHOW_SCRIPT_SHA256:
                raise guard.Refusal('core_loop_show_producer_unverified')
            if self._receipt is None:
                self._receipt, self._receipt_hash = value, digest
                self._source, self._show = source, show
                self._source_hash = hashlib.sha256(source.encode()).hexdigest()
            elif digest != self._receipt_hash or source != self._source or show != self._show:
                raise guard.Refusal('installed_loop_session_inputs_changed')
        except (OSError, ValueError):
            raise guard.Refusal('installed_loop_receipt_or_script_unavailable') from None

    def _exchange(self, request):
        process = self._process
        if process is None or process.poll() is not None:
            raise guard.Refusal('installed_loop_controller_unavailable')
        payload = (json.dumps(request, allow_nan=False, separators=(',', ':'))+'\n').encode()
        if len(payload) > LIMIT:
            raise guard.Refusal('installed_loop_request_too_large')
        deadline = time.monotonic() + 180
        try:
            pending = memoryview(payload)
            while pending:
                left = deadline-time.monotonic()
                if left <= 0 or not select.select([], [process.stdin], [], left)[1]:
                    raise guard.Refusal('installed_loop_controller_timeout')
                try:
                    n = os.write(process.stdin.fileno(), pending[:8192])
                except BlockingIOError:
                    continue
                if n <= 0:
                    raise guard.Refusal('installed_loop_controller_closed')
                pending = pending[n:]
            raw = bytearray()
            while not raw.endswith(b'\n'):
                left = deadline-time.monotonic()
                if left <= 0 or not select.select([process.stdout], [], [], left)[0]:
                    raise guard.Refusal('installed_loop_controller_timeout')
                chunk = os.read(process.stdout.fileno(), min(8192, LIMIT-len(raw)))
                if not chunk or len(raw)+len(chunk) >= LIMIT:
                    raise guard.Refusal('installed_loop_controller_protocol')
                raw.extend(chunk)
            result = json.loads(raw, object_pairs_hook=pair._unique_keys)
            if not isinstance(result, dict) or result.get('ok') is not True:
                reason = result.get('reason') if isinstance(result, dict) else None
                raise guard.Refusal(reason if isinstance(reason, str) and re.fullmatch('[a-z0-9_]{1,96}', reason)
                                    else 'installed_loop_controller_failed')
            if set(result) != {'ok', 'snapshot', 'show'}:
                raise guard.Refusal('installed_loop_controller_protocol')
            return result
        except (OSError, ValueError):
            raise guard.Refusal('installed_loop_controller_io_failed') from None

    def _start(self):
        now = datetime.datetime.now()
        if 7 <= now.hour < 22:
            raise guard.Refusal('installed_loop_requires_night')
        end = now.replace(hour=7, minute=0, second=0, microsecond=0)
        if now.hour >= 22:
            end += datetime.timedelta(days=1)
        self._process = subprocess.Popen(runner.SSH+['sudo -n python3 -u -c '+shlex.quote(self._source)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        os.set_blocking(self._process.stdin.fileno(), False)
        os.set_blocking(self._process.stdout.fileno(), False)
        return self._exchange({'action': 'begin', 'token': self._token, 'receipt': self._receipt,
            'show_source': self._show, 'show_sha256': pair.SHOW_SCRIPT_SHA256, 'deadline': end.timestamp()})

    def _accept(self, response, observed, arm, phase):
        state = response['snapshot']
        evidence = verify_snapshot(state, self._receipt, observed, self._token, initial=self._initial)
        shown = verify_show(response['show'], state, observed)
        if self._initial is None:
            if observed != 'initial':
                raise guard.Refusal('installed_loop_initial_state_missing')
            self._initial = copy.deepcopy(state)
        self._snapshot = copy.deepcopy(state)
        evidence.update(arm=arm, observed_arm=observed, phase=phase,
            manifest_sha256=self._receipt_hash, controller_sha256=self._source_hash,
            arm_verification=shown)
        return evidence

    def verify(self, arm, phase):
        if arm not in pair.ARMS or phase not in pair.PHASES:
            self._refuse('invalid_arm_or_phase', arm, phase)
        try:
            self._check_files()
            if self._process is None:
                initial = self._start()
                self._accept(initial, 'initial', arm, 'initial')
            observed = self._current if phase == 'before_transition' else pair.ARMS[arm]
            proof = self._accept(self._exchange({'action': 'probe'}), observed, arm, phase)
            self._check_files()
            return proof
        except guard.Refusal as error:
            self._refuse(error.reason, arm, phase)
        except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError):
            self._refuse('installed_loop_observation_failed', arm, phase)

    def transition(self, arm):
        self.verify(arm, 'before_transition')
        self._may_own = True  # A lost reply can follow partial remote writes.
        try:
            response = self._exchange({'action': 'arm', 'arm': pair.ARMS[arm], 'approved': self._snapshot})
            self._current = pair.ARMS[arm]
            return self._accept(response, self._current, arm, 'after_transition')
        except guard.Refusal as error:
            self._refuse(error.reason, arm, 'transition')

    def restore(self):
        if not self._may_own:
            return {'status': 'not_needed', 'phase': 'after_restore', 'restoration': 'not_mutated'}
        try:
            response = self._exchange({'action': 'restore'})
            proof = self._accept(response, 'initial', 'baseline', 'after_restore')
            proof['restoration'] = 'initial_installed_configuration_and_world_state'
            self._current, self._may_own = 'initial', False
            self.restoration = copy.deepcopy(proof)
            return proof
        except guard.Refusal as error:
            self._refuse(error.reason, 'baseline', 'after_restore')

    def close(self):
        process, self._process = self._process, None
        if process is None:
            return
        try:
            try:
                process.stdin.close()  # EOF invokes the remote controller's finally cleanup.
            except OSError:
                pass  # Still reap it and check the exit status after a broken pipe.
            try:
                code = process.wait(timeout=180)
            except subprocess.TimeoutExpired:
                process.terminate()
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=3)
                raise guard.Refusal('installed_loop_controller_cleanup_unverified') from None
            if code != 0 or self._may_own:
                raise guard.Refusal('installed_loop_controller_cleanup_unverified')
        finally:
            process.stdout.close()


def write_receipt(binaries, sequence, commit, output, *, attested=False):
    """The build owner explicitly attests tested semantics for these exact artifacts."""
    if not attested:
        raise guard.Refusal('reviewed_r0_r_capability_attestation_required')
    hashes = {}
    for name in guard.NAMES:
        path = Path(binaries)/name
        with path.open('rb') as stream:
            header = stream.read(64)
            if (len(header) != 64 or header[:7] != b'\x7fELF\x02\x01\x01'
                    or int.from_bytes(header[18:20], 'little') != 183
                    or int.from_bytes(header[16:18], 'little') not in (2, 3)):
                raise guard.Refusal('installed_loop_artifact_not_arm64_elf')
            stream.seek(0)
            hashes[name] = hashlib.file_digest(stream, 'sha256').hexdigest()
    value = receipt({'schema': 'installed-core-loop-build/1', 'build': {'sequence': sequence, 'commit': commit},
                     'sha256': hashes, 'capability': 'core-loop-r0-r/1'})
    with Path(output).open('x') as stream:
        json.dump(value, stream, indent=2)
        stream.write('\n')
    return value


def main(argv=None):
    parser = argparse.ArgumentParser(description='Write an attested installed-loop receipt from local release artifacts; never contacts a lamp.')
    parser.add_argument('--binaries', type=Path, required=True)
    parser.add_argument('--sequence', type=int, required=True)
    parser.add_argument('--commit', required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--attest-reviewed-r0-r', action='store_true',
                        help='build owner confirms these exact artifacts implement the reviewed/tested R0/R contract')
    args = parser.parse_args(argv)
    try:
        write_receipt(args.binaries, args.sequence, args.commit, args.output, attested=args.attest_reviewed_r0_r)
    except (guard.Refusal, OSError, ValueError):
        parser.error('receipt not written: need reviewed R0/R artifacts, four ARM64 binaries, build identity and a new output path')
    print('Installed-loop receipt written; no lamp contacted.')
    return 0


if __name__ == '__main__':
    sys.exit(main())
