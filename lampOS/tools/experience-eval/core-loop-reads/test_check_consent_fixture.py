import hashlib
from pathlib import Path
import tempfile
import unittest

from check_consent_fixture import check


class ConsentFixture(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.program = Path(tmp.name) / 'helper'

    def helper(self, script):
        self.program.write_text('#!/bin/sh\nset -eu\n' + script)
        self.program.chmod(0o700)
        return hashlib.sha256(self.program.read_bytes()).hexdigest()

    def test_bad_digest_stops_before_launch(self):
        self.helper('exit 17')
        with self.assertRaisesRegex(ValueError, 'digest'):
            check(self.program, '0' * 64)

    def test_success_status_alone_is_insufficient(self):
        digest = self.helper('exit 0')
        with self.assertRaisesRegex(ValueError, 'fixture paths'):
            check(self.program, digest)

    def test_detects_recopy_and_cleans_only_its_temporary_fixture(self):
        digest = self.helper('''
test "$1" = consent-move
test "$2" = --state-dir
test "$3" = "$PWD/lampos-skills-state"
echo "$PWD" > "$0.location"
mkdir -p lampos-skills-consent
cp "$3"/camera "$3"/seen_more lampos-skills-consent/
chmod 644 lampos-skills-consent/*
''')
        with self.assertRaisesRegex(ValueError, 'record metadata|record contents'):
            check(self.program, digest)
        location = self.program.with_suffix('.location')
        self.assertFalse(Path(location.read_text().strip()).exists())
        self.assertTrue(self.program.exists())
