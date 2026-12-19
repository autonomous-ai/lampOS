"""Synthetic journals only: no audio, network, device, or paid calls."""
import contextlib
import io
import json
from pathlib import Path
import tempfile
import unittest
import wake_score as w

SHA = 'a' * 64

def block(name='call-1', start=100, end=110, kind='calls', said=2, sha=SHA, **extra):
    return dict(name=name, start=start, end=end, kind=kind, calls_said=said, model_sha256=sha, **extra)

def line(at, score, unit='lamp-name', suffix=' began_ms_ago=200'):
    return f'{at} lamp {unit}[123]: lamp-name: heard its name: score={score}{suffix}\n'

class WakeScoreTests(unittest.TestCase):
    def test_three_bars_inclusive(self):
        r = w.score([line(101+i, v) for i,v in enumerate(['0.799','0.800','0.849','0.850','0.899','0.900','1.000'])], [block()])
        self.assertEqual(r['blocks'][0]['by_bar'], {'0.80':6, '0.85':4, '0.90':2})
        self.assertEqual(r['by_model_and_bar'][0]['wake_events_per_said_call'], 3)
        self.assertIsNone(r['by_model_and_bar'][0]['unique_calls_heard'])

    def test_half_open_boundary_and_gaps(self):
        r = w.score([line(t,'0.9') for t in [99,100,109,110,119,120]],
                    [block(),block('room-1',110,120,'room_talk',0)])
        self.assertEqual([x['logged_wakes'] for x in r['blocks']], [2,2])
        self.assertEqual(r['unassigned_wakes'], 2)
        self.assertEqual(r['by_model_and_bar'][0]['logged_false_wakes_per_hour'],720)

    def test_began_age_does_not_change_owner(self):
        r=w.score([line(110,'0.900',suffix=' began_ms_ago=5000')], [block(),block('r',110,120,'room_talk',0)])
        self.assertEqual([x['logged_wakes'] for x in r['blocks']], [0,1])

    def test_models_and_blocks_aggregate_separately(self):
        r=w.score([line(t,'0.850') for t in [101,111,121]],
                  [block(),block('c2',110,120,said=3),block('other',120,130,sha='b'*64)])
        self.assertEqual([(x['call_wakes'],x['calls_said']) for x in r['by_model_and_bar']], [(2,5),(2,5),(0,5),(1,2),(1,2),(0,2)])

    def test_no_room_exposure_is_unknown(self):
        r=w.score([], [block()])['by_model_and_bar'][0]
        self.assertEqual(r['call_wakes'],0)
        self.assertIsNone(r['false_wakes']); self.assertIsNone(r['logged_false_wakes_per_hour'])

    def test_room_only_has_no_call_denominator(self):
        r=w.score([], [block(kind='room_talk',said=0)])['by_model_and_bar'][0]
        self.assertIsNone(r['calls_said']); self.assertEqual(r['false_wakes'],0)

    def test_ignores_other_services_near_and_passed_over(self):
        r=w.score([line(101,'0.900',unit='lamp-voice'),
                   '102 lamp lamp-name[2]: lamp-name: near its name: score=0.999 began_ms_ago=2\n',
                   '103 lamp lamp-name[2]: lamp-name: passed over a hearing that began while the lamp spoke: score=1.000\n'], [block()])
        self.assertEqual(r['blocks'][0]['logged_wakes'],0)

    def test_every_line_counts_including_identical(self):
        r=w.score([line(101,'0.900')]*2,[block()])
        self.assertEqual(r['blocks'][0]['logged_wakes'],2)

    def test_json_journal(self):
        raw=json.dumps({'_SYSTEMD_UNIT':'lamp-name.service','__REALTIME_TIMESTAMP':'101123456',
                        'MESSAGE':'lamp-name: heard its name: score=0.900 began_ms_ago=200 rescued=yes after_speech_ms=17',
                        'IGNORED':'private content'})
        r=w.score([raw],[block()])
        self.assertEqual(r['blocks'][0]['wakes'],[{'at':'101.123456','score':'0.900'}])
        self.assertNotIn('private content',json.dumps(r))

    def test_new_os_pai_name_lines(self):
        raw=json.dumps({'_SYSTEMD_UNIT':'pai-name.service','__REALTIME_TIMESTAMP':'101500000',
                        'MESSAGE':'pai-name: heard its name: score=0.950 began_ms_ago=200'})
        r=w.score([line(101,'0.900',unit='pai-name').replace('lamp-name:','pai-name:'),raw],[block()])
        self.assertEqual(r['blocks'][0]['wakes'],[{'at':'101','score':'0.900'},{'at':'101.5','score':'0.950'}])

    def test_wrong_json_service_ignored(self):
        r=w.score([json.dumps({'_SYSTEMD_UNIT':'lamp-voice.service','MESSAGE':'lamp-name: heard its name: score=0.900'})],[block()])
        self.assertEqual(r['blocks'][0]['logged_wakes'],0)

    def test_iso_timezone_and_epoch_equivalent(self):
        r=w.score([line('2026-12-01T10:00:01.123456+07:00','0.850')],
                  [block(start='2026-12-01T03:00:00Z',end='2026-12-01T03:00:02+00:00')])
        self.assertEqual(r['blocks'][0]['logged_wakes'],1)

    def test_unsorted_blocks_and_lines(self):
        r=w.score([line(115,'0.900'),line(101,'0.800'),line(100,'0.850')],
                  [block('later',110,120),block()])
        self.assertEqual([x['name'] for x in r['blocks']],['call-1','later'])
        self.assertEqual([x['at'] for x in r['blocks'][0]['wakes']],['100','101'])

    def test_invalid_blocks_rejected(self):
        cases=[[],{},[block(),block('overlap',109,120)], [block(),block(start=110,end=120)],
               [block(sha='abc')],[block(start=110,end=100)],[block(said=True)],
               [block(kind='room_talk',said=1)],[block(said=0)],[block(kind='bad')],
               [block(start='2026-12-01T03:00:00')],[block(start='NaN')],
               [block(logging_bar=1.1)],[block(name='words here')],[block(text='not allowed')],
               [block(start=True)],[block(end=float('inf'))]]
        for data in cases:
            with self.subTest(data=data),self.assertRaises(ValueError): w.score([],data)

    def test_invalid_wake_records_fail_without_content(self):
        raw_cases=[line(101,'NaN'),line(101,'1.001'),line(101,'-0.1'),line('nonsense','0.9'),
                   line(101,'0.9',suffix=' private content'),
                   'Dec 01 03:00:01.000 lamp lamp-name[1]: lamp-name: heard its name: score=0.900',
                   '{invalid private content',
                   json.dumps({'_SYSTEMD_UNIT':'lamp-name.service','__REALTIME_TIMESTAMP':'bad','MESSAGE':'lamp-name: heard its name: score=0.900'})]
        for raw in raw_cases:
            with self.subTest(raw=raw),self.assertRaises(ValueError) as caught: w.score([raw],[block()])
            self.assertNotIn('private content',str(caught.exception))

    def test_logging_bar_censoring_reported(self):
        r=w.score([], [block(logging_bar='0.90')])
        self.assertEqual([x['below_logging_bar_blocks'] for x in r['by_model_and_bar']], [['call-1'],['call-1'],[]])
        self.assertEqual(w.score([],[block()])['by_model_and_bar'][0]['unknown_logging_bar_blocks'],['call-1'])

    def test_score_only_and_optional_suffixes(self):
        for suffix in ['', ' began_ms_ago=0', ' began_ms_ago=0 rescued=no', ' began_ms_ago=0 after_speech_ms=1']:
            with self.subTest(suffix=suffix):
                self.assertEqual(w.score([line(101,'0.900',suffix=suffix)],[block()])['blocks'][0]['logged_wakes'],1)

    def test_cli_json_and_table(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);(root/'journal').write_text(line(101,'0.850'));(root/'blocks').write_text(json.dumps([block()]))
            args=['--journal',str(root/'journal'),'--blocks',str(root/'blocks')]
            for fmt in ['json','table']:
                stdout=io.StringIO()
                with contextlib.redirect_stdout(stdout):code=w.main(args+['--format',fmt])
                self.assertEqual(code,0)
                if fmt=='json':self.assertEqual(json.loads(stdout.getvalue())['schema'],'wake-block-score/2')
                else:self.assertIn('1/2',stdout.getvalue())

    def test_cli_failure_emits_no_partial_report_or_content(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);(root/'journal').write_text(line(101,'0.850')+line(102,'0.9',suffix=' private content'));(root/'blocks').write_text(json.dumps([block()]))
            stdout,stderr=io.StringIO(),io.StringIO()
            with contextlib.redirect_stdout(stdout),contextlib.redirect_stderr(stderr):
                code=w.main(['--journal',str(root/'journal'),'--blocks',str(root/'blocks')])
            self.assertEqual(code,2);self.assertEqual(stdout.getvalue(),'')
            self.assertNotIn('private content',stderr.getvalue())

def near_line(at, value, unit='lamp-name'):
    return f'{at} lamp {unit}[123]: lamp-name: near its name: score={value} began_ms_ago=320\n'


class NearScoreTests(unittest.TestCase):
    def test_sub_bar_peak_included_at_080_only(self):
        r=w.score([near_line(101,'0.815')],[block(logging_bar=0.9)],'near',0.5)
        self.assertEqual(r['source'],'near')
        self.assertEqual(r['blocks'][0]['by_bar'],{'0.80':1,'0.85':0,'0.90':0})
        self.assertEqual(r['blocks'][0]['near_hearings'],[{'at':'101','score':'0.815'}])
        self.assertEqual(r['blocks'][0]['logging_bar'],'0.5')
        self.assertEqual(r['blocks'][0]['wake_logging_bar'],'0.9')
        self.assertTrue(all(not row['below_logging_bar_blocks'] for row in r['by_model_and_bar']))

    def test_same_hearing_on_both_streams_never_added(self):
        lines=[near_line(101,'0.950'),line(101.1,'0.950')]
        r=w.score(lines,[block()],'near',0.5)
        self.assertEqual(r['blocks'][0]['logged_near_hearings'],1)
        self.assertEqual(r['by_model_and_bar'][0]['call_near_hearings'],1)
        self.assertNotIn('call_wakes',r['by_model_and_bar'][0])
        self.assertEqual(w.score(lines,[block()])['blocks'][0]['logged_wakes'],1)

    def test_no_temporal_pairing_or_fallback_to_heard(self):
        r=w.score([near_line(101,'0.800'),line(101.1,'0.990'),line(102,'0.990')],[block()],'near',0.5)
        self.assertEqual(r['blocks'][0]['by_bar'],{'0.80':1,'0.85':0,'0.90':0})
        empty=w.score([line(101,'0.990')],[block()],'near',0.5)
        self.assertEqual(empty['blocks'][0]['logged_near_hearings'],0)

    def test_near_boundary_and_duplicate_lines(self):
        r=w.score([near_line(110,'0.900')]*2+[near_line(120,'0.900')],
                  [block(),block('r',110,120,'room_talk',0)],'near',0.5)
        self.assertEqual([b['logged_near_hearings'] for b in r['blocks']],[0,2])
        self.assertEqual(r['unassigned_near_hearings'],1)
        self.assertEqual(r['by_model_and_bar'][0]['room_near_hearings'],2)
        self.assertEqual(r['by_model_and_bar'][0]['room_near_hearings_per_hour'],720)

    def test_near_json_uses_actual_producer_grammar(self):
        raw=json.dumps({'_SYSTEMD_UNIT':'lamp-name.service','__REALTIME_TIMESTAMP':'101000000',
                        'MESSAGE':'lamp-name: near its name: score=0.850 began_ms_ago=400'})
        r=w.score([raw],[block()],'near',0.5)
        self.assertEqual(r['blocks'][0]['by_bar'],{'0.80':1,'0.85':1,'0.90':0})

    def test_near_wrong_producer_and_under_bar_are_not_candidates(self):
        raw=[near_line(101,'0.990','lamp-voice'),
             '102 lamp lamp-name[1]: lamp-name: under its bars: best=0.310 began_ms_ago=160\n']
        self.assertEqual(w.score(raw,[block()],'near',0.5)['blocks'][0]['logged_near_hearings'],0)

    def test_near_floor_unknown_and_censored(self):
        r=w.score([],[block()],'near')
        self.assertEqual(r['by_model_and_bar'][0]['unknown_logging_bar_blocks'],['call-1'])
        r=w.score([],[block(logging_bar=0.95)],'near',0.85)
        self.assertEqual([row['below_logging_bar_blocks'] for row in r['by_model_and_bar']],[['call-1'],[],[]])

    def test_invalid_source_and_floor(self):
        for source,floor in [('other',None),('heard',0.5),('near',0.9),('near',1),('near',0.01),('near','NaN'),('near',True)]:
            with self.subTest(source=source,floor=floor),self.assertRaises(ValueError):
                w.score([],[block(logging_bar=0.9)],source,floor)

    def test_malformed_near_fails_without_message_content(self):
        for raw in [near_line(101,'NaN'),near_line(101,'1.100'),near_line(101,'0.815').rstrip()+' private content',
                    '101 lamp lamp-name[1]: lamp-name: near its name: score=0.815']:
            with self.subTest(raw=raw),self.assertRaises(ValueError) as caught:
                w.score([raw],[block()],'near',0.5)
            self.assertNotIn('private content',str(caught.exception))

    def test_near_models_and_call_denominators(self):
        r=w.score([near_line(101,'0.815'),near_line(111,'0.900')],
                  [block(),block('b',110,120,sha='b'*64,said=5)],'near',0.5)
        self.assertEqual([(row['call_near_hearings'],row['calls_said']) for row in r['by_model_and_bar']],
                         [(1,2),(0,2),(0,2),(1,5),(1,5),(1,5)])

    def test_near_cli_formats_and_no_actual_wake_claim(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);(root/'journal').write_text(near_line(101,'0.815')+line(102,'0.950'))
            (root/'blocks').write_text(json.dumps([block(logging_bar=0.9)]))
            args=['--journal',str(root/'journal'),'--blocks',str(root/'blocks'),'--source','near','--near-bar','0.5']
            for fmt in ['json','table']:
                stdout=io.StringIO()
                with contextlib.redirect_stdout(stdout):code=w.main(args+['--format',fmt])
                self.assertEqual(code,0)
                if fmt=='json':
                    r=json.loads(stdout.getvalue());self.assertEqual(r['by_model_and_bar'][0]['call_near_hearings'],1)
                else:
                    self.assertIn('near peak crossings / calls said',stdout.getvalue())
                    self.assertIn('room false candidates',stdout.getvalue())


if __name__=='__main__': unittest.main()
