"""Offline Monday build check. Reads a local ZIP and Git objects, never runs payloads."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import zipfile


def sha(data):
    return hashlib.sha256(data).hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def git(*args, **kwargs):
    return subprocess.check_output(['git', *args], **kwargs)


def compose(base, heads):
    """Apply the three reviewed PR changes to the announced base in a separate index."""
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, GIT_INDEX_FILE=str(Path(tmp) / 'index'))
        git('read-tree', base, env=env)
        for head in heads:
            fork = git('merge-base', base, head).decode().strip()
            patch = git('diff', '--no-ext-diff', '--binary', fork, head)
            require(patch, 'empty draft ' + head)
            git('apply', '--cached', '--3way', '--quiet', input=patch, env=env)
        return git('write-tree', env=env).decode().strip()


def inspect_archive(path, digest, tree, expected):
    with path.open('rb') as f:
        checksum = hashlib.sha256()
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            checksum.update(chunk)
        require(checksum.hexdigest() == digest, 'ZIP digest')
        with zipfile.ZipFile(f) as z:
            names = z.namelist()
            require(len(names) == len(set(names)) and set(names) == expected | {'TREE', 'SHA256SUMS'},
                    'unexpected, missing or duplicate ZIP entries')
            require(sum(i.file_size for i in z.infolist()) <= 2**30, 'oversized archive')
            require(z.read('TREE') == (tree + '\n').encode(), 'wrong built tree')
            sums = z.read('SHA256SUMS')
            binaries = {}
            for line in sums.decode('ascii').splitlines():
                match = re.fullmatch(r'([0-9a-f]{64})  (?:\./)?([\w.-]+)', line)
                require(match, 'malformed checksum')
                h, name = match.groups()
                require(name in expected and name not in binaries, 'unexpected or repeated checksum')
                b = z.read(name)
                require(sha(b) == h, 'checksum ' + name)
                require(len(b) >= 64 and b[:6] == b'\x7fELF\x02\x01' and b[18:20] == b'\xb7\x00',
                        'not little-endian ARM64 ELF ' + name)
                binaries[name] = dict(sha256=h, bytes=len(b))
            require(binaries.keys() == expected, 'missing checksum')
            return dict(artifact_sha256=digest, artifact_bytes=os.fstat(f.fileno()).st_size,
                        sha256sums_sha256=sha(sums), binaries=binaries)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ('base', 'commit', 'digest', 'archive'):
        parser.add_argument(arg)
    args = parser.parse_args()
    require(not git('rev-parse', '--show-prefix').strip(), 'run from the repository root')
    pins = json.loads(Path(__file__).with_name('MONDAY-ARTIFACT-PINS.json').read_text())['artifacts']
    require([a['pr'] for a in pins] == [10349, 10354, 10359], 'wrong draft list')
    heads = [a['head'] for a in pins]
    require(all(re.fullmatch('[0-9a-f]{40}', x) for x in [args.base, args.commit, *heads]), 'full SHAs required')
    subprocess.run(['git', 'merge-base', '--is-ancestor', args.base, args.commit], check=True)
    tree = compose(args.base, heads)
    require(git('rev-parse', args.commit + '^{tree}').decode().strip() == tree, 'combined changes differ')
    inventory = inspect_archive(Path(args.archive), args.digest, tree, set(pins[0]['binaries']))
    paths = git('diff', '--name-only', args.base, tree, '--', 'lampOS/deploy/product').decode().splitlines()
    require(set(paths) == set().union(*(a['source_unit_files'] for a in pins)), 'unit list changed')
    units = {}
    for path in paths:
        data = git('show', tree + ':' + path)
        units[path] = dict(bytes=len(data), sha256=sha(data))
    print(json.dumps(dict(base=args.base, commit=args.commit, tree=tree, heads=heads,
                          source_unit_files=units, bookable=False, **inventory), indent=2, sort_keys=True))


if __name__ == '__main__':
    main()
