"""Host controls for pinned timer restoration and inherited lock plumbing."""
import fcntl
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

HERE = Path(__file__).resolve().parent
GEN = '9' * 32
KEY = '1' * 32
CREATED = dict(code=0, delivery=1, due_unix_ms=450000, id=1, revision=1, state=1, version=1)
GOOD = dict(code=0, delivery=0, due_unix_ms=0, id=0, revision=4, state=2, version=1)


class TimerRestore(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='timer-restore-wrapper-')
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name).resolve()
        self.binary = self.root / 'helper'
        self.marker = self.root / 'called'
        self.lock_path = self.root / 'putback.lock'
        self.held = self.lock_path.open('w+')
        self.addCleanup(self.held.close)
        fcntl.flock(self.held, fcntl.LOCK_EX | fcntl.LOCK_NB)
        sha = self.root / 'sha256sum'
        sha.write_text(f'#!{sys.executable}\nimport hashlib,sys\n'
                       'print(hashlib.sha256(sys.stdin.buffer.read()).hexdigest()+"  -")\n')
        sha.chmod(0o700)
        self.timeout = self.root / 'timeout'
        self.timeout.write_text(f'#!{sys.executable}\nimport subprocess,sys\n'
                               'assert sys.argv[1]=="--signal=KILL"\n'
                               'assert sys.argv[2] in ("35s","40s")\n'
                               'p=subprocess.Popen(sys.argv[3:],stdin=sys.stdin)\n'
                               'try: sys.exit(p.wait(timeout=1 if sys.argv[2]=="35s" else 3))\n'
                               'except subprocess.TimeoutExpired:\n'
                               ' p.kill(); p.wait(); sys.exit(124)\n')
        self.timeout.chmod(0o700)
        # Model root-owned staging on the host without changing host ownership.
        # Fixture modes/link counts are real; ancestors outside the fixture model
        # the trusted Linux root hierarchy. Per-path overrides exercise rejection.
        self.metadata = self.root / 'metadata.json'
        self.metadata.write_text('{}')
        stat_tool = self.root / 'stat'
        stat_tool.write_text(f'#!{sys.executable}\nimport json,os,pathlib,stat,sys\n'
                             'assert sys.argv[1:4]==["-c","%u:%a:%h","--"]\n'
                             'p=pathlib.Path(sys.argv[4])\n'
                             f'root=pathlib.Path({str(self.root)!r})\n'
                             f'overrides=json.loads(pathlib.Path({str(self.metadata)!r}).read_text())\n'
                             'm=p.lstat()\n'
                             'default=f"0:{stat.S_IMODE(m.st_mode):o}:{m.st_nlink}" if p==root or root in p.parents else "0:755:1"\n'
                             'print(overrides.get(str(p),default))\n')
        stat_tool.chmod(0o700)
        self.wrapper = self.root / 'wrapper.sh'
        source = (HERE / 'lamp/timer-generation.sh').read_text()
        self.wrapper.write_text(source.replace('/usr/bin/timeout', str(self.timeout))
                                .replace('/usr/bin/sha256sum', str(sha))
                                .replace('/usr/bin/stat', str(stat_tool)))

    def helper(self, value=GOOD, status=0, delay=0, operation="restore-shared"):
        line = json.dumps(value, separators=(',', ':'), sort_keys=True) if isinstance(value, dict) else value
        args = [operation, GEN] + ([KEY] if operation == 'create' else [])
        lock_code = (f'held=open({str(self.lock_path)!r},"r+")\n'
                     'fcntl.flock(held,fcntl.LOCK_EX|fcntl.LOCK_NB)\n' if operation == 'create' else
                     'm=os.fstat(0)\n'
                     f'n=os.stat({str(self.lock_path)!r})\n'
                     'assert stat.S_ISREG(m.st_mode) and (m.st_dev,m.st_ino)==(n.st_dev,n.st_ino)\n'
                     'fcntl.flock(0,fcntl.LOCK_EX|fcntl.LOCK_NB)\n')
        self.binary.write_text(f'#!{sys.executable}\nimport fcntl,os,pathlib,stat,sys,time\n'
                               f'assert sys.argv[1:]=={args!r}\n' + lock_code +
                               f'pathlib.Path({str(self.marker)!r}).touch()\n'
                               f'print({line!r},flush=True)\n'
                               'print("synthetic helper detail",file=sys.stderr)\n'
                               f'time.sleep({delay!r})\nsys.exit({status!r})\n')
        self.binary.chmod(0o700)
        return hashlib.sha256(self.binary.read_bytes()).hexdigest()

    def run_wrapper(self, path=None, pin=None, generation=GEN, inherited=True, operation="restore-shared", key=None):
        path = self.binary if path is None else path
        pin = hashlib.sha256(self.binary.read_bytes()).hexdigest() if pin is None else pin
        return subprocess.run([str(self.timeout), '--signal=KILL', '40s', 'sh', str(self.wrapper),
                               operation, str(path), pin, generation] + ([] if key is None else [key]), stdin=self.held if inherited else subprocess.DEVNULL,
                              capture_output=True, text=True, timeout=5)

    def incomplete(self, result):
        self.assertEqual((result.returncode, result.stdout, result.stderr),
                         (3, '', 'TIMER-RESTORE-INCOMPLETE\n'))

    def still_held(self):
        with self.lock_path.open('r+') as other:
            with self.assertRaises(BlockingIOError):
                fcntl.flock(other, fcntl.LOCK_EX | fcntl.LOCK_NB)

    def test_receipt_through_both_timeouts_keeps_parent_lock(self):
        self.helper()
        result = self.run_wrapper()
        self.assertEqual(result.returncode, 0)
        self.assertEqual(json.loads(result.stdout), GOOD)
        self.assertEqual(result.stderr, '')
        self.still_held()
        self.held.close()
        with self.lock_path.open('r+') as other:
            fcntl.flock(other, fcntl.LOCK_EX | fcntl.LOCK_NB)

    def test_wrong_pin_or_generation_never_calls_helper(self):
        self.helper()
        for pin, generation in [('0'*64, GEN), ('A'*64, GEN), ('a'*63, GEN),
                                (None, 'a'*31), (None, 'Z'*32), (None, '9'*33)]:
            with self.subTest(pin=pin, generation=generation):
                self.incomplete(self.run_wrapper(pin=pin, generation=generation))
                self.assertFalse(self.marker.exists())

    def test_only_regular_absolute_executable_file(self):
        pin = self.helper()
        link = self.root / 'link'
        link.symlink_to(self.binary)
        for path in (link, self.root, self.root/'missing', 'relative'):
            self.incomplete(self.run_wrapper(path=path, pin=pin))
            self.assertFalse(self.marker.exists())
        self.binary.chmod(0o600)
        self.incomplete(self.run_wrapper(pin=pin))

    def test_failure_or_timeout_keeps_parent_lock(self):
        for status, delay in [(3, 0), (1, 0), (124, 0), (0, 30)]:
            with self.subTest(status=status, delay=delay):
                self.helper(status=status, delay=delay)
                began = time.monotonic()
                self.incomplete(self.run_wrapper())
                self.assertLess(time.monotonic()-began, 4)
                self.still_held()

    def test_missing_inherited_descriptor_is_incomplete(self):
        self.helper()
        self.incomplete(self.run_wrapper(inherited=False))
        self.assertFalse(self.marker.exists())
        self.still_held()

    def test_incomplete_candidate_or_malformed_receipts(self):
        good = json.dumps(GOOD, sort_keys=True, separators=(',', ':'))
        for value in ['', '{}', good+'\n'+good, 'prefix'+good, good+'suffix',
                      dict(GOOD, state=0), dict(GOOD, state=1), dict(GOOD, code=1),
                      dict(GOOD, version=2), dict(GOOD, id=1), dict(GOOD, delivery=1),
                      dict(GOOD, due_unix_ms=1), dict(GOOD, revision=-1),
                      dict(GOOD, revision=1.5), dict(GOOD, extra=0),
                      good.replace('"revision":4', '"revision":04')]:
            with self.subTest(value=value):
                self.helper(value)
                self.incomplete(self.run_wrapper())

    def test_revision_u64_boundaries(self):
        for revision, accepted in [(0, True), (2**64-1, True), (2**64, False), (10**20, False)]:
            with self.subTest(revision=revision):
                self.helper(dict(GOOD, revision=revision))
                result = self.run_wrapper()
                if accepted:
                    self.assertEqual(result.returncode, 0)
                else:
                    self.incomplete(result)

    def test_each_path_component_requires_root_and_no_other_writer(self):
        self.helper()
        for path in [self.binary, self.root, *self.root.parents]:
            for metadata in ['501:755:1', '0:775:1', '0:777:1', '0:1777:1',
                             '0:8:1', '0:755:0', '', '0:755:1\n0:755:1']:
                with self.subTest(path=path, metadata=metadata):
                    self.marker.unlink(missing_ok=True)
                    self.metadata.write_text(json.dumps({str(path): metadata}))
                    self.incomplete(self.run_wrapper())
                    self.assertFalse(self.marker.exists())
                    self.still_held()

    def test_actual_writable_directory_and_binary_are_incomplete(self):
        self.helper()
        for path in [self.root, self.binary]:
            path.chmod(0o777)
            self.incomplete(self.run_wrapper())
            self.assertFalse(self.marker.exists())
            path.chmod(0o700)

    def test_ancestor_symlink_is_incomplete(self):
        self.helper()
        actual = self.root / 'actual'
        actual.mkdir()
        target = actual / 'helper'
        target.write_bytes(self.binary.read_bytes())
        target.chmod(0o700)
        link = self.root / 'linked'
        link.symlink_to(actual, target_is_directory=True)
        self.incomplete(self.run_wrapper(path=link/'helper'))
        self.assertFalse(self.marker.exists())

    def test_multiple_links_are_incomplete(self):
        import os
        self.helper()
        os.link(self.binary, self.root/'other-name')
        self.incomplete(self.run_wrapper())
        self.assertFalse(self.marker.exists())

    def test_only_canonical_staging_paths(self):
        self.helper()
        for path in [str(self.root)+'/./helper', str(self.root)+'/../'+self.root.name+'/helper',
                     str(self.root)+'//helper', str(self.binary)+'/', str(self.binary)+' space']:
            self.incomplete(self.run_wrapper(path=path))
            self.assertFalse(self.marker.exists())

    def test_preparation_receipt_and_timeout_keep_parent_lock(self):
        prepared = dict(GOOD, state=3, revision=0)
        self.helper(prepared, operation='prepare-shared')
        result = self.run_wrapper(operation='prepare-shared')
        self.assertEqual(result.returncode, 0)
        self.assertEqual(json.loads(result.stdout), prepared)
        self.still_held()
        self.helper(prepared, delay=30, operation='prepare-shared')
        self.incomplete(self.run_wrapper(operation='prepare-shared'))
        self.still_held()

    def test_receipts_are_specific_to_the_requested_operation(self):
        prepared = dict(GOOD, state=3, revision=0)
        self.helper(prepared)
        self.incomplete(self.run_wrapper())
        for receipt in [GOOD, dict(prepared, revision=1), dict(prepared, state=0),
                        dict(prepared, code=7), dict(prepared, id=1)]:
            self.helper(receipt, operation='prepare-shared')
            self.incomplete(self.run_wrapper(operation='prepare-shared'))
            self.still_held()

    def test_unknown_operation_never_calls_helper(self):
        self.helper()
        for operation in ['unknown', 'prepare', '', '--help']:
            self.incomplete(self.run_wrapper(operation=operation))
            self.assertFalse(self.marker.exists())

    def test_creation_uses_its_own_lock_and_returns_owned_receipt(self):
        self.held.close()
        self.helper(CREATED, operation='create')
        result = self.run_wrapper(operation='create', key=KEY, inherited=False)
        self.assertEqual(result.returncode, 0)
        self.assertEqual(json.loads(result.stdout), CREATED)
        with self.lock_path.open('r+') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)

    def test_creation_key_and_operation_argument_counts(self):
        self.helper(CREATED, operation='create')
        for key in [None, '', 'a'*31, 'a'*33, 'A'*32, 'x'*32]:
            self.incomplete(self.run_wrapper(operation='create', key=key))
            self.assertFalse(self.marker.exists())
        self.incomplete(self.run_wrapper(key=KEY))
        self.incomplete(self.run_wrapper(operation='prepare-shared', key=KEY))
        self.assertFalse(self.marker.exists())

    def test_creation_receipt_fields_and_u64_bounds(self):
        self.held.close()
        values = [GOOD, dict(GOOD, state=3, revision=0), dict(CREATED, delivery=2),
                  dict(CREATED, code=1), dict(CREATED, version=2), dict(CREATED, extra=0)]
        for field in ['id', 'revision', 'due_unix_ms']:
            values.extend(dict(CREATED, **{field: value}) for value in [0, -1, 1.5, 2**64, 10**20])
        for value in values:
            with self.subTest(value=value):
                self.helper(value, operation='create')
                self.incomplete(self.run_wrapper(operation='create', key=KEY, inherited=False))
        maximum = dict(CREATED, id=2**64-1, revision=2**64-1, due_unix_ms=2**64-1)
        self.helper(maximum, operation='create')
        self.assertEqual(self.run_wrapper(operation='create', key=KEY, inherited=False).returncode, 0)

    def test_creation_busy_failure_and_timeout_are_incomplete(self):
        self.helper(CREATED, operation='create')
        self.incomplete(self.run_wrapper(operation='create', key=KEY, inherited=False))
        self.assertFalse(self.marker.exists())
        self.still_held()
        self.held.close()
        for status, delay in [(3, 0), (0, 30)]:
            self.helper(CREATED, status=status, delay=delay, operation='create')
            self.incomplete(self.run_wrapper(operation='create', key=KEY, inherited=False))
            with self.lock_path.open('r+') as lock:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)

    def test_arguments_are_required(self):
        result = subprocess.run(['sh', str(self.wrapper)], capture_output=True, text=True, timeout=3)
        self.incomplete(result)


if __name__ == '__main__':
    unittest.main()
