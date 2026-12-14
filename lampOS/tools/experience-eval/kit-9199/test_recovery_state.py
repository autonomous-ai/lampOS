"""Strict saved-state controls using synthetic files only."""
from pathlib import Path
import subprocess
import tempfile
import unittest

HERE = Path(__file__).resolve().parent


def snapshot():
    rows = ['build 19817', 'mute "muted":false',
            'run /run/systemd/system/lamp-voice.service.d/other.conf '+'a'*64+' file',
            'speaker card0 [70%] [on] [65%] [on]', 'speaker card2 [40%] [on]']
    rows += ['exe '+unit+' active '+'b'*64 for unit in
             ('lamp-voice', 'lamp-name', 'lamp-policy', 'lamp-actions', 'lamp-controls', 'lamp-schedule')]
    return '\n'.join(sorted(rows))+'\nSTATE-READ\n'


class RecoveryState(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix='core-state-'))  # Retain evidence.
        self.before = self.root/'before'
        self.after = self.root/'after'
        self.before.write_text(snapshot())
        self.after.write_text(snapshot())

    def compare(self, after=None):
        return subprocess.run(['sh', str(HERE/'lamp/state-compare.sh'), str(self.before), str(after or self.after)],
                              capture_output=True, text=True, timeout=3)

    def test_complete_matching_snapshots_pass_without_content_output(self):
        result = self.compare()
        self.assertEqual(result.returncode, 0)
        self.assertEqual(result.stdout, '{"version":1,"state_equal":1}\n')
        self.assertEqual(result.stderr, '')

    def test_switchless_stereo_card0_snapshot_against_itself(self):
        root, script, env = self.collector_fixture()
        (root/'bin/amixer').write_text(
            "#!/bin/sh\n"
            "case $2 in\n"
            "  0) echo '[0%] [100%]' ;;\n"
            "  2) echo '[40%] [on] [42%] [off]' ;;\n"
            "  *) exit 1 ;;\nesac\n")
        collected = subprocess.check_output(['bash', str(script)], env=env, text=True, timeout=3)
        state = collected.replace(str(root), '')
        self.assertIn('speaker card0 [0%] [100%] ', state)
        self.assertIn('speaker card2 [40%] [on] [42%] [off] ', state)
        self.before.write_text(state)
        self.after.write_text(state)
        for path in (self.before, self.after):
            result = self.compare(path)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, '{"version":1,"state_equal":1}\n')
        for old, new in [('[0%]', '[1%]'), ('[100%]', '[99%]'), ('[off]', '[on]'),
                         ('[100%] ', '[100%]'), ('[0%] [100%]', '[0%] [on] [100%] [on]')]:
            with self.subTest(old=old, new=new):
                self.after.write_text(state.replace(old, new))
                self.assertEqual(self.compare().returncode, 3)

    def test_only_card0_accepts_exactly_two_bare_percentages(self):
        for card, fields in [('card0', '[70%]'), ('card0', '[70%] [101%]'),
                             ('card0', '[101%] [70%]'), ('card0', '[70%] [bad]'),
                             ('card0', '[70%] [80%] [90%] [10%]'),
                             ('card0', '[70%] [on] [80%] [90%]'),
                             ('card2', '[70%] [80%]')]:
            with self.subTest(card=card, fields=fields):
                prefix = 'speaker ' + card + ' '
                state = ''.join(prefix + fields + '\n' if row.startswith(prefix) else row
                                for row in snapshot().splitlines(keepends=True))
                self.before.write_text(state)
                result = self.compare(self.before)
                self.assertEqual(result.returncode, 3)
                self.assertEqual(result.stdout, '')

    def test_changed_fields_and_secondary_speaker_channel_fail(self):
        for old, new in [('19817','19818'), ('"muted":false','"muted":true'),
                         ('[65%]', '[66%]'), ('b'*64,'c'*64), (' file\n',' link\n')]:
            self.after.write_text(snapshot().replace(old,new))
            result = self.compare()
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, '')
            self.assertEqual(result.stderr, 'RECOVERY-STATE-INCOMPLETE\n')

    def test_matching_but_missing_or_unknown_state_is_not_success(self):
        for field in ('build ', 'exe lamp-name ', 'mute ', 'speaker card2 ', 'STATE-READ'):
            bad = '\n'.join(line for line in snapshot().splitlines() if not line.startswith(field))+'\n'
            self.before.write_text(bad); self.after.write_text(bad)
            self.assertNotEqual(self.compare().returncode, 0)
        for bad in (snapshot().replace('"muted":false','"muted":unknown'),
                    snapshot().replace('[40%]', '[101%]'), snapshot().replace(' active ', ' inactive '),
                    snapshot().replace('b'*64, 'b'*63), snapshot().replace('build 19817','build 01')):
            self.before.write_text(bad); self.after.write_text(bad)
            self.assertNotEqual(self.compare().returncode, 0)

    def test_duplicate_unknown_and_trailing_lines_refuse(self):
        for extra in ('build 19817', 'speaker card2 [40%] [on]', 'unexpected 1', 'STATE-READ'):
            for bad in (snapshot().replace('STATE-READ\n', extra+'\nSTATE-READ\n'), snapshot()+extra+'\n'):
                self.before.write_text(bad); self.after.write_text(bad)
                self.assertNotEqual(self.compare().returncode, 0)

    def test_runtime_path_and_type_are_validated(self):
        for old,new in [('/other.conf','/../other.conf'), ('/other.conf','//other.conf'),
                        (' file\n',' odd\n'), ('a'*64,'A'*64)]:
            bad=snapshot().replace(old,new)
            self.before.write_text(bad); self.after.write_text(bad)
            self.assertNotEqual(self.compare().returncode,0)

    def collector_fixture(self):
        import os
        import shlex
        root = self.root/'collector'
        for relative in ('bin', 'var/lib/lampos-update', 'proc/1', 'run/systemd/system',
                         'run/lampos-bus/voice/mute'):
            (root/relative).mkdir(parents=True, exist_ok=True)
        (root/'var/lib/lampos-update/state.json').write_text('{"sequence":19817}')
        (root/'proc/1/exe').write_bytes(b'synthetic executable')
        (root/'run/lampos-bus/voice/mute/latest').write_text('{"at_unix_ms":1000000}\n{"muted":false}\n')
        (root/'run/systemd/system/fixture.service').write_text('synthetic unit')
        (root/'run/systemd/system/alias.service').symlink_to('fixture.service')
        commands = {
            'sudo': 'shift; exec "$@"',
            'systemctl': 'if [ "$1" = show ]; then echo 1; else echo active; fi',
            'amixer': "printf '%s\\n' '[70%] [on]' '[65%] [on]'",
            'date': 'echo 1000000',
        }
        for name, body in commands.items():
            (root/'bin'/name).write_text('#!/bin/sh\n'+body+'\n')
            (root/'bin'/name).chmod(0o700)
        source=(HERE/'lamp/state.sh').read_text()
        for prefix in ('/run/', '/var/lib/', '/proc/'):
            source=source.replace(prefix,str(root)+prefix)
        source=source.replace('sha256sum', 'shasum -a 256')
        script=root/'capture.sh';script.write_text(source)
        return root, script, {**os.environ, 'PATH': str(root/'bin')+':'+os.environ['PATH']}

    def test_collector_keeps_all_speaker_channels_and_link_type(self):
        root, script, env = self.collector_fixture()
        result=subprocess.run(['bash',str(script)],env=env,capture_output=True,text=True,timeout=3)
        self.assertEqual(result.returncode,0,result.stderr)
        self.assertIn('speaker card0 [70%] [on] [65%] [on]',result.stdout)
        links=[line for line in result.stdout.splitlines() if 'alias.service ' in line]
        self.assertEqual(len(links),1)
        self.assertTrue(links[0].endswith(' link'))
        normalized=result.stdout.replace(str(root),'')
        self.before.write_text(normalized);self.after.write_text(normalized)
        self.assertEqual(self.compare().returncode,0,normalized)

    def test_failed_runtime_inventory_never_reports_complete_snapshot(self):
        root, script, env = self.collector_fixture()
        (root/'bin/find').write_text('#!/bin/sh\nexit 7\n')
        (root/'bin/find').chmod(0o700)
        result=subprocess.run(['bash',str(script)],env=env,capture_output=True,text=True,timeout=3)
        self.assertNotEqual(result.returncode,0)
        self.assertNotIn('STATE-READ',result.stdout)

    def test_linked_snapshot_is_refused(self):
        self.before.rename(self.root/'retained-before')
        self.before.symlink_to(self.root/'retained-before')
        self.assertNotEqual(self.compare().returncode,0)


if __name__=='__main__':
    unittest.main()
