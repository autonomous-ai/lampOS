"""Offline bench only. Run from the pinned product checkout, not the helper branch."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile
import time

SHA = 'dab247114fa8023ee503c67349cfe678b8630c11'
URL = 'file:///opt/pai-bench/build/'


def require(ok, why):
    if not ok:
        raise SystemExit(why)


def guest_grant(root, envelope, public, key):
    rollout = runpy.run_path(str(root / '.github/scripts/lampos-rollout.py'))
    # The isolated guest has no lamp identity. Use its literal bench hostname.
    guest = hashlib.sha256(rollout['DOMAIN'] + b'm3-trusted-test').hexdigest()
    digest = hashlib.sha256(envelope.read_bytes()).hexdigest()
    now = int(time.time())
    der = key.with_suffix('.der')
    der.write_bytes(base64.b64decode(key.read_bytes(), validate=True))

    def sign(message):
        payload = key.with_suffix('.payload')
        payload.write_bytes(message)
        return subprocess.check_output(['openssl', 'pkeyutl', '-sign', '-rawin',
                                        '-inkey', der, '-keyform', 'DER', '-in', payload])

    return rollout['grant'](public, sign, channel='lamp-voice', sequence=21435,
                            github_envelope_sha256=digest, cdn_envelope_sha256=digest,
                            audience='gate', gate_ids=[guest], share_bps=10000,
                            revision=1, not_before=now-60, expires_at=now+6*3600)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('export', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    root = Path.cwd()
    require(subprocess.check_output(['git', 'rev-parse', 'HEAD']).decode().strip() == SHA,
            'wrong product checkout')
    subprocess.run(['git', 'diff', '--quiet', 'HEAD', '--'], check=True)
    proof = runpy.run_path(str(root / '.github/scripts/lampos-publish-proof.py'))
    pub = proof['PUBLISH']
    _, retained = proof['check'](args.export, proof['metadata']())
    runner = pub['Publisher'](args.export, root, {'PATH': os.environ['PATH']})
    dest = args.output.resolve()
    require(not dest.exists(), 'use an absent output folder')
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        runner.work = work = Path(tmp).resolve()
        stage = work / 'build'
        stage.mkdir()
        for name, expected in retained.items():
            shutil.copy2(args.export / name, stage / name)
            require(pub['file_info'](stage / name) == expected, 'export changed')
        runner.updater = tool = stage / 'lamp-update'
        tool.chmod(0o700)
        runner.command(tool, 'manifest', '--binaries', stage, '--deploy', root / 'os/deploy',
                       '--skills', root / 'skills', '--channel', 'lamp-voice', '--sequence', '21435',
                       '--commit', SHA, '--files-url', URL, '--models', root / 'os/deploy/product/models.json')
        envelope = stage / 'lampos-manifest.json'
        runner.public_key = work / 'key.pub'
        with tempfile.TemporaryDirectory(dir='/dev/shm') as ram:
            key = Path(ram) / 'test.key'
            key.write_bytes(base64.b64encode(subprocess.check_output(
                ['openssl', 'genpkey', '-algorithm', 'ed25519', '-outform', 'DER'])))
            runner.public_key.write_bytes(runner.command(tool, 'public-key', '--key-file', key))
            runner.command(tool, 'sign', '--key-file', key, '--manifest', stage / 'manifest.json',
                           '--out', envelope)
            manifest = runner.verified_manifest(envelope)
            public = base64.b64decode(runner.public_key.read_bytes())
            (stage / 'lampos-rollout.json').write_bytes(guest_grant(root, envelope, public, key))
        require((manifest['commit'], manifest['sequence'], manifest['files_url']) == (SHA, 21435, URL),
                'wrong guest identity')
        require(base64.b64decode(json.loads(envelope.read_bytes())['manifest'], validate=True) ==
                (stage / 'manifest.json').read_bytes(), 'signed bytes changed')
        require({f['name'] for f in manifest['files']} == set(retained) | {'lamp-product-skills'},
                'unexpected product inventory')
        for item in manifest['files'] + manifest['units']:
            name = item['name'] if 'name' in item else f"{item['lamp']}.{item['unit']}"
            require(pub['NAME'].fullmatch(name), 'invalid asset name')
            info = pub['file_info'](stage / name)
            require(info == {'size': item['size'], 'sha256': item['sha256']}, 'asset mismatch')
        receipt = dict(commit=SHA, tree=(args.export / 'TREE').read_text().strip(),
                       sequence=manifest['sequence'], files=len(manifest['files']),
                       units=len(manifest['units']), url=URL, envelope=pub['digest'](envelope),
                       public_fingerprint=hashlib.sha256(base64.b64decode(runner.public_key.read_bytes())).hexdigest())
        (work / 'receipt.json').write_text(json.dumps(receipt, indent=2) + '\n')
        dest.mkdir()
        for name in ['build', 'key.pub', 'receipt.json']:
            (work / name).rename(dest / name)
        print(json.dumps(receipt))


if __name__ == '__main__':
    main()
