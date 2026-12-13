import tempfile
import unittest
import warnings
import zipfile
from pathlib import Path

from verify_monday_build import inspect_archive, sha


class BuildCheck(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / 'build.zip'
        self.elf = b'\x7fELF\x02\x01' + bytes(12) + b'\xb7\x00' + bytes(44)

    def archive(self, *, data=None, checks=None, extra=None):
        data = self.elf if data is None else data
        if checks is None:
            checks = sha(data) + '  lamp-voice\n'
        with zipfile.ZipFile(self.path, 'w') as z:
            z.writestr('TREE', 'source\n')
            z.writestr('lamp-voice', data)
            z.writestr('SHA256SUMS', checks)
            if extra:
                with warnings.catch_warnings():
                    warnings.simplefilter('ignore', UserWarning)
                    z.writestr(extra, data)
        return sha(self.path.read_bytes())

    def check(self, digest, tree='source'):
        return inspect_archive(self.path, digest, tree, {'lamp-voice'})

    def test_matches_exact_payload(self):
        inventory = self.check(self.archive())
        self.assertEqual(inventory['binaries']['lamp-voice'], dict(bytes=64, sha256=sha(self.elf)))

    def test_rejects_wrong_archive_or_source(self):
        digest = self.archive()
        with self.assertRaisesRegex(ValueError, 'ZIP digest'):
            self.check('0' * 64)
        with self.assertRaisesRegex(ValueError, 'built tree'):
            self.check(digest, 'other')

    def test_rejects_unexpected_or_duplicate_entries(self):
        for extra in ('other', 'lamp-voice'):
            with self.subTest(extra=extra), self.assertRaisesRegex(ValueError, 'ZIP entries'):
                self.check(self.archive(extra=extra))

    def test_rejects_incomplete_repeated_or_wrong_checksums(self):
        line = sha(self.elf) + '  lamp-voice\n'
        for checks in ('', line * 2, '0' * 64 + '  lamp-voice\n'):
            with self.subTest(checks=checks), self.assertRaisesRegex(ValueError, 'checksum'):
                self.check(self.archive(checks=checks))

    def test_rejects_other_machine_despite_matching_checksum(self):
        with self.assertRaisesRegex(ValueError, 'ARM64'):
            self.check(self.archive(data=self.elf[:18] + b'\x3e\x00' + bytes(44)))
