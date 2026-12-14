"""Offline process drill using the kit's fake lamp. Never import into the operator runner."""
import hashlib
import json
import os
import re
from pathlib import Path
import subprocess
import sys
import time
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
KIT = HERE.parent/'kit-9199'
sys.path[:0] = [str(HERE), str(KIT)]
import runner_death_drill as drill
import test_deadman_bound as fake
from test_recovery_state import snapshot

# Extend the kit's manager and GNU utility adapters inside the private fixture.
EXTRA = r'''
if name == 'systemd-run':
    assert a[-1] == str(w/'var/lib/ee9784-ab/watch.sh')
    (w/'armed').touch()
elif name == 'systemctl' and a[0]=='cat':
    print('ExecStart=/opt/test --apply on')
elif name == 'systemctl' and a[0]=='show' and a[-1].startswith('ee9784-ab-deadman'):
    assert (w/'timer-stopped').exists()
    print({'ActiveState':'inactive','MainPID':'0','Job':''}[a[2]])
elif name == 'stat' and a[1]=='%d:%i':
    m=os.fstat(0) if a[0]=='-Lc' else os.stat(a[2])
    print(f'{m.st_dev}:{m.st_ino}')
elif name == 'flock' and a==['-n','0']:
    fcntl.flock(0,fcntl.LOCK_EX|fcntl.LOCK_NB)
elif name == 'stat' and a[0]=='-c' and a[1]=='%u:%a:%h':
    print('0:755:1')
elif name == 'touch' and len(a)==1:
    pathlib.Path(a[0]).touch()
    os.utime(a[0], (999,999))
elif name == 'sha256sum' and a==['-c','--quiet']:
    pin,path = sys.stdin.read().strip().split('  ')
    assert hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()==pin
elif name == 'base64':
    import base64
    sys.stdout.buffer.write(base64.b64decode(sys.stdin.buffer.read()))
elif name == 'standin-prepare':
    stage=w/'var/lib/ee9784-ab'
    assert os.fstat(0).st_ino==(w/'run/ee9784-ab-putback.lock').stat().st_ino
    assert (w/'armed').exists()
    (stage/'receipts').mkdir()
    (stage/'receipts/generation').write_text(a[-1]+'\n')
    print('{"code":0,"delivery":0,"due_unix_ms":0,"id":0,"revision":0,"state":3,"version":1}')
elif name == 'standin-restore':
    assert a[0]=='restore-shared'
    assert (w/'fixture').read_text()==a[-1]
    (w/'fixture').rename(w/'restored')
    print('{"code":0,"delivery":0,"due_unix_ms":0,"id":0,"revision":3,"state":2,"version":1}')
elif name == 'standin-ready':
    print('{"version":1,"ready":1,"code":0,"age_us":10,"span_us":100}')
elif name == 'sudo' and a[1].endswith('/timeout'):
    generation,key=a[-2:]
    assert generation==(w/'var/lib/ee9784-ab/receipts/generation').read_text().strip()
    with (w/'fixture').open('x') as f: f.write(generation)
    print('TIMER-CREATED '+generation+' '+key)
    print('{"code":0,"delivery":1,"due_unix_ms":9999999,"id":1,"revision":2,"state":1,"version":1}')
'''

class Output:
    def snapshot(self):
        return {'volume':70, 'muted':False, 'device':'synthetic'}


def local_script(w, body):
    # Preserve the generated shell and its here-documents. Only service,
    # filesystem and native helper boundaries belong to the stand-in.
    body = body.replace((KIT/'lamp/state.sh').read_text(), 'cat "$WORLD/baseline"\n')
    body = body.replace('bash "$archive/state.sh"', 'cat "$WORLD/baseline"')
    body = body.replace('/bin/bash /var/lib/ee9784-ab/state.sh', 'cat "$WORLD/baseline"')
    body = body.replace('/bin/sh /var/lib/ee9784-ab/incoming/recovery-stage.sh',
                        '/bin/sh "$WORLD/standin-stage.sh"')
    body = body.replace('/bin/sh /var/lib/ee9784-ab/recovery-assets/voice-ready.sh', 'standin-ready')
    body = body.replace('/bin/sh $ready ', 'standin-ready ').replace('/bin/sh $wrapper ', 'standin-restore ')
    body = body.replace('sh "$archive/recovery-assets/voice-ready.sh"', 'standin-ready')
    if 'SCHEDULE_READ' in body:
        start = body.index('def rpc(request):')
        body = body[:start]+"""def rpc(request):
    import os
    assert not os.path.exists(os.environ['WORLD']+'/fixture')
    return dict(ok=True,store_id='a'*32,revision=3 if len(sys.argv)>1 else 1,
                items=0 if request['op']=='status' else [],next_after_id=None)
""" + body[body.index('def status():',start):]
    body = body.replace("for p in / /var /var/lib ", "for p in $WORLD $WORLD/var $WORLD/var/lib ")
    for prefix in ('/var/lib/', '/run/', '/home/', '/proc/'):
        body = body.replace(prefix, str(w)+prefix)
    for utility in ('systemctl','stat','sha256sum','base64'):
        body = body.replace('/usr/bin/'+utility, str(w/'bin'/utility))
    return body


def configure(root):
    w = root.parent
    if (root.name != 'round' or not w.name.startswith('core-deadman-') or
            not re.fullmatch(r'/[A-Za-z0-9_./-]+', str(w)) or
            os.environ.get('WORLD') != str(w) or
            os.environ['PATH'].split(':')[0] != str(w/'bin')):
        raise RuntimeError('private kit fixture required')
    assets, _, speaker = drill.load_kit(root/'kit')
    speaker.Backend = Output
    speaker.stop_job = lambda gen: (w/'unloaded').write_text(gen)
    # Advance only the fake owner's clock after the observer confirms death.
    base_clock = speaker.clock
    if sys.argv[1]=='speaker':
        def lease_clock():
            expired = (root/'death.json').exists() or (root/'finished').exists()
            return base_clock() + (601 if expired else 0)
        speaker.clock = lease_clock

    def start(path, lifetime):
        gen = speaker.prepare(path,lifetime)
        p = subprocess.Popen([sys.executable,'-B','-I',str(HERE/'test_drill_standin.py'),
                              'speaker',str(root),gen], start_new_session=True,
                             stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        until = time.monotonic()+5
        while time.monotonic()<until and p.poll() is None:
            with speaker.locked(path):
                if speaker.state(path,gen)[1]['phase']=='active':
                    return gen
            time.sleep(.05)
        raise RuntimeError('owner startup')
    speaker.start = start
    for name in ('timer','voice'):
        b = (root/name).read_bytes()
        assets.ARTIFACTS['recovery-'+name] = len(b), hashlib.sha256(b).hexdigest()
    real = drill.bounded
    def transport(command, *, timeout, data=None):
        if command[0] != 'ssh':
            if command != ['/bin/bash']:
                raise RuntimeError('unexpected command')
            return real(command, timeout=timeout, data=data)
        if command[-1]=='id -un':
            return 0,b'test\n',b''
        script = local_script(w,data.decode())
        result = real(['/bin/bash','-s'],timeout=timeout,data=script.encode())
        if result[0] or result[2]:
            (w/'diagnostic').write_bytes(result[1][-500:]+result[2][-500:])
        return result
    drill.bounded = transport
    return speaker


class Standin(unittest.TestCase):
    def test_full_process_round(self):
        self.run_round(False)

    def test_refusal_before_install_records_line_and_retains_lock(self):
        self.run_round(True)

    def run_round(self, refuse):
        lamp = fake.Deadman()
        lamp.setUp()
        self.addCleanup(lamp.doCleanups)
        w = lamp.w
        if refuse:
            (w/'run/lampos-eval/timer-receipts/format').write_text('invalid\n')
        lamp.sd.rename(w/'unused')
        for d in (w/'run/systemd/system').glob('*.service.d'):
            (d/'zzzz-ee9784-ab.conf').rename(d.parent/(d.name+'.unused'))
        (w/'run/lampos-test-lock').mkdir()
        (w/'run/lampos-test-lock/owner').write_text('test\n')
        (w/'updater').write_text('active')
        (w/'proc/1/cmdline').write_bytes(b'update\0--apply\0off\0')
        voice_pin = hashlib.sha256((w/'proc/1/exe').read_bytes()).hexdigest()
        (w/'baseline').write_text(snapshot().replace('lamp-voice active '+'b'*64, 'lamp-voice active '+voice_pin).replace('[70%] [on] [65%] [on]', '[70%] [65%]')
                                .replace('[40%] [on]', '[40%] [on] [45%] [off]'))
        adapter = fake.ADAPTER.replace("if name == 'sudo':", EXTRA+"elif name == 'sudo':")
        adapter = adapter.replace("('40s', '8s')", "('40s', '8s', '60s')")
        for name in ['flock','systemd-run','standin-prepare','standin-ready','standin-restore','base64',
                     'sudo','stat','touch','sha256sum','systemctl','timeout']:
            path = lamp.bin/name
            path.write_text('#!'+sys.executable+'\n'+adapter)
            path.chmod(0o700)
        root = w/'round'
        root.mkdir()
        drill.freeze_kit(KIT, root/'kit')
        for name, size in [('timer',3168408),('voice',1015344)]:
            (root/name).write_bytes(bytes(size))
        # Run the pinned staging logic with private roots, synthetic ELF-sized
        # inputs, fake GNU utilities and a stand-in for native timer prepare.
        stage = (KIT/'lamp/recovery-stage.sh').read_text()
        import recovery_assets
        for name in ('timer','voice'):
            pin = recovery_assets.ARTIFACTS['recovery-'+name][1]
            stage = stage.replace(pin, hashlib.sha256((root/name).read_bytes()).hexdigest())
        stage = stage.replace('rest=${1#/}; path=/', 'rest=${1#"$WORLD"/}; path=$WORLD')
        stage = stage.replace('/proc/self/fd/0','/dev/fd/0')
        stage = stage.replace('/usr/bin/timeout --signal=KILL 40s /bin/sh', 'standin-prepare')
        stage = stage.replace('/usr/bin/flock', 'flock')
        (w/'standin-stage.sh').write_text(local_script(w, stage))
        import speaker_owner
        drill.new_json(root/'config.json',dict(target='standin',lock_owner='test',started=speaker_owner.clock()))
        proc = subprocess.Popen([sys.executable,'-B','-I',__file__,'observe',str(root)],env=lamp.env)
        try:
            until = time.monotonic()+65
            while proc.poll() is None and time.monotonic()<until:
                if (root/'death.json').exists():
                    self.assertTrue((w/'armed').exists() and (w/'fixture').exists())
                    self.assertTrue((w/'run/systemd/system/lamp-voice.service.d/zzzz-ee9784-ab.conf').exists())
                    self.assertEqual(int((lamp.sd/'alive').stat().st_mtime),1000)
                    (w/'now').write_text('1601')
                    run = subprocess.run(['/bin/sh',str(lamp.sd/'watch.sh')],env=lamp.env,
                                         capture_output=True,timeout=25,text=True)
                    self.assertEqual(run.returncode,0,run.stdout+run.stderr)
                    break
                time.sleep(.05)
            code = proc.wait(timeout=15)
            if refuse:
                self.assertEqual(code,3)
                self.assertFalse(lamp.sd.exists() or (w/'armed').exists() or (root/'death.json').exists())
                self.assertTrue(json.loads((root/'result.json').read_text())['lock_retained'])
                self.assertEqual(json.loads((root/'runner-incomplete.json').read_text())['phase'],'stage_request')
                failure = json.loads((root/'stage-failure.json').read_text())
                self.assertEqual(failure['exit'],9)
                lines = (root/'stage_sh.sh').read_text().split("<<'STAGE_BODY'\n",1)[1].splitlines()
                self.assertIsInstance(failure['inner_line'],int)
                self.assertTrue(lines[failure['inner_line']-1].startswith(('receipt()', 'receipt begin')))
                self.assertEqual(set(failure),{'exit','inner_line','stdout_bytes','stderr_bytes'})
                print('Synthetic refusal',failure)
                return
            self.assertEqual(code,0,[(f.name,f.read_text()[-500:]) for f in
                             [w/'diagnostic',root/'runner-incomplete.json',root/'stage-failure.json',
                              root/'runner.log',root/'result.json'] if f.exists()])
            result = json.loads((root/'result.json').read_text())
            evidence = json.loads((root/'complete-evidence.json').read_text())
            self.assertEqual(result['result'],'PASS')
            self.assertEqual(evidence['runner_exit'],-9)
            self.assertEqual(evidence['speaker_reason'],'lease_expired')
            self.assertTrue((w/'timer-stopped').exists() and (w/'unloaded').exists())
            self.assertFalse(lamp.sd.exists() or (w/'fixture').exists())
            self.assertFalse(list((w/'run/systemd/system').glob('*.service.d/zzzz-ee9784-ab.conf')))
            self.assertEqual((w/'updater').read_text(),'active')
            self.assertEqual((w/'run/lampos-test-lock/owner').read_text(),'test\n')
            archived = list((w/'var/lib/ee9784-aside').glob('*/staged/recovery-attempt.*'))
            self.assertEqual(len(archived),1)
            for file, key, expected in [('state-equal','state_equal',1), ('voice-ready','ready',1),
                                        ('timer-restored','state',2), ('timer-jobs-idle','timer_jobs_idle',1)]:
                self.assertEqual(json.loads((archived[0]/(file+'.json')).read_text())[key],expected)
            self.assertEqual((w/'restored').read_text(),json.loads((root/'generation.json').read_text())['generation'])
            print(json.dumps(dict(scope='offline stand-in only',kit=drill.KIT_COMMIT,
                runner_sha256=hashlib.sha256(Path(drill.__file__).read_bytes()).hexdigest(),
                simulated_stale_seconds=601,runner_exit=evidence['runner_exit'],
                owner=evidence['speaker_reason'],elapsed_host_upper_s=result['elapsed_upper_seconds'],
                state_equal=1,ready=1,timer_jobs_idle=1,fixture_absent=1,dropins_left=0,
                observation=evidence['remote_observation'],result='PASS'),sort_keys=True))
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
            (root/'finished').touch()
            limit = time.monotonic()+5
            state = root/'speaker-owner/state.json'
            while state.exists() and time.monotonic()<limit:
                if json.loads(state.read_text())['phase']=='closed':
                    break
                time.sleep(.05)
            if state.exists():
                self.assertEqual(json.loads(state.read_text())['phase'],'closed')


if __name__ == '__main__':
    if len(sys.argv)>2 and sys.argv[1] in ('_runner','speaker','observe'):
        root = Path(sys.argv[2])
        speaker = configure(root)
        if sys.argv[1]=='speaker':
            speaker.serve(root/'speaker-owner',sys.argv[3])
        elif sys.argv[1]=='_runner':
            sys.exit(drill.runner(root))
        else:
            with patch.object(drill,'__file__',__file__):
                sys.exit(drill.observer(root))
    else:
        unittest.main()
