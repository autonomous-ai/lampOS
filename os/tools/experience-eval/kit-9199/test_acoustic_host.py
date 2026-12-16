import copy
from contextlib import ExitStack
import io
import json
from pathlib import Path
import signal
import struct
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import acoustic_host as ah
import acoustic_report
import architecture_report as ar
import answer_capture
import evaluation as ev
import interleave
import run as runner
import test_core_loop_interleave as core_tests


def fixture():
    unit=ev.Unit('lamp-voice','10','a'*32)
    events=[(101,unit,"lamp-voice second: request 1: memory scope the room's: counts only"),
            (102,unit,'lamp-voice second: request 1 heard 7 words'),
            (103,unit,'lamp-voice second: request 1: its answer is played: call'),
            (104,unit,'lamp-voice second: request 1 first answer audio 2000 ms after the words were heard'),
            (104.5,unit,'lamp-voice second: request 1 piece 1 handed to the speaker: 1000 ms of audio')]
    plays=[{'scene':'A','i':0,'role':'line','scored':True,'utterance_id':'u0','t0':100,'t1':102}]
    result=ev.score_played_core(events,plays,0)
    result.update(clock_offset_s=0,clock_uncertainty_s=.02,journal_capture_complete=True,
                  measurement={'complete':True,'duration_s':10})
    buf=answer_capture.PCMBuffer(10);buf.append(b'\1\0' * 160000,99)
    return events,plays,result,buf


def measured():
    return {'version':ah.VERSION,'reason':'measured','origin_mac_s':99.3,
            'rate':16000,'ask_end':43200,'answer_start':75200}


class HostTests(unittest.TestCase):
    def test_unique_owned_answer_and_clock_mapping(self):
        events,plays,r,_=fixture()
        self.assertEqual(ah.owned_windows(events,plays,r),{'u0':(103.78,105.52)})
        r['clock_offset_s']=.4
        self.assertAlmostEqual(ah.owned_windows(events,plays,r)['u0'][0],103.38)

    def test_source_conflicts_and_missing_proof_refuse(self):
        for case in ('capture','clock','epoch','recovery','duplicate','other_play','other_answer','schedule','E'):
            events,plays,r,_=fixture()
            if case=='capture':r['journal_capture_complete']=False
            if case=='clock':r['clock_uncertainty_s']=.101
            if case=='epoch':events.append((100,ev.Unit('lamp-voice','10','b'*32),'continuity observation'))
            if case=='recovery':events.append((102.5,events[0][1],'lamp-voice second: request 1: its answer is held back: held'))
            if case=='duplicate':plays.append(plays[0].copy())
            if case=='other_play':plays.append({**plays[0],'utterance_id':'other','t0':104,'t1':105})
            if case=='other_answer':events.append((103.9,events[0][1],'lamp-voice second: request 2 piece 0 handed to the speaker: 1000 ms of audio'))
            if case=='schedule':events.append((103.9,'lamp-schedule','counts-only'))
            if case=='E':r['lines'][0]['scene']='E'
            self.assertEqual(ah.owned_windows(events,plays,r),{},case)

    def test_missing_first_piece_or_first_audio_and_reused_lifecycle_refuse(self):
        for case in ('later_piece','missing_first_audio','duplicate_start','duplicate_heard','repeated_first_audio','fixed_line'):
            events,plays,r,b=fixture()
            if case=='later_piece':events[-1]=(106,events[-1][1],events[-1][2].replace('piece 1','piece 7'))
            if case=='missing_first_audio':events=[e for e in events if 'first answer audio' not in e[2]]
            if case=='duplicate_start':events.append((102.4,events[0][1],events[0][2]))
            if case=='duplicate_heard':events.append((102.5,events[0][1],events[1][2].replace('7 words','9 words')))
            if case=='fixed_line':events[-2]=(events[-2][0],events[-2][1],events[-2][2]+': its fixed line, rendered ahead (synthetic)')
            if case=='repeated_first_audio':events.append((104.1,events[0][1],events[-2][2]))
            r.update(ev.score_played_core(events,plays,0))
            with patch.object(ah,'analyze_one') as analyze:
                ah.annotate_stopped(b,plays,r,events,{'u0':('synthetic','voice')},'python')
            analyze.assert_not_called()
            self.assertEqual(r['lines'][0]['acoustic'],ah.unknown(),case)

    def test_voice_reminder_offer_through_sanitizer_prevents_analysis(self):
        import journal_counts
        for stamp in (98.,103.9):
            events,plays,r,b=fixture()
            # Use real Unix timestamps then shift back for the synthetic fixture.
            raw=json.dumps({'_SYSTEMD_UNIT':'lamp-voice.service','_BOOT_ID':'a'*32,'_PID':'10',
                '__REALTIME_TIMESTAMP':str(round((1796000000+stamp)*1e6)),
                'MESSAGE':'lamp-voice schedule-consumer: reminder id 7 delivery 1: due, offered to the voice (attempt 1)'})
            parsed=ev.parse([journal_counts.sanitize(raw)])[0]
            events.append((parsed[0]-1796000000,parsed[1],parsed[2]))
            r.update(ev.score_played_core(events,plays,0))
            with patch.object(ah,'analyze_one') as analyze:
                ah.annotate_stopped(b,plays,r,events,{'u0':('synthetic','voice')},'python')
            analyze.assert_not_called()
            self.assertEqual(r['lines'][0]['acoustic'],ah.unknown())

    def test_competing_stream_start_before_later_piece_completion_refuses(self):
        import journal_counts
        for missing_onset in (False, True, 'piece_only'):
            events,plays,r,b=fixture()
            raw_events=[(90,"lamp-voice second: request 2: memory scope the room's: counts only"),
                        (91,'lamp-voice second: request 2 heard 4 words'),
                        (103.8,'lamp-voice second: request 2: its answer is played: call'),
                        (103.9,'lamp-voice second: request 2 first answer audio 12900 ms after the words were heard'),
                        (107.9,'lamp-voice second: request 2 piece 1 handed to the speaker: 4000 ms of audio')]
            for ts,message in raw_events:
                if missing_onset and 'first answer audio' in message:continue
                if missing_onset=='piece_only' and 'handed to the speaker' not in message:continue
                raw=json.dumps({'_SYSTEMD_UNIT':'lamp-voice.service','_BOOT_ID':'a'*32,'_PID':'10',
                    '__REALTIME_TIMESTAMP':str(round((1796000000+ts)*1e6)),'MESSAGE':message})
                parsed=ev.parse([journal_counts.sanitize(raw)])[0]
                events.append((parsed[0]-1796000000,parsed[1],parsed[2]))
            r.update(ev.score_played_core(events,plays,0))
            self.assertTrue(r['lines'][0]['direct'])
            with patch.object(ah,'analyze_one') as analyze:
                ah.annotate_stopped(b,plays,r,events,{'u0':('synthetic','voice')},'python')
            analyze.assert_not_called()
            self.assertEqual(r['lines'][0]['acoustic'],ah.unknown())

    def test_first_audio_anchors_search_not_later_piece_completion(self):
        events,plays,r,_=fixture()
        events[-1]=(106.5,events[-1][1],events[-1][2])
        r.update(ev.score_played_core(events,plays,0))
        self.assertEqual(ah.owned_windows(events,plays,r)['u0'],(103.78,105.52))
        # An exact duplicate log observation is not a second lifecycle.
        events.append(events[0]);events.append(events[-2])
        self.assertIn('u0',ah.owned_windows(events,plays,r))

    def test_stopped_annotation_preserves_proxy_and_never_persists_sources(self):
        e,p,r,b=fixture();proxy=r['lines'][0]['latency_s']
        with patch.object(ah,'analyze_one',return_value=measured()) as analyze:
            ah.annotate_stopped(b,p,r,e,{'u0':('synthetic-canary','voice-canary')},'python')
        self.assertEqual(r['lines'][0]['latency_s'],proxy)
        self.assertEqual(r['lines'][0]['acoustic'],measured())
        self.assertNotIn('canary',json.dumps(r))
        self.assertTrue(any(b.chunks[0][2]))
        self.assertLessEqual(analyze.call_args.args[2],45)
        snap=ar.snapshot(r)
        self.assertEqual(snap['lines'][0]['acoustic'],measured())
        self.assertEqual(snap['acoustic_qualification'],ah.QUALIFICATION)
        out=io.StringIO();acoustic_report.report({'version':'interleaved-eval/1','blocks':[
            {'block':0,'pair':0,'arm':'baseline','evaluation':snap}]},out)
        self.assertIn('\t2.0000\tmeasured',out.getvalue())
        self.assertFalse(r['acoustic_diagnostic']['headline_eligible'])

    def test_timeout_failure_and_total_budget_leave_unknown(self):
        for error in (ValueError('private error'),subprocess.TimeoutExpired('hidden',45)):
            e,p,r,b=fixture()
            with patch.object(ah,'analyze_one',side_effect=error):
                ah.annotate_stopped(b,p,r,e,{'u0':('synthetic','voice')},'python')
            self.assertEqual(r['lines'][0]['acoustic'],ah.unknown())
            self.assertNotIn('private error',json.dumps(r))
            self.assertTrue(r['acoustic_diagnostic']['failures'])
        e,p,r,b=fixture()
        with patch.object(ah.time,'monotonic',side_effect=[0,301,301]),patch.object(ah,'analyze_one') as call:
            ah.annotate_stopped(b,p,r,e,{'u0':('synthetic','voice')},'python')
        call.assert_not_called()
        self.assertEqual(r['acoustic_diagnostic']['failures'],{'analysis_budget_exhausted':1})

    def test_worker_timeout_kills_process_group(self):
        process=Mock();process.pid=123;process.poll.return_value=None
        process.communicate.side_effect=subprocess.TimeoutExpired('worker',.01)
        with patch.object(ah.subprocess,'Popen',return_value=process),patch.object(ah.os,'killpg') as kill:
            with self.assertRaises(subprocess.TimeoutExpired):ah.analyze_one('python',b'pcm',.01)
        kill.assert_called_once_with(123,signal.SIGKILL);process.wait.assert_called_once_with(timeout=3)

    def test_payload_bound_and_snapshot_reject_arbitrary_detector_content(self):
        e,p,r,b=fixture()
        b.chunks=[(99,109,bytearray(ah.MAX_BYTES+2))]
        with self.assertRaises(ValueError):ah.payload(b,p[0],r['lines'][0],('synthetic','voice'),(104,105))
        r['lines'][0]['acoustic']={**measured(),'text':'private-canary'}
        self.assertEqual(ar.snapshot(r)['lines'][0]['acoustic'],ah.unknown())

    def test_say_captures_only_matching_reference_in_ram_and_main_clears(self):
        with patch.object(runner,'ACOUSTIC_ENABLED',True),patch.object(runner,'ACOUSTIC_SOURCES',{}), \
             patch.object(runner,'LAST_SYNTHETIC_PLAY',None),patch.object(runner,'PLAYS_PATH',None), \
             patch.object(runner,'RECORDER',None),patch.object(runner,'now',side_effect=[100,102]), \
             patch.object(runner.subprocess,'run') as command:
            start,end=runner.say('synthetic-canary','Voice')
            plays=[];runner.record_play(plays,'A',0,'synthetic-canary',start,end)
            runner.record_play(plays,'A',1,'different',start,end)
            self.assertEqual(runner.ACOUSTIC_SOURCES,{'utterance-0':('synthetic-canary','Voice')})
            self.assertNotIn('canary',json.dumps(plays))
            command.assert_called_once_with(['say','-v','Voice','synthetic-canary'])
            with patch.object(runner,'run_main',side_effect=RuntimeError('stop')):
                with self.assertRaises(RuntimeError):runner.main()
            self.assertEqual(runner.ACOUSTIC_SOURCES,{})
            self.assertIsNone(runner.LAST_SYNTHETIC_PLAY)

    def test_plan_never_probes_even_with_acoustic_path(self):
        with patch.object(ah,'preflight',side_effect=AssertionError('unexpected I/O')),patch('sys.stdout',io.StringIO()) as out:
            self.assertEqual(interleave.main(['--core-loop-pair','--acoustic-python','missing']),0)
        self.assertTrue(json.loads(out.getvalue())['acoustic_diagnostic'])

    def test_report_and_flag_forwarding_keep_guards(self):
        session=core_tests.CoreLoopInterleaveTests().session()
        with tempfile.TemporaryDirectory() as d:
            here=Path(d);(here/'results').mkdir()
            def child(command,**kwargs):
                self.assertEqual(command[command.index('--acoustic-python')+1],'isolated-python')
                self.assertIn('--expected-loop',command)
                _,_,r,_=fixture();r['lines'][0]['acoustic']=measured()
                label=command[command.index('--label')+1]
                (here/'results'/f'1-{label}-test.json').write_text(json.dumps(r))
            with patch.object(interleave,'HERE',here),patch.object(interleave.datetime,'datetime') as clock, \
                 patch.object(interleave,'run_child',side_effect=child):
                clock.now.return_value=SimpleNamespace(hour=23)
                value=interleave.run_blocks(interleave.plan(1),0,'test',here/'out.json',
                                           arm_session=session,acoustic_python='isolated-python')
            self.assertEqual(value['architecture']['overall'],'INCONCLUSIVE')
            self.assertIsNone(value['comparison']['keep'])
            text=(here/'out.txt').read_text()
            self.assertIn(ah.QUALIFICATION,text)
            self.assertIn('KR3 headline stays proxy',text)
        session.restore.assert_called_once()

    def test_capture_stops_and_restores_before_analysis(self):
        order=[]
        recorder=Mock();recorder.stop.side_effect=lambda:order.append('stop')
        recorder.buffer.clear.side_effect=lambda:order.append('clear')
        def annotate(buffer,plays,result,*args):
            order.append('acoustic');result['acoustic_diagnostic']={}
        with tempfile.TemporaryDirectory() as directory,ExitStack() as stack:
            stack.enter_context(patch.object(runner,'HERE',directory))
            stack.enter_context(patch.object(runner,'lines',[]))
            stack.enter_context(patch.object(runner.sys,'argv',['run.py','--scenes','A','--no-day-zone',
                '--judge-answers','--empty-room','--mic-device','0','--acoustic-python','python']))
            clock=stack.enter_context(patch.object(runner.datetime,'datetime'))
            clock.now.return_value=SimpleNamespace(hour=23,strftime=lambda fmt:'test')
            stack.enter_context(patch.object(runner.os.path,'isfile',return_value=True))
            stack.enter_context(patch.object(ah,'preflight',return_value={'numpy':'test','scipy':'test'}))
            stack.enter_context(patch.object(ah,'annotate_stopped',side_effect=annotate))
            stack.enter_context(patch.object(answer_capture,'Recorder',return_value=recorder))
            stack.enter_context(patch.object(answer_capture,'Decoder'))
            stack.enter_context(patch.object(answer_capture,'score_answers',return_value={'lines':[],'counts':{}}))
            stack.enter_context(patch.object(runner.subprocess,'run',side_effect=AssertionError('unmocked I/O')))
            stack.enter_context(patch.object(runner,'lamp',side_effect=['17097','0']))
            stack.enter_context(patch.object(runner,'lamp_script',side_effect=lambda n,*a:order.append(n) or 'ok'))
            stack.enter_context(patch.object(runner,'clock_offset',return_value=.4))
            stack.enter_context(patch.object(runner,'CLOCK_ERROR_S',.01))
            stack.enter_context(patch.object(runner.threading,'Thread'))
            stack.enter_context(patch.object(runner.time,'sleep'))
            stack.enter_context(patch.object(runner,'say',return_value=(100,101)))
            stack.enter_context(patch.object(runner,'wait_for',return_value=(0,(102,'lamp-voice','count-only'))))
            stack.enter_context(patch.object(runner,'play',side_effect=lambda *a:order.append('play') or {}))
            stack.enter_context(patch('builtins.print'))
            self.assertEqual(runner.main(),0)
        self.assertLess(order.index('play'),order.index('stop'))
        self.assertLess(order.index('stop'),order.index('restore.sh'))
        self.assertLess(order.index('restore.sh'),order.index('acoustic'))
        self.assertLess(order.index('acoustic'),order.index('clear'))


if __name__=='__main__':unittest.main()
