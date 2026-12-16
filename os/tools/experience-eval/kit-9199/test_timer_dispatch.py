"""Host controls for the manager command; no real systemd or Linux execution."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unittest

import test_timer_restore as support


class TimerDispatch(unittest.TestCase):
    def setUp(self):
        self.fixture = support.TimerRestore(methodName='runTest')
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        f = self.fixture
        self.root = f.root
        f.helper(support.CREATED, operation='create')
        f.wrapper.chmod(0o700)
        self.calls = self.root / 'manager-calls'
        self.behavior = self.root / 'manager-behavior'
        self.behavior.write_text('{}')
        self.manager = self.root / 'systemd-run'
        self.manager.write_text(f'#!{sys.executable}\nimport json,os,pathlib,subprocess,sys,time\n'
            f'calls=pathlib.Path({str(self.calls)!r})\n'
            'with calls.open("a") as log: log.write(json.dumps(sys.argv[1:])+"\\n")\n'
            'assert os.read(0,1)==b""\n'
            f'behavior=json.loads(pathlib.Path({str(self.behavior)!r}).read_text())\n'
            'if behavior:\n'
            ' print(behavior.get("output",""),flush=True)\n'
            ' time.sleep(behavior.get("delay",0))\n'
            ' sys.exit(behavior.get("status",0))\n'
            'command=sys.argv[sys.argv.index("/usr/bin/timeout"):]\n'
            f'command[0]={str(f.timeout)!r}\n'
            'p=subprocess.run(command,stdin=subprocess.DEVNULL)\n'
            'sys.exit(p.returncode)\n')
        self.manager.chmod(0o700)
        timeout = self.root / 'dispatch-timeout'
        timeout.write_text(f'#!{sys.executable}\nimport subprocess,sys\n'
            'assert sys.argv[1:3]==["--signal=KILL","70s"]\n'
            'p=subprocess.Popen(sys.argv[3:],stdin=sys.stdin)\n'
            'try: sys.exit(p.wait(timeout=5))\n'
            'except subprocess.TimeoutExpired:\n'
            ' p.kill(); p.wait(); sys.exit(124)\n')
        timeout.chmod(0o700)
        self.dispatch = self.root / 'dispatch.sh'
        script = (support.HERE / 'lamp/timer-dispatch.sh').read_text()
        # Only the client-side timeout is replaced here; the manager stand-in
        # substitutes the child timeout after inspecting its exact argument list.
        script = script.replace('/usr/bin/timeout --signal=KILL 70s', f'{timeout} --signal=KILL 70s')
        script = script.replace('/usr/bin/systemd-run', str(self.manager))
        script = script.replace('/usr/bin/stat', str(self.root/'stat'))
        script = script.replace('/usr/bin/sha256sum', str(self.root/'sha256sum'))
        self.dispatch.write_text(script)

    def invoke(self, wrapper=None, wrapper_sha=None, binary=None, binary_sha=None, generation=support.GEN, key=support.KEY):
        f = self.fixture
        wrapper = f.wrapper if wrapper is None else wrapper
        binary = f.binary if binary is None else binary
        wrapper_sha = hashlib.sha256(f.wrapper.read_bytes()).hexdigest() if wrapper_sha is None else wrapper_sha
        binary_sha = hashlib.sha256(f.binary.read_bytes()).hexdigest() if binary_sha is None else binary_sha
        return subprocess.run(['sh',str(self.dispatch),str(wrapper),wrapper_sha,str(binary),binary_sha,
                               generation,key],stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=9)

    def incomplete(self, result):
        self.assertEqual((result.returncode,result.stdout,result.stderr),
                         (3,'','TIMER-DISPATCH-INCOMPLETE\n'))

    def test_manager_command_and_numeric_receipt(self):
        self.fixture.held.close()
        result = self.invoke()
        self.assertEqual(result.returncode,0)
        lines=result.stdout.splitlines()
        self.assertEqual(lines[0], 'TIMER-CREATED '+support.GEN+' '+support.KEY)
        self.assertEqual(len(lines),2)
        self.assertEqual(json.loads(lines[1]),support.CREATED)
        calls = [json.loads(line) for line in self.calls.read_text().splitlines()]
        self.assertEqual(len(calls),1)
        args = calls[0]
        self.assertEqual(args[:13],[
            '--quiet','--no-ask-password','--wait','--pipe','--collect','--service-type=exec',
            f'--unit=ee9784-timer-{support.GEN}-{support.KEY}',
            '--property=User=root','--property=RuntimeMaxSec=60s',
            '--property=TimeoutStopSec=5s','--property=KillMode=control-group',
            '--property=Restart=no','--property=UMask=0077'])
        self.assertEqual(args[13:19],['/usr/bin/timeout','--signal=KILL','40s','/bin/sh',
                                    str(self.fixture.wrapper),'create'])
        self.assertEqual(args[-2:],[support.GEN,support.KEY])

    def test_invalid_pins_keys_and_counts_make_no_manager_call(self):
        for kwargs in [dict(wrapper_sha='0'*64),dict(wrapper_sha='A'*64),dict(binary_sha='bad'),
                       dict(generation='a'*31),dict(key='A'*32),dict(key='a'*33)]:
            self.incomplete(self.invoke(**kwargs))
            self.assertFalse(self.calls.exists())
        result = subprocess.run(['sh',str(self.dispatch)],capture_output=True,text=True,timeout=3)
        self.incomplete(result)
        self.assertFalse(self.calls.exists())

    def test_wrapper_path_metadata_and_aliases_make_no_manager_call(self):
        for path in [self.fixture.wrapper,self.root,*self.root.parents]:
            for value in ['501:755:1','0:777:1']:
                self.fixture.metadata.write_text(json.dumps({str(path):value}))
                self.incomplete(self.invoke())
                self.assertFalse(self.calls.exists())
        self.fixture.metadata.write_text('{}')
        link = self.root/'wrapper-link'
        link.symlink_to(self.fixture.wrapper)
        self.incomplete(self.invoke(wrapper=link))
        self.assertFalse(self.calls.exists())

    def test_binary_paths_have_no_manager_expansion(self):
        for path in ['relative', '/root/$BINARY', '/root/${BINARY}', '/root/../helper',
                     '/root//helper', '/root/helper name']:
            self.incomplete(self.invoke(binary=path))
            self.assertFalse(self.calls.exists())

    def test_binary_pin_is_checked_inside_the_job(self):
        self.fixture.held.close()
        self.incomplete(self.invoke(binary_sha='0'*64))
        self.assertEqual(len(self.calls.read_text().splitlines()),1)
        self.assertFalse(self.fixture.marker.exists())

    def test_busy_creation_lock_stays_with_its_owner(self):
        self.incomplete(self.invoke())
        self.fixture.still_held()
        self.assertFalse(self.fixture.marker.exists())
        self.assertEqual(len(self.calls.read_text().splitlines()),1)

    def test_manager_failure_missing_or_wrong_receipt_never_retries(self):
        good = json.dumps(support.CREATED,sort_keys=True,separators=(',',':'))
        for output,status in [(good,1),('',0),('{}',0),(good+'\n'+good,0),
                              (json.dumps(support.GOOD,sort_keys=True,separators=(',',':')),0),
                              (good.replace('"id":1','"id":18446744073709551616'),0)]:
            if self.calls.exists():
                self.calls.rename(self.root/('manager-calls-retained-'+str(len(list(self.root.glob('manager-calls-retained-*'))))))
            self.behavior.write_text(json.dumps(dict(output=output,status=status)))
            self.incomplete(self.invoke())
            self.assertEqual(len(self.calls.read_text().splitlines()),1)

    def test_client_timeout_does_not_accept_an_early_receipt(self):
        self.behavior.write_text(json.dumps(dict(
            output=json.dumps(support.CREATED,sort_keys=True,separators=(',',':')),delay=30)))
        self.incomplete(self.invoke())
        self.assertEqual(len(self.calls.read_text().splitlines()),1)


if __name__ == '__main__':
    unittest.main()
