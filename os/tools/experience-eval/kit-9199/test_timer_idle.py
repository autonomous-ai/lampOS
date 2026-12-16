"""Generation-specific read-only manager controls on private host fixtures."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

HERE=Path(__file__).resolve().parent
GEN='b'*32
UNIT='ee9784-timer-'+GEN+'-'+'c'*32+'.service'


class TimerIdle(unittest.TestCase):
    def setUp(self):
        self.root=Path(tempfile.mkdtemp(prefix='core-idle-'))
        self.state=self.root/'manager.json'
        self.values={'units':'','jobs':'','properties':'ActiveState=inactive\nMainPID=0\nJob=\nControlGroup=\n','rc':0}
        manager=self.root/'systemctl'
        manager.write_text(f'#!{sys.executable}\nimport json,pathlib,sys\n'
            f'v=json.loads(pathlib.Path({str(self.state)!r}).read_text())\n'
            'op=sys.argv[1]\nassert op in ("list-units","list-jobs","show")\n'
            'if op=="show" and sys.argv[-2:]==["Job","--value"]: print("0"); sys.exit(0)\n'
            'print(v[{"list-units":"units","list-jobs":"jobs","show":"properties"}[op]])\n'
            'sys.exit(v["rc"])\n')
        manager.chmod(0o700)
        self.script=self.root/'idle.sh'
        source=(HERE/'lamp/timer-idle.sh').read_text().replace('/usr/bin/systemctl',str(manager))
        source=source.replace('/sys/fs/cgroup',str(self.root/'cgroup'))
        self.script.write_text(source)

    def invoke(self, *names):
        self.state.write_text(json.dumps(self.values))
        return subprocess.run(['sh',str(self.script),GEN,*names],capture_output=True,text=True,timeout=5)

    def test_both_service_generations_but_no_unrelated_units(self):
        self.assertEqual(self.invoke('pai-voice', 'lamp-body').returncode, 0)
        self.assertNotEqual(self.invoke('other-voice').returncode, 0)

    def test_no_units_or_jobs_is_numeric_success(self):
        result=self.invoke()
        self.assertEqual(result.returncode,0,result.stderr)
        self.assertEqual(result.stdout,'{"version":1,"timer_jobs_idle":1}\n')

    def test_active_pid_or_pending_job_refuses(self):
        self.values['units']=UNIT+' loaded inactive dead fixture'
        original=self.values['properties']
        for old,new in [('inactive','active'),('MainPID=0','MainPID=1'),('Job=','Job=42')]:
            self.values['properties']=original.replace(old,new)
            self.assertNotEqual(self.invoke().returncode,0)
        self.values['units']=''
        self.values['jobs']='42 '+UNIT+' start waiting'
        self.assertNotEqual(self.invoke().returncode,0)

    def test_only_this_generation_is_checked(self):
        self.values['jobs']='42 ee9784-timer-'+'d'*32+'-'+'c'*32+'.service start waiting'
        self.assertEqual(self.invoke().returncode,0)

    def test_unknown_properties_names_and_manager_failure_refuse(self):
        self.values['units']=UNIT+' loaded inactive dead fixture'
        for value in ('ActiveState=inactive\nMainPID=0\nJob=\n',self.values['properties']+'Job=\n',self.values['properties']+'Unknown=0\n'):
            self.values['properties']=value
            self.assertNotEqual(self.invoke().returncode,0)
        self.values['units']='unexpected.service loaded inactive dead fixture'
        self.assertNotEqual(self.invoke().returncode,0)
        self.values['units']='';self.values['rc']=1
        self.assertNotEqual(self.invoke().returncode,0)

    def test_populated_or_unread_cgroup_refuses(self):
        self.values['units']=UNIT+' loaded inactive dead fixture'
        self.values['properties']=self.values['properties'].replace('ControlGroup=','ControlGroup=/system.slice/'+UNIT)
        group=self.root/'cgroup/system.slice'/UNIT;group.mkdir(parents=True)
        self.assertNotEqual(self.invoke().returncode,0)
        for content in ('populated 1\n','populated 0\npopulated 0\n'):
            (group/'cgroup.events').write_text(content)
            self.assertNotEqual(self.invoke().returncode,0)
        (group/'cgroup.events').write_text('populated 0\nfrozen 0\n')
        self.assertEqual(self.invoke().returncode,0)

    def test_more_than_64_units_or_unsafe_cgroup_refuses(self):
        self.values['units']='\n'.join([UNIT+' loaded inactive dead fixture']*65)
        self.assertNotEqual(self.invoke().returncode,0)
        self.values['units']=UNIT+' loaded inactive dead fixture'
        self.values['properties']=self.values['properties'].replace('ControlGroup=','ControlGroup=/other.slice/'+UNIT)
        self.assertNotEqual(self.invoke().returncode,0)


if __name__=='__main__':unittest.main()
