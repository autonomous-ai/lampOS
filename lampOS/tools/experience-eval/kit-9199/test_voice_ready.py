"""Host-only checks of the shell reader with private synthetic executables."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

HERE = Path(__file__).resolve().parent
GOOD = {'version': 1, 'ready': 1, 'code': 0, 'age_us': 50, 'span_us': 150040}


class VoiceReady(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='voice-proof-')
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.marker = self.root / 'executed'
        self.binary = self.root / 'collector'
        self.script = self.root / 'reader.sh'
        sha = self.root / 'sha256sum'
        sha.write_text(f'#!{sys.executable}\nimport hashlib,sys\n'
                       'print(hashlib.sha256(sys.stdin.buffer.read()).hexdigest()+"  -")\n')
        sha.chmod(0o700)
        timeout = self.root / 'timeout'
        timeout.write_text(f'#!{sys.executable}\nimport subprocess,sys\n'
                           'assert sys.argv[1:3] == ["--signal=KILL", "6s"]\n'
                           'p=subprocess.Popen(sys.argv[3:])\n'
                           'try: sys.exit(p.wait(timeout=1))\n'
                           'except subprocess.TimeoutExpired:\n'
                           ' p.kill(); p.wait(); sys.exit(124)\n')
        timeout.chmod(0o700)
        # Linux utilities are replaced only in this private test copy. The
        # production script has fixed paths and no test override environment.
        source = (HERE / 'lamp/voice-ready.sh').read_text()
        self.script.write_text(source.replace('/usr/bin/timeout', str(timeout))
                               .replace('/usr/bin/sha256sum', str(sha)))

    def collector(self, value=GOOD, status=0, delay=0):
        line = json.dumps(value, separators=(',', ':')) if isinstance(value, dict) else value
        self.binary.write_text(f'#!{sys.executable}\nimport pathlib,sys,time\n'
                               f'pathlib.Path({str(self.marker)!r}).touch()\n'
                               f'print({line!r},flush=True)\n'
                               'print("synthetic private stderr",file=sys.stderr)\n'
                               f'time.sleep({delay!r})\nsys.exit({status!r})\n')
        self.binary.chmod(0o700)
        return hashlib.sha256(self.binary.read_bytes()).hexdigest()

    def read(self, path=None, pin=None):
        path = self.binary if path is None else path
        pin = hashlib.sha256(self.binary.read_bytes()).hexdigest() if pin is None else pin
        return subprocess.run(['sh', str(self.script), str(path), pin],
                              capture_output=True, text=True, timeout=5)

    def incomplete(self, result):
        self.assertEqual(result.returncode, 3)
        self.assertEqual(result.stdout, '')
        self.assertEqual(result.stderr, 'VOICE-INPUT-INCOMPLETE\n')

    def test_numeric_receipt_and_files_unchanged(self):
        self.collector()
        before = self.binary.read_bytes()
        result = self.read()
        self.assertEqual(result.returncode, 0)
        self.assertEqual(json.loads(result.stdout), GOOD)
        self.assertEqual(result.stderr, '')
        self.assertEqual(self.binary.read_bytes(), before)

    def test_wrong_pin_never_executes_collector(self):
        self.collector()
        for pin in ('0'*64, 'A'*64, 'a'*63, 'x'*64):
            with self.subTest(pin=pin):
                self.incomplete(self.read(pin=pin))
                self.assertFalse(self.marker.exists())

    def test_only_regular_absolute_executable_file(self):
        pin = self.collector()
        link = self.root / 'link'
        link.symlink_to(self.binary)
        for path in (link, self.root, self.root/'missing', 'relative'):
            with self.subTest(path=path):
                self.incomplete(self.read(path=path, pin=pin))
                self.assertFalse(self.marker.exists())
        self.binary.chmod(0o600)
        self.incomplete(self.read(pin=pin))
        self.assertFalse(self.marker.exists())

    def test_success_text_needs_successful_process_exit(self):
        for status in (1, 3, 124):
            with self.subTest(status=status):
                self.collector(status=status)
                self.incomplete(self.read())

    def test_success_text_then_timeout_is_incomplete(self):
        self.collector(delay=30)
        began = time.monotonic()
        self.incomplete(self.read())
        self.assertLess(time.monotonic() - began, 3)

    def test_age_and_span_boundaries(self):
        for age, span, accepted in ((0, 0, True), (499999, 2000000, True),
                                    (500000, 150040, False), (50, 2000001, False)):
            with self.subTest(age=age, span=span):
                self.collector(dict(GOOD, age_us=age, span_us=span))
                result = self.read()
                if accepted:
                    self.assertEqual(result.returncode, 0)
                else:
                    self.incomplete(result)

    def test_other_or_partial_receipts_are_incomplete(self):
        good = json.dumps(GOOD, separators=(',', ':'))
        for value in ('', '{}', good+'\n'+good, 'prefix'+good, good+'suffix',
                      good.replace('"age_us":50', '"age_us":050'),
                      dict(GOOD, ready=0), dict(GOOD, code=1), dict(GOOD, version=2),
                      dict(GOOD, age_us=-1), dict(GOOD, span_us=1.5),
                      dict(GOOD, extra=0)):
            with self.subTest(value=value):
                self.collector(value)
                self.incomplete(self.read())

    def test_arguments_are_required(self):
        result = subprocess.run(['sh', str(self.script)], capture_output=True, text=True, timeout=3)
        self.incomplete(result)


if __name__ == '__main__':
    unittest.main()
