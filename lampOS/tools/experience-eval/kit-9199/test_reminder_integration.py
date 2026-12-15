import io
import json
import subprocess
import tempfile
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import bad_moments
import build_guard
import diagnostics
import evaluation
import journal_counts
import score
import reporting
import voice_continuity as continuity

BOOT='a'*32
STORE='b'*32
BASE=1796000000


def due():
    return f'schedule: reminder due store={STORE} id=1 delivery=1 due_unix_ms={(BASE+10)*1000} found_unix_ms={(BASE+10)*1000} why=new'


def turn(start=32,outcome='said',boot=BOOT):
    began='none' if start is None else str((BASE+start)*1000)
    return f'lamp-voice: reminder turn store={STORE} id=1 delivery=1 attempt=1 started_unix_ms={began} ended_unix_ms={(BASE+34)*1000} outcome={outcome}'


def journal(message,unit='lamp-voice',at=34,boot=BOOT,pid='42'):
    raw=json.dumps({'_SYSTEMD_UNIT':unit+'.service','SYSLOG_IDENTIFIER':'untrusted-name',
                    '_BOOT_ID':boot,'_PID':pid,'__REALTIME_TIMESTAMP':str((BASE+at)*1000000),
                    'MESSAGE':message,'PRIVATE_OTHER_FIELD':'PRIVATE_CANARY'})
    return journal_counts.sanitize(raw)


def events(*lines):
    return evaluation.parse([line for line in lines if line is not None])


def context(end=200):
    return {'start':BASE,'end':BASE+end,'pause_start':BASE+20,'complete':True,
            'expected':{'id':1,'delivery':1,'due_unix_ms':(BASE+10)*1000},
            'continuity':{'boot':BOOT,'pid':'42','start':BASE,'end':BASE+end+2,'complete':True}}


class IntegrationTests(unittest.TestCase):
    def test_json_journal_retains_boot_and_pid_not_raw_metadata(self):
        line=journal(due(),unit='lamp-schedule',at=10,pid='7')
        ts,unit,message=events(line)[0]
        self.assertEqual((ts,str(unit),unit.pid,unit.boot),(BASE+10,'lamp-schedule','7',BOOT))
        self.assertNotIn('PRIVATE_CANARY',line)
        self.assertNotIn('untrusted-name',line)
        self.assertEqual(journal_counts.sanitize(line),line)
        self.assertEqual(message,due())

    def test_envelope_requires_authoritative_service_boot_and_pid(self):
        self.assertIsNone(journal(turn(),unit='lamp-actions'))
        self.assertIsNone(events(journal(turn(),boot='x'*32))[0][1].boot)
        self.assertIsNone(events(journal(turn(),pid='0'))[0][1].pid)
        self.assertNotIn('PRIVATE_CANARY',journal('PRIVATE_CANARY'))

    def test_legacy_capture_does_not_invent_boot(self):
        line=f'{BASE+10}.0 host lamp-schedule[7]: {due()}\n'
        parsed=events(journal_counts.sanitize(line))
        self.assertIsNone(parsed[0][1].boot)
        result=score.score_played(parsed,[],0,reminder_context=context())
        self.assertGreater(result['reminder_timing']['unknown_count'],0)
        self.assertNotIn('reminder',result['measured_bad_moments']['coverage'])

    def test_late_spoken_reminder_reaches_bad_moments_row(self):
        parsed=events(journal(due(),unit='lamp-schedule',at=10,pid='7'),journal(turn(),at=34))
        result=score.score_played(parsed,[],0,reminder_context=context())
        result['measurement']={'duration_s':200,'complete':True}
        row=bad_moments.score(result)['rows']['reminder']
        self.assertEqual((row['known_count'],row['unknown_count']),(1,0))
        self.assertEqual(result['reminder']['after_pause_s'],12)

    def test_lateness_never_starts_before_the_reminder_is_due(self):
        import reminder_timing
        later=due().replace(str((BASE+10)*1000),str((BASE+30)*1000))
        parsed=events(journal(later,unit='lamp-schedule',at=30,pid='7'),journal(turn(),at=34))
        result=reminder_timing.score(parsed,[],0,start=BASE,end=BASE+200,pause_start=BASE+20)
        self.assertEqual(result['occurrences'][0]['after_pause_s'],2)
        self.assertEqual(result['count'],0)

    def test_startup_repeat_deduplicates_through_capture_and_bad_moments(self):
        restarted=due().replace(f'found_unix_ms={(BASE+10)*1000} why=new',
                                f'found_unix_ms={(BASE+15)*1000} why=start')
        parsed=events(journal(due(),unit='lamp-schedule',at=10,pid='7'),
                      journal(restarted,unit='lamp-schedule',at=15,pid='8'),journal(turn()))
        result=score.score_played(parsed,[],0,reminder_context=context())
        self.assertEqual(len(result['reminder_timing']['occurrences']),1)
        result['measurement']={'duration_s':200,'complete':True}
        row=bad_moments.score(result)['rows']['reminder']
        self.assertEqual((row['known_count'],row['unknown_count']),(1,0))

    def test_old_published_grammar_stays_unknown(self):
        old=due().replace('found_unix_ms=','published_unix_ms=').removesuffix(' why=new')
        parsed=events(journal(old,unit='lamp-schedule',at=10,pid='7'),journal(turn()))
        result=score.score_played(parsed,[],0,reminder_context=context())
        self.assertFalse(result['reminder_timing']['complete'])
        self.assertNotIn('reminder',result['measured_bad_moments']['coverage'])

    def test_bounded_missing_reminder_reaches_bad_moments_without_fake_latency(self):
        parsed=events(journal(due(),unit='lamp-schedule',at=10,pid='7'))
        result=score.score_played(parsed,[],0,reminder_context=context())
        self.assertTrue(result['reminder_timing']['occurrences'][0]['missed'])
        self.assertIsNone(result['reminder']['due_to_speech_s'])
        result['measurement']={'duration_s':200,'complete':True}
        self.assertEqual(bad_moments.score(result)['rows']['reminder']['known_count'],1)
        self.assertEqual(result['measured_bad_moments']['events'],[{'kind':'reminder','event_id':0,'missed':True}])

    def test_missing_window_or_restart_remains_unknown(self):
        parsed=events(journal(due(),unit='lamp-schedule',at=10,pid='7'))
        for current in (context(100),{**context(),'continuity':{'complete':False}},
                        {**context(),'continuity':None}):
            result=score.score_played(parsed,[],0,reminder_context=current)
            self.assertGreater(result['reminder_timing']['unknown_count'],0)
            self.assertFalse(result['measured_bad_moments']['events'])

    def test_dedicated_block_scores_same_contract_in_its_own_exposure(self):
        parsed=events(journal(due(),unit='lamp-schedule',at=10,pid='7'),journal(turn(),at=34))
        block={'kind':'reminder_association','t0':BASE,'t1':BASE+200,'complete':True,
               'plays':[],'pause_start_mac_s':BASE+20,'timer':context()['expected']}
        row=diagnostics.score_blocks([block],parsed,0,.001,True,context()['continuity'])[0]
        self.assertEqual((row['count'],row['unknown_count'],row['exposure_s']),(1,0,200))

    def test_invalid_timing_marker_prevents_false_missing_inference(self):
        parsed=events(journal(due(),unit='lamp-schedule',at=10,pid='7'),journal(turn()+' text=PRIVATE_CANARY'))
        self.assertTrue(parsed)
        result=score.score_played(parsed,[],0,reminder_context=context())
        self.assertGreater(result['reminder_timing']['unknown_count'],0)
        self.assertFalse(result['reminder_timing']['occurrences'][0]['missed'])
        self.assertNotIn('PRIVATE_CANARY',json.dumps(result))

    def test_metadata_and_multiline_evidence_cannot_vanish_into_a_false_miss(self):
        for extra in (journal('PRIVATE_CANARY',pid='43'),journal('PRIVATE_CANARY',boot='c'*32),
                      journal('PRIVATE_CANARY',pid='0'),journal(turn()+'\nPRIVATE_CANARY')):
            parsed=events(journal(due(),unit='lamp-schedule',at=10,pid='7'),extra)
            result=score.score_played(parsed,[],0,reminder_context=context())
            self.assertFalse(result['reminder_timing']['occurrences'][0]['missed'])
            self.assertGreater(result['reminder_timing']['unknown_count'],0)
            self.assertNotIn('PRIVATE_CANARY',json.dumps(result))

    def test_unusable_timestamp_is_a_retained_capture_integrity_marker(self):
        raw=json.dumps({'_SYSTEMD_UNIT':'lamp-voice.service','_BOOT_ID':BOOT,'_PID':'42',
                        '__REALTIME_TIMESTAMP':'bad','MESSAGE':turn()})
        self.assertEqual(journal_counts.sanitize(raw),journal_counts.INVALID_METADATA)
        self.assertEqual(journal_counts.sanitize(journal_counts.INVALID_METADATA),journal_counts.INVALID_METADATA)

    def test_rescore_integrity_marker_keeps_saved_missing_reminder_unknown(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory)/'synthetic'
            base.with_suffix('.journal').write_text(journal(due(),unit='lamp-schedule',at=10,pid='7')+
                                                   journal_counts.INVALID_METADATA)
            base.with_suffix('.json').write_text(json.dumps({'plays':[],'clock_offset_s':0,
                                                             'reminder_context':context()}))
            result=reporting.rescore(base)
        self.assertGreater(result['reminder_timing']['unknown_count'],0)
        self.assertFalse(result['reminder_timing']['occurrences'][0]['missed'])

    def test_measured_miss_requires_literal_true_and_no_fabricated_latency(self):
        for value in (False,None,0,1,'yes'):
            with self.assertRaises(ValueError):
                bad_moments.score({'measured_bad_moments':{'coverage':['reminder'],
                    'events':[{'kind':'reminder','event_id':0,'missed':value}]}})
        with self.assertRaises(ValueError):
            bad_moments.score({'measured_bad_moments':{'coverage':['reminder'],
                'events':[{'kind':'reminder','event_id':0,'missed':True,'after_pause_s':0}]}})

    def test_definite_lateness_survives_unknown_overlap_as_a_lower_bound(self):
        parsed=events(journal(due(),unit='lamp-schedule',at=10,pid='7'),journal(turn(),at=34))
        plays=[{'scene':'D','i':0,'t0':BASE+34,'t1':BASE+35,'expect':'hold'}]
        result=score.score_played(parsed,plays,0,reminder_context=context())
        result['measurement']={'duration_s':200,'complete':True}
        self.assertIsNone(result['reminder']['over_a_line'])
        row=bad_moments.score(result)['rows']['reminder']
        self.assertEqual(row['known_count'],1)
        self.assertGreater(row['unknown_count'],0)


class ContinuityTests(unittest.TestCase):
    def point(self,at=0,**changed):
        return {'boot':BOOT,'pid':'42','started_us':100,'at':BASE+at,'timing_capable':True,**changed}

    def test_span_requires_same_boot_process_start_and_capability(self):
        self.assertTrue(continuity.span(self.point(),self.point(200),complete=True)['complete'])
        for changed in ({'boot':'c'*32},{'pid':'43'},{'started_us':101},{'timing_capable':False}):
            self.assertFalse(continuity.span(self.point(),self.point(200,**changed),complete=True)['complete'])
        self.assertFalse(continuity.span(None,self.point(200),complete=True)['complete'])
        self.assertFalse(continuity.span(self.point(),self.point(200),complete=False)['complete'])

    def raw(self):
        return {'boot':BOOT,'pid':'42','started_us':'100','at':BASE,'active':True,
                'installed':{'sequence':17100,'commit':'d'*40},'source':'installed',
                'sha256':'e'*64,'installed_sha256':'e'*64}

    def test_mocked_capture_checks_installed_voice_hash_and_git_capability(self):
        with patch.object(continuity.subprocess,'run',return_value=SimpleNamespace(stdout=json.dumps(self.raw()))) as run, \
             patch.object(continuity,'supports',return_value=True) as supports:
            point=continuity.capture()
        self.assertTrue(point['timing_capable'])
        supports.assert_called_once_with('d'*40)
        self.assertEqual(run.call_args.args[0][-1],'sudo -n python3 -')
        compile(continuity.PROBE,'voice-continuity-probe','exec')

    def test_mismatched_hash_or_older_build_cannot_prove_a_miss(self):
        for raw,supported in (({**self.raw(),'sha256':'f'*64},True),(self.raw(),False)):
            with patch.object(continuity.subprocess,'run',return_value=SimpleNamespace(stdout=json.dumps(raw))), \
                 patch.object(continuity,'supports',return_value=supported):
                self.assertFalse(continuity.capture()['timing_capable'])

    def test_probe_failure_is_unknown_without_leaking_remote_errors(self):
        with patch.object(continuity.subprocess,'run',side_effect=subprocess.CalledProcessError(1,[],stderr='PRIVATE_CANARY')):
            self.assertIsNone(continuity.capture())


if __name__=='__main__':unittest.main()
