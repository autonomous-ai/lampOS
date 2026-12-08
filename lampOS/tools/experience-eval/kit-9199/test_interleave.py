import io
import json
from pathlib import Path
from types import SimpleNamespace
import tempfile
import unittest
from unittest.mock import patch

import interleave
import score


class InterleaveTests(unittest.TestCase):
    def setUp(self):
        proof={'installed':{'sequence':17097,'commit':'a'*40},
               'integration':{'commit':'b'*40,'base':{'sequence':17097}},'status':'verified'}
        guard=patch.object(interleave.build_guard,'verify',return_value=proof)
        guard.start()
        self.addCleanup(guard.stop)

    def test_four_mocked_blocks_keep_pairs_and_never_invent_a_ratio(self):
        with tempfile.TemporaryDirectory() as d:
            here=Path(d);(here/'results').mkdir()
            def fake_run(command,**kwargs):
                label=command[command.index('--label')+1]
                result=score.score_played([], [{'scene':'A','i':0,'t0':100,'t1':101,'utterance_id':'utterance-0'}],0)
                result['measurement']={'duration_s':100,'complete':True}
                (here/'results'/f'123-{label}-synthetic.json').write_text(json.dumps(result))
                self.assertIn('--no-day-zone',command)
                self.assertNotIn('--installed-wake',command)
            with patch.object(interleave,'HERE',here),patch.object(interleave.datetime,'datetime') as clock, \
                 patch.object(interleave,'transition') as transition, \
                 patch.object(interleave,'run_child',side_effect=fake_run):
                clock.now.return_value=SimpleNamespace(hour=23)
                result=interleave.run_blocks(interleave.plan(2),0,'test',here/'comparison.json')
            self.assertEqual([b['score']['block_id'] for b in result['blocks']],[0,0,1,1])
            self.assertEqual([c.args[0] for c in transition.call_args_list],['baseline','new','baseline','new','baseline'])
            self.assertIsNone(result['comparison']['ratio'])
            self.assertIn('Verdict: not established',(here/'comparison.txt').read_text())

    def test_default_is_plan_only(self):
        with patch('sys.stdout',io.StringIO()) as out,patch.object(interleave,'run_child') as run:
            self.assertEqual(interleave.main([]),0)
        run.assert_not_called()
        self.assertEqual([b['arm'] for b in json.loads(out.getvalue())['blocks']],['baseline','new','baseline','new'])

    def test_execution_refuses_missing_empty_room_before_device_command(self):
        with patch('sys.stderr',io.StringIO()),patch.object(interleave,'run_child') as run:
            with self.assertRaises(SystemExit):interleave.main(['--execute','--mic-device','0'])
        run.assert_not_called()

    def test_execution_refuses_daytime(self):
        with patch('sys.stderr',io.StringIO()),patch.object(interleave,'run_child') as run, \
             patch.object(interleave.datetime,'datetime') as clock:
            clock.now.return_value=SimpleNamespace(hour=12)
            with self.assertRaises(SystemExit):interleave.main(['--execute','--empty-room','--mic-device','0'])
        run.assert_not_called()

    def test_pair_bounds(self):
        for value in (0,5,-1,1.5,True):
            with self.assertRaises(ValueError):interleave.plan(value)
        self.assertEqual([b['pair'] for b in interleave.plan(2)],[0,0,1,1])

    def test_failure_restores_baseline_without_deleting_build(self):
        with tempfile.TemporaryDirectory() as d,patch.object(interleave.datetime,'datetime') as clock, \
             patch.object(interleave,'transition') as transition, \
             patch.object(interleave,'run_child',side_effect=RuntimeError('synthetic failure')):
            clock.now.return_value=SimpleNamespace(hour=23)
            result=interleave.run_blocks(interleave.plan(1),0,'test',Path(d)/'out.json')
            self.assertEqual(result['status'],'failed')
            self.assertIsNone(result['comparison']['ratio'])
            self.assertIn('Verdict: not established',(Path(d)/'out.txt').read_text())
        self.assertEqual([c.args for c in transition.call_args_list],[('baseline',),('baseline',)])
        script=(interleave.HERE/'lamp/baseline-core-loop.sh').read_text()
        self.assertNotIn('rm -rf',script)
        self.assertNotIn('"$B"',script)


if __name__=='__main__':unittest.main()
