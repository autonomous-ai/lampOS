"""Execute the stage script on private host fixtures; no device or systemd."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import test_timer_restore as support
import timer_client


class RecoveryStage(unittest.TestCase):
    def setUp(self):
        self.fixture = support.TimerRestore(methodName='runTest')
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        f = self.fixture
        self.root = f.root
        self.stage = self.root / 'stage'
        self.stage.mkdir(mode=0o700)
        self.source = self.root / 'source'
        self.source.mkdir(mode=0o700)
        self.assets = self.stage / 'recovery-assets'
        self.prepared = dict(code=0, delivery=0, due_unix_ms=0, id=0, revision=0, state=3, version=1)
        f.helper(self.prepared, operation='prepare-shared')
        contents = {
            'recovery-timer': f.binary.read_bytes(),
            'recovery-voice': b'#!/bin/sh\nexit 99\n',
            'timer-generation.sh': f.wrapper.read_bytes(),
            'timer-dispatch.sh': (support.HERE/'lamp/timer-dispatch.sh').read_bytes(),
            'voice-ready.sh': (support.HERE/'lamp/voice-ready.sh').read_bytes(),
        }
        pins = [timer_client.BINARY_SHA,
                'f34a933b0412929bbeea2f8a0c2d7f0824e70a7fdc567ab1845edeca04fd8991',
                timer_client.WRAPPER_SHA, timer_client.DISPATCH_SHA,
                'fe379b395c742b809ce64555fb4185d8292a52b9688898b55236a242b52a52aa']
        script = (support.HERE/'lamp/recovery-stage.sh').read_text()
        for (name, content), pin in zip(contents.items(), pins):
            (self.source/name).write_bytes(content)
            (self.source/name).chmod(0o600)
            script = script.replace(pin, hashlib.sha256(content).hexdigest())
        script = script.replace('stage=/var/lib/ee9784-ab', 'stage='+str(self.stage))
        script = script.replace('lock=/run/ee9784-ab-putback.lock', 'lock='+str(f.lock_path))
        # macOS exposes inherited descriptors under /dev/fd; GNU stat's identity
        # forms are modeled with actual fstat/stat on the private held file.
        script = script.replace('[ -f /proc/self/fd/0 ]', '[ -f /dev/fd/0 ]')
        original_stat=(self.root/'stat').read_text()
        extra=('if sys.argv[1:3]==["-Lc","%d:%i"]:\n'
               ' m=os.fstat(0); print(f"{m.st_dev}:{m.st_ino}"); sys.exit(0)\n'
               'if sys.argv[1:3]==["-c","%d:%i"]:\n'
               ' m=os.stat(sys.argv[3]); print(f"{m.st_dev}:{m.st_ino}"); sys.exit(0)\n')
        (self.root/'stat').write_text(original_stat.replace('assert sys.argv[1:4]',extra+'assert sys.argv[1:4]'))
        flock=self.root/'flock'
        flock.write_text(f'#!{sys.executable}\nimport fcntl,sys\nassert sys.argv[1:]==["-n","0"]\nfcntl.flock(0,fcntl.LOCK_EX|fcntl.LOCK_NB)\n')
        flock.chmod(0o700)
        script=script.replace('/usr/bin/flock',str(flock))
        for utility in ('stat', 'sha256sum', 'timeout'):
            script = script.replace('/usr/bin/'+utility, str(self.root/utility))
        self.script = self.root/'stage.sh'
        self.script.write_text(script)

    def invoke(self, source=None, generation=support.GEN, inherited=True):
        return subprocess.run(['sh', str(self.script), str(source or self.source), generation],
                              stdin=self.fixture.held if inherited else subprocess.DEVNULL,
                              capture_output=True, text=True, timeout=30)

    def test_prepares_under_parent_lock_after_copy_and_pin_checks(self):
        result = self.invoke()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, 'RECOVERY-STAGED '+support.GEN+'\n')
        self.fixture.still_held()
        self.assertTrue(self.fixture.marker.exists())
        self.assertEqual(self.assets.stat().st_mode & 0o777, 0o700)
        for source in self.source.iterdir():
            target = self.assets/source.name
            self.assertEqual(target.read_bytes(), source.read_bytes())
            self.assertEqual(target.stat().st_mode & 0o777, 0o500)
        self.assertEqual(len((self.assets/'MANIFEST').read_text().splitlines()), 5)

    def test_bad_source_pin_never_copies_or_executes(self):
        (self.source/'recovery-timer').write_text('synthetic wrong artifact')
        result = self.invoke()
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(self.assets.exists())
        self.assertFalse(self.fixture.marker.exists())

    def test_existing_assets_are_never_overwritten(self):
        self.assets.mkdir()
        (self.assets/'evidence').write_text('preserve')
        self.assertNotEqual(self.invoke().returncode, 0)
        self.assertEqual((self.assets/'evidence').read_text(), 'preserve')
        self.assertFalse(self.fixture.marker.exists())

    def test_existing_generation_is_never_adopted(self):
        (self.stage/'receipts').mkdir()
        (self.stage/'receipts/generation').write_text('preserve')
        self.assertNotEqual(self.invoke().returncode, 0)
        self.assertFalse(self.assets.exists())
        self.assertEqual((self.stage/'receipts/generation').read_text(), 'preserve')

    def test_missing_shared_lock_creates_no_partial_stage(self):
        self.assertNotEqual(self.invoke(inherited=False).returncode, 0)
        self.assertFalse(self.assets.exists())
        self.assertFalse(self.fixture.marker.exists())
        self.fixture.still_held()

    def test_wrong_or_independently_opened_lock_creates_no_assets(self):
        wrong=self.root/'wrong-lock';wrong.write_text('')
        for path in (wrong,self.fixture.lock_path):
            with path.open('r+') as held, patch.object(self.fixture,'held',held):
                self.assertNotEqual(self.invoke().returncode,0)
                self.assertFalse(self.assets.exists())
        self.fixture.still_held()

    def test_source_aliases_and_untrusted_ancestors_refuse_before_copy(self):
        alias = self.root/'alias'
        alias.symlink_to(self.source)
        self.assertNotEqual(self.invoke(source=alias).returncode, 0)
        for path in (self.source, self.stage, self.root):
            self.fixture.metadata.write_text(json.dumps({str(path): '0:777:1'}))
            self.assertNotEqual(self.invoke().returncode, 0)
            self.assertFalse(self.assets.exists())

    def test_hard_linked_source_is_refused(self):
        import os
        os.link(self.source/'recovery-timer', self.root/'alias-timer')
        self.assertNotEqual(self.invoke().returncode, 0)
        self.assertFalse(self.assets.exists())

    def test_unknown_generation_refuses_without_copy(self):
        for generation in ('', 'A'*32, 'a'*31):
            self.assertNotEqual(self.invoke(generation=generation).returncode, 0)
            self.assertFalse(self.assets.exists())

    def test_failed_preparation_never_reports_staged(self):
        # Keep the sealed content but inject a child timeout at the utility boundary.
        self.fixture.timeout.write_text('#!/bin/sh\nexit 124\n')
        result = self.invoke()
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn('RECOVERY-STAGED', result.stdout)
        self.assertTrue(self.assets.exists())
        self.fixture.still_held()

    def test_script_pins_match_reviewed_components(self):
        script = (support.HERE/'lamp/recovery-stage.sh').read_text()
        for name in ('timer-generation.sh', 'timer-dispatch.sh', 'voice-ready.sh'):
            pin = hashlib.sha256((support.HERE/'lamp'/name).read_bytes()).hexdigest()
            self.assertIn(pin+' '+name, script)
        self.assertIn(timer_client.BINARY_SHA+' recovery-timer', script)


if __name__ == '__main__':
    unittest.main()
