#!/usr/bin/env python3
"""Pinned, offline wake-model acceptance. Never accesses a lamp or plays audio."""
import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

DEFAULT_ROOT = Path.home() / 'lamp-research/tests-wake-accept-9251'
DEFAULT_BINARY = DEFAULT_ROOT / 'bin/lamp-name'
INPUT_SHA = 'c8b061d94a2be98f9b1607b56b0d0a0c8b664a865eb6e6d0ebe43d6834846a76'
BINARY_SHA = '4bbbdcb2b77d2fc26449ef5302ec5663eda166f2e5736bfcfdd773cb4773bd14'
MODEL_SHA = {
    'installed': '1d238ca7c468bc3b22d6de94155abaec422f7433693e0696302f20157e9af50f',
    'heylamp7': 'd09ea533d033a688f02ba625dce295bb93c66bf6f1707f77990df3a2697ecc35',
    'mel': 'ba2b0e0f8b7b875369a2c89cb13360ff53bac436f2895cced9f479fa65eb176f',
    'embedding': '70d164290c1d095d1d4ee149bc5e00543250a7316b59f31d056cff7bd3075c1f',
}
EXPECTED = {
    'installed': {'quiet_calls': 11, 'calls': 240, 'noncalls': 135, 'ami': 15},
    'heylamp7': {'quiet_calls': 25, 'calls': 339, 'noncalls': 25, 'ami': 6},
}
BARS = {'quiet_calls_min': 12, 'calls_min': 339, 'noncalls_max': 80, 'ami_max': 10}
ARTIFACTS = ('clips.stdout', 'clips.stderr', 'ami.stdout', 'ami.stderr')


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


# Capture once: queued jobs cannot relabel loaded code after an on-disk edit.
SUITE_SHA = sha(Path(__file__))


def write_json(path, value):
    Path(path).write_text(json.dumps(value, indent=2, sort_keys=True) + '\n')


def asset(root, name):
    path = Path(name)
    require(not path.is_absolute() and '..' not in path.parts, 'unsafe asset path')
    resolved = (root / path).resolve()
    require(resolved.is_relative_to(root.resolve()), 'asset outside input directory')
    return resolved


def validate_inputs(root):
    require(sha(root / 'manifest.json') == INPUT_SHA, 'input manifest hash mismatch')
    manifest = json.loads((root / 'manifest.json').read_text())
    require(manifest['schema'] == 'wake-accept-inputs/1', 'input schema mismatch')
    clips = manifest['clips']
    require(len(clips) == 800 and len({r['id'] for r in clips}) == 800, 'expected 800 unique clips')
    require(sum(r['label'] == 'call' for r in clips) == 400, 'expected 400 calls')
    require(sum(r['label'] == 'not-call' for r in clips) == 400, 'expected 400 non-calls')
    require(sum(r['quiet'] for r in clips) == 41, 'expected 41 quiet calls')
    for row in clips:
        require(not row['quiet'] or row['label'] == 'call', 'quiet subset must contain calls only')
        path = asset(root, row['path'])
        require(path.stat().st_size == row['samples'] * 2, 'PCM length mismatch: ' + row['id'])
        require(sha(path) == row['sha256'], 'PCM hash mismatch: ' + row['id'])
    for role, expected in MODEL_SHA.items():
        row = manifest['models'][role]
        require(row['sha256'] == expected and sha(asset(root, row['path'])) == expected,
                'reference/front-end hash mismatch: ' + role)
    ami = manifest['ami']
    require(ami['samples'] == 28589568, 'AMI duration mismatch')
    require(asset(root, ami['path']).stat().st_size == ami['samples'] * 2, 'AMI length mismatch')
    require(sha(asset(root, ami['path'])) == ami['sha256'], 'AMI hash mismatch')
    return manifest


def parse_output(path, expected):
    """Require complete, ordered file results; peaks never imply hearings."""
    require(path.stat().st_size <= 10_000_000, 'oversized replay output')
    results = {}
    current = 0
    events = []
    for line in path.read_text().splitlines():
        fields = line.split('\t')
        require(len(fields) == 4 and current < len(expected), 'malformed or extra replay row')
        name, kind, at_text, score_text = fields
        wanted, samples = expected[current]
        require(name == str(wanted), 'unexpected file/order in replay')
        at, score = float(at_text), float(score_text)
        require(math.isfinite(at) and 0 <= at <= samples / 16000 + .08, 'invalid event time')
        require(math.isfinite(score) and 0 <= score <= 1, 'invalid score')
        if kind == 'heard':
            require(score >= .90, 'hearing below the fixed bar')
            event = {'at_s': at, 'score': score}
            require(event not in events, 'duplicate hearing row')
            events.append(event)
        elif kind == 'highest':
            results[wanted.name] = {'heard': bool(events), 'events': events,
                                    'highest': {'at_s': at, 'score': score}}
            events = []
            current += 1
        else:
            raise ValueError('unexpected replay row kind')
    require(current == len(expected), 'incomplete replay output')
    return results


def expected_files(root, manifest, dataset):
    rows = manifest['clips'] if dataset == 'clips' else [manifest['ami']]
    return [(asset(root, r['path']), r['samples']) for r in rows]


def metrics(directory, root, manifest):
    clips = parse_output(directory / 'clips.stdout', expected_files(root, manifest, 'clips'))
    ami = parse_output(directory / 'ami.stdout', expected_files(root, manifest, 'ami'))
    hit = lambda row: clips[Path(row['path']).name]['heard']
    values = {
        'quiet_calls': sum(hit(r) for r in manifest['clips'] if r['quiet']),
        'calls': sum(hit(r) for r in manifest['clips'] if r['label'] == 'call'),
        'noncalls': sum(hit(r) for r in manifest['clips'] if r['label'] == 'not-call'),
        'ami': len(ami[Path(manifest['ami']['path']).name]['events']),
        'noncall_events': sum(len(clips[Path(r['path']).name]['events'])
                              for r in manifest['clips'] if r['label'] == 'not-call'),
    }
    return values, {'clips': clips, 'ami': ami}


def gate(values):
    checks = {
        'quiet_calls': values['quiet_calls'] >= BARS['quiet_calls_min'],
        'calls': values['calls'] >= BARS['calls_min'],
        'noncalls': values['noncalls'] <= BARS['noncalls_max'],
        'ami': values['ami'] <= BARS['ami_max'],
    }
    return {'verdict': 'PASS' if all(checks.values()) else 'FAIL', 'checks': checks}


def validate_reference(role, values):
    for key, wanted in EXPECTED[role].items():
        require(values[key] == wanted, f'{role} calibration mismatch for {key}: {values[key]} != {wanted}')


def identity(root, model_hash):
    return {'protocol': 'wake-accept/1', 'input_sha256': INPUT_SHA, 'binary_sha256': BINARY_SHA,
            'suite_sha256': SUITE_SHA, 'assets_root': str(root.resolve()),
            'model_sha256': model_hash, 'bar': .9, 'step_ms': 10, 'wake_gate': .03,
            'input_gain': 'off', 'quiet_below': None}


def verify_receipt(directory, wanted):
    receipt = json.loads((directory / 'receipt.json').read_text())
    require(receipt['identity'] == wanted, 'reference receipt identity mismatch')
    require(set(receipt['artifacts']) == set(ARTIFACTS), 'reference artifact list mismatch')
    for name in ARTIFACTS:
        require(sha(directory / name) == receipt['artifacts'][name], 'reference cache hash mismatch')
    require(set(receipt['runs']) == {'clips', 'ami'}, 'missing reference run')
    require(all(r['returncode'] == 0 for r in receipt['runs'].values()), 'failed reference run')
    return receipt


def run_model(role, model_file, runner, root, manifest, output, cache, timeout):
    model_hash = sha(model_file)
    wanted = identity(root, model_hash)
    directory = output / role
    directory.mkdir()
    key = hashlib.sha256(json.dumps(wanted, sort_keys=True).encode()).hexdigest()
    cached = cache / key
    reference = role in EXPECTED
    if reference and cached.exists():
        verify_receipt(cached, wanted)
        values, details = metrics(cached, root, manifest)
        validate_reference(role, values)
        for name in (*ARTIFACTS, 'receipt.json'):
            shutil.copyfile(cached / name, directory / name)
        print(f'{role}: verified cached reference', file=sys.stderr, flush=True)
        return {'sha256': model_hash, 'source': 'verified cache', 'metrics': values, 'details': details}
    models = directory / 'models'
    models.mkdir()
    for source, target in [(model_file, 'name.onnx'),
                           (asset(root, manifest['models']['mel']['path']), 'melspectrogram.onnx'),
                           (asset(root, manifest['models']['embedding']['path']), 'embedding_model.onnx')]:
        shutil.copyfile(source, models / target)
    snapshot_hashes = {'name.onnx': model_hash, 'melspectrogram.onnx': MODEL_SHA['mel'],
                       'embedding_model.onnx': MODEL_SHA['embedding']}
    for name, wanted_hash in snapshot_hashes.items():
        require(sha(models / name) == wanted_hash, 'model snapshot hash mismatch: ' + name)
    # This pinned detector takes the legacy gain key. Neither host prefix may
    # influence the comparison, including a PAI_ override of that key.
    env = {k: v for k, v in os.environ.items() if not k.startswith(('PAI_', 'LAMP_'))}
    env['LAMP_NAME_INPUT_GAIN'] = 'off'
    runs = {}
    for dataset in ('clips', 'ami'):
        files = expected_files(root, manifest, dataset)
        command = [str(runner), 'check', str(models), '--step-ms', '10', '--wake', '0.03',
                   *[str(path) for path, _ in files]]
        print(f'{role}: replaying {dataset} ({len(files)} files)', file=sys.stderr, flush=True)
        start = time.time()
        try:
            with (directory / f'{dataset}.stdout').open('w') as stdout, (directory / f'{dataset}.stderr').open('w') as stderr:
                completed = subprocess.run(command, stdout=stdout, stderr=stderr, env=env, timeout=timeout)
        except subprocess.TimeoutExpired:
            runs[dataset] = {'command': command, 'returncode': None, 'status': 'timeout',
                             'timeout_s': timeout, 'started_unix_s': start, 'elapsed_s': time.time() - start}
            write_json(directory / 'runs.json', runs)
            raise TimeoutError(f'{role}: {dataset} exceeded {timeout} seconds; see local receipts') from None
        runs[dataset] = {'command': command, 'returncode': completed.returncode,
                         'started_unix_s': start, 'elapsed_s': time.time() - start}
        write_json(directory / 'runs.json', runs)
        require(completed.returncode == 0, role + ': detector failed; see local stderr')
        parse_output(directory / f'{dataset}.stdout', files)
    for name, wanted_hash in snapshot_hashes.items():
        require(sha(models / name) == wanted_hash, 'model snapshot changed during replay: ' + name)
    values, details = metrics(directory, root, manifest)
    receipt = {'identity': wanted, 'runs': runs, 'artifacts': {name: sha(directory / name) for name in ARTIFACTS}}
    write_json(directory / 'receipt.json', receipt)
    if reference:
        validate_reference(role, values)
        cache.mkdir(parents=True, exist_ok=True)
        staging = Path(tempfile.mkdtemp(prefix='.incomplete-', dir=cache))
        try:
            for name in (*ARTIFACTS, 'receipt.json'):
                shutil.copyfile(directory / name, staging / name)
            try:
                staging.rename(cached)
            except OSError:
                if not cached.exists():
                    raise
                verify_receipt(cached, wanted)
        finally:
            if staging.exists():
                shutil.rmtree(staging)
    print(f'{role}: complete', file=sys.stderr, flush=True)
    return {'sha256': model_hash, 'source': 'fresh replay', 'metrics': values, 'details': details}


def render(report):
    rows = report['models']
    headings = ['Measurement at bar 0.90', 'Installed', 'Heylamp-7', 'Candidate', 'Candidate bar']
    lines = ['| ' + ' | '.join(headings) + ' |', '| --- | ---: | ---: | ---: | --- |']
    for key, name, count, bar in [
        ('quiet_calls', 'Quiet mic2 calls: offline far proxy', 41, '>= 12/41'),
        ('calls', 'All held-out mic2 calls', 400, '>= 339/400'),
        ('noncalls', 'Mic2 non-call clips with a wake', 400, '<= 80/400'),
        ('ami', 'AMI meeting wakes (29.7808 min)', None, '<= 10'),
    ]:
        values = [str(rows[role]['metrics'][key]) + (f'/{count}' if count else '')
                  for role in ('installed', 'heylamp7', 'candidate')]
        lines.append('| ' + ' | '.join([name, *values, bar]) + ' |')
    lines += ['', 'Candidate SHA-256: ' + rows['candidate']['sha256'],
              report['acceptance']['verdict'] + ' (offline acceptance only).',
              'Deciding live same-pose far gate: >= 9/10; NOT EVALUATED by this replay.',
              'Volume-45 mic2 capture replay: NOT RETAINED; source WAVs and journal scores are not substitutes.']
    return '\n'.join(lines) + '\n'


def execute(args):
    root = args.assets.expanduser().resolve()
    output = args.out.expanduser().resolve()
    output.mkdir(parents=True, mode=0o700)  # Existing evidence is never overwritten.
    try:
        require(sha(Path(__file__)) == SUITE_SHA, 'suite source changed after loading')
        shutil.copyfile(Path(__file__), output / 'wake_accept.py')
        require(sha(output / 'wake_accept.py') == SUITE_SHA, 'suite changed while snapshotting')
        manifest = validate_inputs(root)
        require(sha(args.binary) == BINARY_SHA, 'runner binary hash mismatch')
        runner = output / 'lamp-name'
        shutil.copyfile(args.binary, runner)
        runner.chmod(0o700)
        require(sha(runner) == BINARY_SHA, 'runner changed while copying')
        candidate = output / 'candidate.onnx'
        shutil.copyfile(args.candidate, candidate)
        candidate_hash = sha(candidate)
        if args.candidate_sha256:
            require(candidate_hash == args.candidate_sha256, 'candidate hash mismatch')
        files = {role: asset(root, manifest['models'][role]['path']) for role in EXPECTED}
        files['candidate'] = candidate
        models, errors = {}, {}
        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            jobs = {pool.submit(run_model, role, path, runner, root, manifest, output,
                                args.cache.expanduser().resolve(), args.timeout): role for role, path in files.items()}
            for future in as_completed(jobs):
                role = jobs[future]
                try:
                    models[role] = future.result()
                except Exception as exc:
                    errors[role] = f'{type(exc).__name__}: {exc}'
        require(not errors, 'replay incomplete: ' + json.dumps(errors, sort_keys=True))
        validate_inputs(root)
        require(sha(Path(__file__)) == SUITE_SHA, 'suite source changed during replay')
        require(sha(output / 'wake_accept.py') == SUITE_SHA, 'suite snapshot changed during replay')
        require(sha(runner) == BINARY_SHA, 'runner changed during replay')
        require(sha(candidate) == candidate_hash, 'candidate snapshot changed during replay')
        report = {'schema': 'wake-accept-report/1', 'input_sha256': INPUT_SHA,
                  'suite_sha256': SUITE_SHA, 'binary_sha256': BINARY_SHA,
                  'models': models, 'bars': BARS, 'acceptance': gate(models['candidate']['metrics']),
                  'live_same_pose_far': {'status': 'NOT_EVALUATED', 'minimum': 9, 'denominator': 10},
                  'volume45_capture_replay': {'status': 'NOT_RETAINED',
                       'evidence': 'https://github.com/autonomous-ai/physical-ai/issues/8907#issuecomment-7303998846'}}
        write_json(output / 'report.json', report)
        table = render(report)
        (output / 'table.md').write_text(table)
        print(table, end='')
        return 0 if report['acceptance']['verdict'] == 'PASS' else 1
    except Exception as exc:
        write_json(output / 'error.json', {'status': 'ERROR', 'error': f'{type(exc).__name__}: {exc}'})
        print('ERROR: no acceptance verdict; ' + str(exc), file=sys.stderr)
        return 2


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--candidate', type=Path, required=True, help='candidate ONNX classifier; copied before replay')
    parser.add_argument('--candidate-sha256', help='optional full expected candidate SHA-256')
    parser.add_argument('--out', type=Path, required=True, help='new evidence directory; must not exist')
    parser.add_argument('--assets', type=Path, default=DEFAULT_ROOT / 'assets')
    parser.add_argument('--binary', type=Path, default=DEFAULT_BINARY, help='must match the pinned host runner hash')
    parser.add_argument('--cache', type=Path, default=DEFAULT_ROOT / 'reference-cache')
    parser.add_argument('--jobs', type=int, choices=(1, 2), default=2)
    parser.add_argument('--timeout', type=int, default=3600, help='seconds per detector invocation')
    args = parser.parse_args()
    if args.timeout <= 0:
        parser.error('--timeout must be positive')
    if args.candidate_sha256 and (len(args.candidate_sha256) != 64 or
            any(c not in '0123456789abcdef' for c in args.candidate_sha256)):
        parser.error('--candidate-sha256 must be 64 lowercase hexadecimal characters')
    try:
        return execute(args)
    except (OSError, ValueError) as exc:
        print('ERROR: ' + str(exc), file=sys.stderr)
        return 2

if __name__ == '__main__':
    sys.exit(main())
