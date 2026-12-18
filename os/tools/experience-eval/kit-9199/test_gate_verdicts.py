"""Synthetic count-only gate journals; no network or device access."""
import contextlib
import io
import json
from pathlib import Path
import tempfile
import unittest
import gate_verdicts as g

WINDOW="begun within 20 s of the end of the lamp's last words (LAMP_SIMPLE_CALL)"
CALL='lamp-name heard "Hey Lamp" at its start, or a tap or a computer\'s turn called it'
HELD='not "Hey Lamp", and no conversation going on (LAMP_SIMPLE_CALL)'

def log(t,msg,pid=10,host='lamp',route='second',unit='lamp-voice'):
    return f'{t} {host} {unit}[{pid}]: lamp-voice {route}: {msg}\n'

def heard(q,words=5):return f'request {q} heard {words} words, the last 120 ms after the line ended'
def verdict(q,reason=WINDOW,held=False):return f'request {q}: its answer is {"held back" if held else "played"}: {reason}'

class GateTests(unittest.TestCase):
    def test_window_call_hold_and_zero_words(self):
        lines=[log(100,heard(1)),log(101,verdict(1)),log(102,heard(2)),log(103,verdict(2,CALL)),
               log(104,heard(3)),log(105,verdict(3,HELD,True)),log(106,heard(4,0))]
        r=g.analyze(lines)
        self.assertEqual([x['category'] for x in r['rows']],['simple_window_20s','simple_called','simple_held','no_verdict'])
        self.assertEqual(r['summary']['verdicts'],{'answered':2,'held':1,'unknown':1})
        self.assertEqual(r['summary']['zero_word_rows'],1)

    def test_exact_categories_not_substrings(self):
        r=g.analyze([log(100,verdict(1,'private window call tap computer words'))])
        self.assertEqual(r['rows'][0]['category'],'unknown_reason')
        self.assertIsNone(r['rows'][0]['first_verdict']['reason'])
        self.assertNotIn('private window',json.dumps(r))

    def test_incompatible_reason_does_not_admit_line(self):
        r=g.analyze([log(100,verdict(1,WINDOW,True))])
        self.assertEqual(r['rows'][0]['verdict'],'held')
        self.assertEqual(r['rows'][0]['category'],'unknown_reason')

    def test_every_allowlisted_reason(self):
        for reason,(decision,category) in g.REASONS.items():
            with self.subTest(category=category):
                r=g.analyze([log(100,verdict(1,reason,decision=='held'))])
                self.assertEqual(r['rows'][0]['category'],category)
                self.assertEqual(r['rows'][0]['first_verdict']['reason'],reason)

    def test_known_conversation_suffix_only(self):
        for suffix in g.SUFFIXES:
            r=g.analyze([log(100,verdict(1,'a conversation with the lamp is going on'+suffix))])
            self.assertEqual(r['rows'][0]['category'],'conversation')
            self.assertIsNotNone(r['rows'][0]['first_verdict']['qualifier'])
        r=g.analyze([log(100,verdict(1,WINDOW+' private payload'))])
        self.assertEqual(r['rows'][0]['category'],'unknown_reason')

    def test_same_request_other_pids_boots_and_routes_never_merge(self):
        lines=[log(100,heard(1),pid=10,host='boot-'+'a'*32),log(101,verdict(1),pid=10,host='boot-'+'b'*32),
               log(102,verdict(1),pid=11,host='boot-'+'a'*32),log(103,verdict(1),pid=10,route='provider',host='boot-'+'a'*32)]
        r=g.analyze(lines)
        self.assertEqual(len(r['rows']),4)
        self.assertEqual(r['rows'][0]['verdict'],'unknown')

    def test_missing_verdict_stays_unknown_orphan_explicit(self):
        r=g.analyze([log(100,heard(1)),log(101,verdict(2))])
        self.assertEqual(r['summary']['with_heard_count'],1)
        self.assertEqual(r['summary']['verdict_only_rows'],1)
        self.assertEqual(r['rows'][0]['category'],'no_verdict')

    def test_mixed_verdicts_preserve_first_and_last(self):
        r=g.analyze([log(103,verdict(1)),log(100,heard(1)),log(102,verdict(1,HELD,True))])
        row=r['rows'][0]
        self.assertEqual(row['verdict'],'mixed')
        self.assertEqual(row['first_verdict']['verdict'],'held')
        self.assertEqual(row['last_verdict']['verdict'],'answered')
        self.assertEqual(len(row['verdicts']),2)

    def test_repeated_heard_counts_not_silently_unique(self):
        r=g.analyze([log(100,heard(1)),log(101,heard(1,6)),log(102,verdict(1))])
        self.assertTrue(r['rows'][0]['ambiguous_line'])
        self.assertIsNone(r['rows'][0]['words'])
        self.assertEqual(r['summary']['ambiguous_line_rows'],1)

    def test_identical_export_records_deduplicated(self):
        r=g.analyze([log(100,heard(1))]*2+[log(101,verdict(1))]*2)
        self.assertEqual(r['summary']['duplicate_records'],2)
        self.assertFalse(r['rows'][0]['ambiguous_line'])

    def test_byte_counts_and_other_services_cannot_make_requests(self):
        r=g.analyze([log(100,'chat request 1000 bytes, 2 messages, 0 tools'),log(101,heard(1),unit='lamp-actions'),
                   log(102,'request 7: memory scope the room\'s: private content'),
                   log(103,'request 8 first answer audio 200 ms after the words were heard')])
        self.assertEqual(r['rows'],[])
        self.assertNotIn('private content',json.dumps(r))

    def test_previously_reduced_reasons_not_upgraded(self):
        for reason,category in [('call','call_unspecified'),('window','window_unspecified'),('held','reason_lost')]:
            r=g.analyze([log(100,verdict(1,reason,reason=='held'))])
            self.assertEqual(r['rows'][0]['category'],category)

    def test_json_journal_and_content_not_retained(self):
        entry={'_SYSTEMD_UNIT':'lamp-voice.service','_BOOT_ID':'a'*32,'_PID':'10','__REALTIME_TIMESTAMP':'100123456',
               'MESSAGE':'lamp-voice second: '+verdict(1),'PRIVATE':'secret words'}
        r=g.analyze([json.dumps(entry)])
        self.assertEqual(r['rows'][0]['at'],'100.123456')
        self.assertEqual(r['rows'][0]['identity_scope'],'boot_pid_route_request')
        self.assertNotIn('secret words',json.dumps(r))

    def test_new_os_pai_voice_lines_and_switch_names(self):
        new=lambda reason:reason.replace('(LAMP_','(PAI_')
        lines=[log(100,heard(1),unit='pai-voice').replace('lamp-voice second:','pai-voice second:'),
               log(101,verdict(1,new(WINDOW)),unit='pai-voice').replace('lamp-voice second:','pai-voice second:')]
        entry={'_SYSTEMD_UNIT':'pai-voice.service','_BOOT_ID':'a'*32,'_PID':'10','__REALTIME_TIMESTAMP':'102000000',
               'MESSAGE':'pai-voice second: '+verdict(2,new(HELD),True)}
        r=g.analyze([*lines,json.dumps(entry)])
        self.assertEqual([(x['request'],x['category']) for x in r['rows']],[(1,'simple_window_20s'),(2,'simple_held')])
        with self.assertRaises(ValueError):g.analyze(['Dec 01 11:00:00.001 lamp pai-voice[10]: pai-voice second: '+heard(1)])

    def test_time_filter_half_open_keeps_selected_verdict_history(self):
        lines=[log(99,heard(1)),log(101,verdict(1)),log(100,heard(2)),log(110,verdict(2)),log(105,heard(3))]
        r=g.analyze(lines,100,105)
        self.assertEqual([x['request'] for x in r['rows']],[2])
        self.assertEqual(r['rows'][0]['last_verdict']['at'],'110')
        self.assertEqual(r['summary']['excluded_rows'],2)

    def test_iso_times_with_zone(self):
        lines=[log('2026-12-01T11:00:01+07:00',heard(1))]
        r=g.analyze(lines,'2026-12-01T04:00:00Z','2026-12-01T04:00:02Z')
        self.assertEqual(len(r['rows']),1)

    def test_nonempty_is_explicit_selection(self):
        lines=[log(100,heard(1,0)),log(101,heard(2,5)),log(102,verdict(3))]
        r=g.analyze(lines,nonempty=True)
        self.assertEqual([x['request'] for x in r['rows']],[2])
        self.assertEqual(r['summary']['excluded_rows'],2)

    def test_malformed_or_missing_identity_fails_closed(self):
        examples=[log('nonsense',heard(1)),log(100,heard(1)).replace('[10]',''),
                  log(100,heard(1),host='boot-bad'),log(100,'request 1 heard nope words'),
                  json.dumps({'_SYSTEMD_UNIT':'lamp-voice.service','_PID':'10','MESSAGE':'lamp-voice second: '+heard(1)}),
                  'Dec 01 11:00:00.001 lamp lamp-voice[10]: lamp-voice second: '+heard(1)]
        for raw in examples:
            with self.subTest(raw=raw),self.assertRaises(ValueError):g.analyze([raw])
        with self.assertRaises(ValueError):g.analyze([],start=2,end=1)

    def test_cli_formats_and_failure_redact_raw_messages(self):
        with tempfile.TemporaryDirectory() as tmp:
            p=Path(tmp)/'journal';p.write_text(log(100,heard(1))+log(101,verdict(1)))
            for fmt in ['table','json']:
                out=io.StringIO()
                with contextlib.redirect_stdout(out):code=g.main(['--journal',str(p),'--format',fmt])
                self.assertEqual(code,0);self.assertIn('window_20s',out.getvalue())
            p.write_text(log(100,'request 1 heard PRIVATE words'))
            out,err=io.StringIO(),io.StringIO()
            with contextlib.redirect_stdout(out),contextlib.redirect_stderr(err):code=g.main(['--journal',str(p)])
            self.assertEqual(code,2);self.assertEqual(out.getvalue(),'');self.assertNotIn('PRIVATE',err.getvalue())

BOOT='a'*32

def attempt(q=1,route='second',boot=BOOT):
    return {'boot':boot,'pid':'10','route':route,'request':q}

def receipt(q=1,at='101',**extra):
    return dict(round='primary_b',case=q,attempts=[attempt(q)],final={'attempt':0,'at':at},audible_result='answered',**extra)

def records(q=1,reason=WINDOW,held=False):
    return [log(100,heard(q),host='boot-'+BOOT),log(101,verdict(q,reason,held),host='boot-'+BOOT)]

class ContractTests(unittest.TestCase):
    def test_journal_only_never_claims_audible_category_or_exports_ids(self):
        r=g.score(records())
        row=r['rows'][0]
        self.assertEqual(row['logged_verdict'],'answered')
        self.assertEqual(row['admission_reason'],'simple_window_20s')
        self.assertEqual(row['category'],'unresolved')
        self.assertEqual(row['failure'],'missing_case_join')
        data=json.dumps(r)
        for secret in [BOOT, '"request":', '"pid":', '"boot":', WINDOW]:self.assertNotIn(secret,data)

    def test_window_and_all_other_simple_categories(self):
        for reason,category,subtype in [(WINDOW,'window_20s','simple_window_20s'),
            (CALL,'simple_call_admission','simple_called'),
            ('the lamp began this turn itself','simple_call_admission','simple_owned'),
            ('begun within 15 s of "Hey Lamp" (LAMP_SIMPLE_CALL)','simple_call_admission','simple_call_carry_15s')]:
            with self.subTest(subtype=subtype):
                row=g.score(records(reason=reason),cases=[receipt()])['rows'][0]
                self.assertEqual(row['category'],category);self.assertEqual(row['subtype'],subtype)

    def test_false_call_needs_all_independent_proof(self):
        for origin,confirmed,want in [('name_detector',True,'misheard_call'),('name_detector',False,'simple_call_admission'),
                                      ('tap',True,'simple_call_admission'),('unknown',True,'simple_call_admission')]:
            row=g.score(records(reason=CALL),cases=[receipt(call_origin=origin,not_directed_call_confirmed=confirmed)])['rows'][0]
            self.assertEqual(row['category'],want)
        row=g.score(records(),cases=[receipt(call_origin='name_detector',not_directed_call_confirmed=True)])['rows'][0]
        self.assertEqual(row['category'],'window_20s')

    def test_other_allowlisted_and_unknown_not_conflated(self):
        for reason,want in [('someone is turned to the lamp','other'),('call','unresolved'),('PRIVATE secret','unresolved')]:
            r=g.score(records(reason=reason),cases=[receipt()])
            self.assertEqual(r['rows'][0]['category'],want)
            self.assertNotIn('PRIVATE secret',json.dumps(r))

    def test_missing_audible_or_final_cannot_qualify(self):
        c=receipt();c['audible_result']='unknown'
        self.assertEqual(g.score(records(),cases=[c])['rows'][0]['failure'],'missing_audible_evidence')
        c=receipt();c['final']=None
        self.assertEqual(g.score(records(),cases=[c])['rows'][0]['failure'],'missing_final_admission')
        c=receipt(at='101.001')
        self.assertEqual(g.score(records(),cases=[c])['rows'][0]['failure'],'nonunique_final_admission')

    def test_silent_hold_and_play_silence_remain_distinct(self):
        c=receipt();c['audible_result']='silent'
        row=g.score(records(reason=HELD,held=True),cases=[c])['rows'][0]
        self.assertEqual((row['logged_verdict'],row['failure']),('held','held_no_answer'))
        self.assertEqual(g.score(records(),cases=[c])['rows'][0]['failure'],'play_without_audible_answer')
        self.assertEqual(g.score(records(reason=HELD,held=True),cases=[receipt()])['rows'][0]['failure'],'held_but_audible')

    def test_earlier_held_attempt_not_used_as_answer_producer(self):
        c=receipt();c['attempts']=[attempt(1),attempt(2)];c['final']={'attempt':1,'at':'103'}
        lines=records(reason=HELD,held=True)+[log(102,heard(2),host='boot-'+BOOT),log(103,verdict(2,CALL),host='boot-'+BOOT)]
        r=g.score(lines,cases=[c])
        self.assertEqual(r['rows'][0]['category'],'simple_call_admission')
        self.assertEqual(r['rows'][0]['attempts'][0]['logged_verdict'],'held')

    def test_mixed_routes_missing_attempt_and_boot_unresolved(self):
        c=receipt();c['attempts']=[attempt(),attempt(2,route='provider')]
        lines=records()+[log(100,heard(2),route='provider',host='boot-'+BOOT)]
        self.assertEqual(g.score(lines,cases=[c])['rows'][0]['failure'],'mixed_routes')
        self.assertEqual(g.score(records(),cases=[c])['rows'][0]['failure'],'missing_attempt')
        c=receipt();c['attempts'][0]['boot']=None
        self.assertEqual(g.score([log(100,heard(1)),log(101,verdict(1))],cases=[c])['rows'][0]['failure'],'missing_boot_identity')

    def test_contradictory_and_superseded_verdicts_unresolved(self):
        lines=records()+[log(102,verdict(1,HELD,True),host='boot-'+BOOT)]
        self.assertEqual(g.score(lines,cases=[receipt()])['rows'][0]['failure'],'contradictory_verdicts')
        lines=records()+[log(102,verdict(1,CALL),host='boot-'+BOOT)]
        self.assertEqual(g.score(lines,cases=[receipt()])['rows'][0]['failure'],'superseded_admission')
        self.assertEqual(g.score(lines,cases=[receipt(at='102')])['rows'][0]['category'],'simple_call_admission')

    def test_boolean_kept_path_has_no_manufactured_reason(self):
        lines=[log(100,heard(1),host='boot-'+BOOT),log(101,'request 1: kept line accepted=true',host='boot-'+BOOT)]
        self.assertEqual(g.score(lines,cases=[receipt()])['rows'][0]['failure'],'nonunique_final_admission')

    def test_repeat_rounds_not_pooled(self):
        a=receipt();b=receipt(q=2);b['round']='repeat_1'
        r=g.score(records()+records(2,CALL),cases=[a,b])
        self.assertEqual(r['summary']['by_round']['primary_b']['categories'],{'window_20s':1})
        self.assertEqual(r['summary']['by_round']['repeat_1']['categories'],{'simple_call_admission':1})
        self.assertTrue(all(x['counterfactual_9214']=='unmeasured' and x['direct_veto_9183'] is False for x in r['rows']))

    def test_duplicate_case_attempt_or_invalid_metadata_fails(self):
        for cases in [[receipt(),receipt()],[],[dict(receipt(),text='PRIVATE')],[dict(receipt(),not_directed_call_confirmed='yes')]]:
            with self.subTest(cases=cases),self.assertRaises(ValueError):g.score(records(),cases=cases)
        with self.assertRaises(ValueError):g.score(records(),cases=[receipt()],nonempty=True)

    def test_case_cli_exports_only_ordinals_codes_and_counts(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);(root/'journal').write_text(''.join(records()));(root/'cases').write_text(json.dumps([receipt()]))
            out=io.StringIO()
            with contextlib.redirect_stdout(out):code=g.main(['--journal',str(root/'journal'),'--cases',str(root/'cases'),'--format','json'])
            self.assertEqual(code,0);r=json.loads(out.getvalue());self.assertEqual(r['rows'][0]['category'],'window_20s')
            self.assertNotIn(BOOT,out.getvalue());self.assertNotIn('"request":',out.getvalue());self.assertNotIn(WINDOW,out.getvalue())

if __name__=='__main__':unittest.main()
