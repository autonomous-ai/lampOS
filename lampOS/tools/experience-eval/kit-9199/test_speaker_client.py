"""Client bridge tests: mocked rendering and actual sleep-only owner processes."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import time
import unittest
from unittest.mock import patch
import wave

import speaker_client as client
import speaker_owner as owner
import test_speaker_owner as fixtures
import run as runner


class Client(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.Owner()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        f = self.fixture
        self.env = patch.dict(os.environ, {'SPEAKER_OWNER':'1', 'EVAL_SPEAKER_ROOT':str(f.root),
            'EVAL_SPEAKER_GENERATION':f.generation, 'PLAY_AT':''})
        self.env.start()
        self.addCleanup(self.env.stop)

    def render(self, argv, **kwargs):
        self.assertEqual(kwargs['timeout'], 30)
        self.assertTrue(kwargs['check'])
        if argv[0] == '/usr/bin/say':
            self.assertEqual(argv[1], '-o')
            Path(argv[2]).write_bytes(b'fixture')
        elif argv[0] == '/usr/bin/afconvert':
            with wave.open(argv[-1], 'wb') as stream:
                stream.setparams((1,2,8000,0,'NONE','not compressed'))
                stream.writeframes(b'\0\0'*8000)
        else:
            self.fail('only file rendering commands belong to client')
        return subprocess.CompletedProcess(argv, 0)

    def test_rendered_line_uses_owned_receipt_and_keeps_record_timestamps(self):
        f=self.fixture
        p=f.launch('.05')
        began=time.monotonic()
        with patch.object(client.subprocess, 'run', side_effect=self.render) as render:
            t0,t1=client.say('synthetic fixture', 'fixture-voice')
        elapsed=time.monotonic()-began
        self.assertEqual(render.call_count, 2)
        self.assertLess(t0,t1)
        self.assertLess(elapsed,2)
        print(f'client mock rendering through owned sleep receipt: {elapsed:.3f}s',flush=True)
        self.assertFalse(Path(render.call_args_list[0].args[0][2]).exists())
        with patch.object(runner.speaker_client,'say',return_value=(t0,t1)), patch.object(runner,'PLAY_AT',None):
            self.assertEqual(runner.say('synthetic fixture'),(t0,t1))
            records=[]
            with patch.object(runner,'PLAYS_PATH',None):
                runner.record_play(records,'A',0,'synthetic fixture',t0,t1)
            self.assertEqual(records[0]['timing_source'],'local_owner_process')
        owner.close(f.root,f.generation)
        self.assertEqual(p.wait(timeout=5),0)

    def test_partial_or_remote_configuration_never_falls_back_to_direct_say(self):
        for changes in ({'EVAL_SPEAKER_GENERATION':''},{'EVAL_SPEAKER_ROOT':'relative'},
                        {'PLAY_AT':'remote'},{'SPEAKER_OWNER':'0'}):
            with self.subTest(changes=changes), patch.dict(os.environ,changes), \
                    patch.object(runner,'PLAY_AT',None), patch.object(runner,'log'), \
                    patch.object(client.subprocess,'run') as commands, self.assertRaises(SystemExit) as error:
                runner.say('synthetic fixture')
            self.assertEqual(error.exception.code,5)
            commands.assert_not_called()

    def test_render_failure_keeps_queue_empty_and_has_no_playback_fallback(self):
        f=self.fixture; p=f.launch()
        with patch.object(client.subprocess,'run',side_effect=subprocess.TimeoutExpired('fixture',30)), \
                patch.object(runner,'PLAY_AT',None), patch.object(runner,'log'), self.assertRaises(SystemExit) as error:
            runner.say('synthetic fixture')
        self.assertEqual(error.exception.code,5)
        self.assertEqual(list((f.root/'requests').iterdir()),[])
        owner.close(f.root,f.generation); self.assertEqual(p.wait(timeout=5),0)

    def test_rendering_time_counts_against_lease(self):
        f=self.fixture; p=f.launch()
        def expired(argv,**kwargs):
            result=self.render(argv,**kwargs)
            if argv[0]=='/usr/bin/afconvert':
                with owner.locked(f.root):
                    _, state=owner.state(f.root,f.generation)
                    state['sample']=owner.clock()-owner.STALE-1
                    owner.save(f.root/'state.json',state)
            return result
        with patch.object(client.subprocess,'run',side_effect=expired),self.assertRaises(owner.Incomplete):
            client.say('synthetic fixture')
        self.assertEqual(list((f.root/'requests').iterdir()),[])
        self.assertEqual(p.wait(timeout=5),0)

    def test_invalid_or_failed_receipts_have_no_timestamps(self):
        f=self.fixture; key='b'*32
        cases=[{'status':'closed'}, {'status':'ok','t0':4,'t1':3},
               {'status':'ok','t0':True,'t1':3}, {'status':'ok','t0':1,'t1':float('inf')},
               {'status':'ok','key':'c'*32,'t0':1,'t1':2}]
        for value in cases:
            (f.root/'replies'/(key+'.json')).write_text(json.dumps({'key':key,**value}))
            with self.subTest(value=value),patch.object(owner,'enqueue',return_value=key),self.assertRaises(owner.Incomplete):
                client.play(f.root,f.generation,f.wav)

    def test_finish_waits_for_closed_receipt_before_unload(self):
        f=self.fixture; p=f.launch('30')
        owner.enqueue(f.root,f.generation,f.wav)
        f.wait_for(lambda:(f.root/'fixture-player-pid').exists())
        player=f.player_pid()
        def unload(root,generation):
            self.assertEqual(f.current()['phase'],'closed')
            self.assertIsNone(f.current()['active'])
            f.assert_player_gone(player)
        with patch.object(owner,'unload',side_effect=unload) as remove:
            self.assertEqual(client.finish(f.root,f.generation),'UNCHANGED')
            remove.assert_called_once()
        self.assertEqual(p.wait(timeout=5),0)

    def test_finish_preserves_changed_snapshot_and_retains_incomplete_state(self):
        f=self.fixture; p=f.launch()
        f.settings.write_text(json.dumps({**fixtures.ORIGINAL,'volume':21}))
        with patch.object(owner,'unload'):
            self.assertEqual(client.finish(f.root),'PRESERVED')
        self.assertEqual(p.wait(timeout=5),0)
        with owner.locked(f.root):
            _,state=owner.state(f.root,f.generation)
            state.update(phase='incomplete',owner_group=None)
            owner.save(f.root/'state.json',state)
        with patch.object(owner,'unload',side_effect=[owner.Incomplete(),None]) as remove,self.assertRaises(owner.Incomplete):
            client.finish(f.root,f.generation)
        self.assertEqual(remove.call_count,2)


if __name__=='__main__':
    unittest.main(verbosity=2)
