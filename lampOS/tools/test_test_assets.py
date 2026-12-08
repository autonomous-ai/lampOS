#!/usr/bin/env python3
"""Offline destination and publication controls, including the 11 review cases."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().with_name('test-assets.sh')
BODY = b'audit synthetic bytes\n'
SHA = hashlib.sha256(BODY).hexdigest()


class Assets(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='test-assets-')
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.bin = self.root / 'bin'
        self.bin.mkdir()
        self.log = self.root / 'calls.jsonl'
        self.log.write_text('')
        self.env = {**os.environ, 'PATH': str(self.bin) + os.pathsep + os.environ['PATH'],
                    'CALL_LOG': str(self.log), 'TMPDIR': str(self.root)}
        self.env.pop('CURL_MODE', None)
        self.env.pop('SWAP_LEAF', None)
        self.env.pop('SWAP_TARGET', None)
        (self.bin / 'curl').write_text('''#!/usr/bin/env python3
import json, os, pathlib, sys
args = sys.argv[1:]
with open(os.environ['CALL_LOG'], 'a') as f:
    f.write(json.dumps(['curl', args]) + '\\n')
mode = os.environ.get('CURL_MODE', '')
body = b'bad bytes' if mode == 'bad' else b'audit synthetic bytes\\n'
output = args[args.index('-o') + 1]
if output == '-':
    sys.stdout.buffer.write(body)
    sys.stdout.buffer.flush()
else:
    pathlib.Path(output).write_bytes(body)
if mode == 'swap':
    leaf = pathlib.Path(os.environ['SWAP_LEAF'])
    leaf.unlink(missing_ok=True)
    leaf.symlink_to(os.environ['SWAP_TARGET'])
sys.exit(22 if mode == 'fail' else 0)
''')
        (self.bin / 'gsutil').write_text('''#!/usr/bin/env python3
import json, os, sys
with open(os.environ['CALL_LOG'], 'a') as f:
    f.write(json.dumps(['gsutil', sys.argv[1:], sys.stdin.read() if '-I' in sys.argv else '']) + '\\n')
''')
        for p in self.bin.iterdir():
            p.chmod(0o755)

    def invoke(self, *args):
        self.log.write_text('')
        result = subprocess.run(['bash', str(SCRIPT), *map(str, args)], env=self.env,
                                capture_output=True, text=True, timeout=15)
        self.calls = [json.loads(line) for line in self.log.read_text().splitlines()]
        return result

    def fetch(self, path='nested/file.bin', dest=None, text=None):
        manifest = self.root / 'manifest.sha256'
        manifest.write_text(text if text is not None else f'{SHA}  {path}\n')
        return self.invoke('fetch', '--base', 'https://offline.invalid', manifest,
                           dest or self.root / 'dest')

    def invalid(self, path, sha=SHA):
        result = self.fetch(text=f'{SHA}  first.bin\n{sha}  {path}\n')
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(self.calls, [])
        self.assertFalse((self.root / 'dest').exists())

    def test_absolute(self):
        self.invalid('/elsewhere')

    def test_dotdot(self):
        self.invalid('a/../elsewhere')

    def test_bad_sha(self):
        self.invalid('ok.bin', 'z' * 64)

    def test_legal_download(self):
        result = self.fetch()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.root / 'dest/nested/file.bin').read_bytes(), BODY)
        self.assertEqual(len(self.calls), 1)
        self.assertFalse(list((self.root / 'dest').rglob('.test-assets-*')))

    def test_legal_kept(self):
        self.assertEqual(self.fetch().returncode, 0)
        result = self.fetch()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('kept 1, fetched 0', result.stdout)
        self.assertEqual(self.calls, [])

    def link_control(self, folder=False, matching=False):
        dest = self.root / 'dest'
        dest.mkdir()
        outside = self.root / 'outside'
        outside.mkdir()
        victim = outside / 'victim.bin'
        original = BODY if matching else b'original'
        victim.write_bytes(original)
        if folder:
            (dest / 'alias').symlink_to(outside, target_is_directory=True)
            path = 'alias/victim.bin'
        else:
            (dest / 'victim.bin').symlink_to(victim)
            path = 'victim.bin'
        result = self.fetch(dest=dest, text=f'{SHA}  first.bin\n{SHA}  {path}\n')
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(self.calls, [])
        self.assertEqual(victim.read_bytes(), original)
        self.assertFalse((dest / 'first.bin').exists())

    def test_directory_symlink(self):
        self.link_control(folder=True)

    def test_leaf_symlink(self):
        self.link_control()

    def test_matching_leaf_symlink(self):
        self.link_control(matching=True)

    def test_destination_root_symlink(self):
        outside = self.root / 'outside'
        outside.mkdir()
        link = self.root / 'dest'
        link.symlink_to(outside, target_is_directory=True)
        self.assertEqual(self.fetch(dest=link).returncode, 1)
        self.assertEqual(self.calls, [])
        self.assertEqual(list(outside.iterdir()), [])

    def test_destination_ancestor_symlink(self):
        outside = self.root / 'outside'
        outside.mkdir()
        link = self.root / 'alias'
        link.symlink_to(outside, target_is_directory=True)
        self.assertEqual(self.fetch(dest=link / 'new').returncode, 1)
        self.assertEqual(self.calls, [])
        self.assertEqual(list(outside.iterdir()), [])

    def test_destination_parent_component(self):
        outside = self.root / 'outside'
        outside.mkdir()
        alias = self.root / 'alias'
        alias.symlink_to(outside, target_is_directory=True)
        result = self.fetch(dest=alias / '..' / 'dest')
        self.assertEqual(result.returncode, 1)
        self.assertEqual(self.calls, [])
        self.assertFalse((self.root / 'dest').exists())

    def test_hardlink_replace_keeps_other_name(self):
        outside = self.root / 'outside.bin'
        outside.write_bytes(b'original')
        dest = self.root / 'dest'
        dest.mkdir()
        os.link(outside, dest / 'file.bin')
        self.assertEqual(self.fetch('file.bin').returncode, 0)
        self.assertEqual(outside.read_bytes(), b'original')
        self.assertEqual((dest / 'file.bin').read_bytes(), BODY)

    def test_dangling_symlink(self):
        dest = self.root / 'dest'
        dest.mkdir()
        (dest / 'file.bin').symlink_to(self.root / 'missing')
        self.assertEqual(self.fetch('file.bin').returncode, 1)
        self.assertEqual(self.calls, [])
        self.assertFalse((self.root / 'missing').exists())

    def test_nonregular_leaf(self):
        dest = self.root / 'dest'
        dest.mkdir()
        os.mkfifo(dest / 'file.bin')
        self.assertEqual(self.fetch('file.bin').returncode, 1)
        self.assertEqual(self.calls, [])

    def replacement(self, mode, success=False):
        dest = self.root / 'dest'
        dest.mkdir()
        leaf = dest / 'file.bin'
        leaf.write_bytes(b'original')
        original_inode = leaf.stat().st_ino
        self.env['CURL_MODE'] = mode
        result = self.fetch('file.bin')
        self.assertEqual(result.returncode, 0 if success else 1, result.stderr)
        self.assertEqual(leaf.read_bytes(), BODY if success else b'original')
        if success:
            self.assertNotEqual(leaf.stat().st_ino, original_inode)
        else:
            self.assertEqual(leaf.stat().st_ino, original_inode)
        self.assertEqual(sorted(p.name for p in dest.iterdir()), ['file.bin'])

    def test_atomic_replace(self):
        self.replacement('', success=True)

    def test_hash_failure_preserves_file(self):
        self.replacement('bad')

    def test_download_failure_preserves_file(self):
        self.replacement('fail')

    def test_leaf_changed_during_download(self):
        dest = self.root / 'dest'
        dest.mkdir()
        outside = self.root / 'outside.bin'
        outside.write_bytes(b'original')
        self.env.update(CURL_MODE='swap', SWAP_LEAF=str(dest / 'file.bin'), SWAP_TARGET=str(outside))
        self.assertEqual(self.fetch('file.bin').returncode, 1)
        self.assertEqual(outside.read_bytes(), b'original')
        self.assertFalse(list(dest.glob('.test-assets-*')))

    def test_url_escaped(self):
        self.assertEqual(self.fetch('a b/#question?.bin').returncode, 0)
        self.assertEqual(self.calls[0][1][-1], 'https://offline.invalid/a%20b/%23question%3F.bin')

    def media(self):
        media = self.root / 'media'
        for name in ['synthetic.png', 'faces/person.png', 'profile/image.png',
                     'out/image.png', 'nested/out/image.png']:
            p = media / name
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(b'synthetic fixture; no image data')
        return media

    def assert_public_only(self, result):
        self.assertIn('/synthetic.png', result.stdout)
        for name in ('/faces/', '/profile/', '/out/', '/nested/out/'):
            self.assertNotIn(name, result.stdout)

    def test_push_default(self):
        result = self.invoke('push', self.media(), 'audit')
        self.assertEqual(result.returncode, 1)
        self.assertEqual(self.calls, [])
        self.assert_public_only(result)

    def test_push_dry(self):
        result = self.invoke('push', '--dry', self.media(), 'audit')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.calls, [])
        self.assert_public_only(result)

    def test_push_faces_root(self):
        result = self.invoke('push', '--dry', self.media() / 'faces', 'audit')
        self.assertEqual(result.returncode, 1)
        self.assertEqual(self.calls, [])
        self.assertNotIn('would upload', result.stdout)

    def test_push_other_private_roots(self):
        media = self.media()
        for name in ('out', 'profile'):
            with self.subTest(root=name):
                result = self.invoke('push', '--dry', str(media / name) + '/', 'audit')
                self.assertEqual(result.returncode, 1)
                self.assertEqual(self.calls, [])

    def test_push_yes_stub(self):
        media = self.media()
        result = self.invoke('push', '--yes', media, 'audit')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(self.calls), 3)
        self.assertEqual(self.calls[0][1][:2], ['-q', 'ls'])
        self.assertEqual(self.calls[1][2], str(media / 'synthetic.png') + '\n')
        self.assertTrue(self.calls[2][1][-1].endswith('/manifest.sha256'))

    def test_curl_local_file(self):
        # Exercise real curl's stdout contract without opening a network socket.
        (self.bin / 'curl').unlink()
        source = self.root / 'source'
        source.mkdir()
        (source / 'file.bin').write_bytes(BODY)
        manifest = self.root / 'manifest.sha256'
        manifest.write_text(f'{SHA}  file.bin\n')
        result = self.invoke('fetch', '--base', source.as_uri(), manifest, self.root / 'dest')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.root / 'dest/file.bin').read_bytes(), BODY)
        self.assertEqual(self.calls, [])

    def test_component_boundaries(self):
        media = self.root / 'generated'
        for name in ('layout/image.png', 'myfaces/image.png', 'aprofile/image.png'):
            p = media / name
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(BODY)
        result = self.invoke('push', '--dry', media, 'audit')
        self.assertEqual(result.returncode, 0, result.stderr)
        for name in ('layout', 'myfaces', 'aprofile'):
            self.assertIn('/' + name + '/image.png', result.stdout)

    def test_private_selected_alias(self):
        media = self.root / 'generated'
        media.mkdir()
        (media / 'image.png').write_bytes(BODY)
        alias = self.root / 'faces'
        alias.symlink_to(media, target_is_directory=True)
        self.assertEqual(self.invoke('push', '--dry', alias, 'audit').returncode, 1)
        self.assertEqual(self.calls, [])

    def test_private_physical_root_alias(self):
        media = self.media()
        alias = self.root / 'generated'
        alias.symlink_to(media / 'faces', target_is_directory=True)
        self.assertEqual(self.invoke('push', '--dry', alias, 'audit').returncode, 1)
        self.assertEqual(self.calls, [])


if __name__ == '__main__':
    unittest.main(verbosity=2)
