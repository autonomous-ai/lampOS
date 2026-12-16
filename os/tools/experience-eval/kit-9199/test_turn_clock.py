import json
import unittest

import evaluation as ev
import journal_counts
import turn_clock as tc

BOOT='12345678-1234-1234-1234-123456789abc'
VOICE=ev.Unit('lamp-voice','10',BOOT.replace('-',''))
POLICY=ev.Unit('lamp-policy','20',BOOT.replace('-',''))


def voice(**changes):
    v={'boot':BOOT,'pid':10,'turn':1,'attempt':1,'loop':'on','ask':7,
       'final_ns':1000000,'ask_ns':2000000,'grant_ns':7000000,'request_ns':9000000,
       'first_write_ns':1000000000,'outcome':'answered'}
    v.update(changes)
    return 'turn-clock v=1 '+' '.join(f'{k}={v[k]}' for k in tc.VOICE_KEYS)


def policy(**changes):
    p={'boot':BOOT,'pid':20,'ask':7,'turn':1,'recv_ns':3000000,'sent_ns':6000000,
       'verdict':'grant','by':'rule'};p.update(changes)
    return 'grant-clock v=1 '+' '.join(f'{k}={p[k]}' for k in tc.POLICY_KEYS)


def events(v=None,p=None):
    return [(100,VOICE,"lamp-voice second: request 1: memory scope the room's: counts only"),
            (101,VOICE,'lamp-voice second: request 1 heard 4 words'),
            (102,VOICE,voice() if v is None else v),
            *([] if p is False else [(102,POLICY,policy() if p is None else p)])]


def scored():
    return {'lines':[{'scene':'A','i':0,'role':'line','request_epoch':0,'request_id':1}]}


class ClockTests(unittest.TestCase):
    def test_join_and_monotonic_durations_ignore_wall_clock(self):
        e=events();e[-1]=(1,POLICY,e[-1][2])
        r=tc.score(e,scored(),'on');row=r['turns'][0]
        self.assertEqual(row['final_to_request_ms'],8)
        self.assertEqual(row['ask_to_grant_ms'],5)
        self.assertEqual(row['policy_service_ms'],3)
        self.assertTrue(r['complete'])

    def test_r0_na_is_not_a_measured_zero_and_policy_line_is_a_leak(self):
        v=voice(loop='off',ask='na',ask_ns='na',grant_ns='na')
        r=tc.score(events(v,p=False),scored(),'off')
        self.assertIsNone(r['turns'][0]['ask_to_grant_ms'])
        self.assertEqual(r['turns'][0]['ask_to_grant_status'],'not_applicable')
        self.assertTrue(r['complete'])
        self.assertEqual(tc.score(events(v),scored(),'off')['arm_leaks'],1)

    def test_none_is_missing_not_na_or_zero(self):
        v=voice(ask='none',ask_ns='none',grant_ns='none',request_ns='none',first_write_ns='none',outcome='failed')
        r=tc.score(events(v,p=False),scored(),'on')
        self.assertIsNone(r['turns'][0]['final_to_request_ms'])
        self.assertIsNone(r['turns'][0]['ask_to_grant_ms'])
        self.assertFalse(r['complete'])

    def test_duplicate_identical_records_count_once_conflicts_stay_unknown(self):
        e=events();e.append(e[-1]);e.append(e[-2])
        self.assertEqual(tc.score(e,scored(),'on')['policy_records'],1)
        e.append((103,VOICE,voice(request_ns=10000000)))
        r=tc.score(e,scored(),'on')
        self.assertEqual(r['conflicting_records'],1)
        self.assertIsNone(r['turns'][0]['final_to_request_ms'])

    def test_wrong_boot_pid_and_missing_journal_metadata_are_rejected(self):
        for unit in (ev.Unit('lamp-voice','11',VOICE.boot),ev.Unit('lamp-voice','10','b'*32),ev.Unit('lamp-voice')):
            self.assertEqual(tc.canonical(unit,voice()),'turn-clock invalid')

    def test_old_bytes_diagnostics_never_create_timing(self):
        e=events(v='lamp-voice second: chat request 69323 bytes, 5 messages, 57 tools; its answer began in 500 ms',p=False)
        r=tc.score(e,scored(),'on')
        self.assertEqual(r['voice_records'],0)
        self.assertEqual(r['turns'][0]['status'],'not_measured')

    def test_invalid_versions_values_times_and_content_are_redacted(self):
        for message in (voice().replace('v=1','v=2'),voice(attempt=0),voice(pid=0),voice(request_ns=1),
                        voice(final_ns=2**64),voice(loop='on',ask='na'),voice(outcome='PRIVATE_CANARY'),
                        voice()+' PRIVATE_CANARY'):
            self.assertEqual(tc.canonical(VOICE,message),'turn-clock invalid')
        self.assertEqual(tc.canonical(POLICY,policy(sent_ns=1)),'grant-clock invalid')

    def test_policy_join_rejects_wrong_ask_turn_or_order(self):
        for p in (policy(ask=8),policy(turn=2),policy(recv_ns=0),policy(verdict='hold')):
            r=tc.score(events(p=p),scored(),'on')
            self.assertIsNone(r['turns'][0]['ask_to_grant_ms'])
            self.assertEqual(r['turns'][0]['final_to_request_ms'],8)

    def test_policy_ask_join_allows_explicit_unknown_turn_only_with_unique_ask(self):
        self.assertEqual(tc.score(events(p=policy(turn='none')),scored(),'on')['turns'][0]['ask_to_grant_ms'],5)

    def test_epoch_reuse_and_ask_collisions_do_not_join_by_adjacency(self):
        e=events();other=ev.Unit('lamp-voice','11',VOICE.boot)
        e.append((103,other,voice(pid=11,turn=2)))
        self.assertIsNone(tc.score(e,scored(),'on')['turns'][0]['ask_to_grant_ms'])
        e=events();other=ev.Unit('lamp-voice','10','a'*32)
        e.append((104,other,'lamp-voice second: request 1 heard 3 words'))
        self.assertEqual(tc.score(e,scored(),'on')['turns'][0]['status'],'not_measured')

    def test_journal_sanitizer_keeps_only_valid_clock_grammar_and_metadata(self):
        item={'_SYSTEMD_UNIT':'lamp-voice.service','_BOOT_ID':VOICE.boot,'_PID':'10',
              '__REALTIME_TIMESTAMP':'1796090000000000','MESSAGE':voice()}
        fixed=journal_counts.sanitize(json.dumps(item))
        self.assertIn('turn-clock v=1',fixed)
        parsed=ev.parse([fixed])[0]
        self.assertEqual(parsed[1].boot,VOICE.boot)
        item['MESSAGE']=voice(outcome='PRIVATE_CANARY')
        fixed=journal_counts.sanitize(json.dumps(item))
        self.assertIn('turn-clock invalid',fixed)
        self.assertNotIn('PRIVATE_CANARY',fixed)

    def test_missing_retry_predecessors_and_interior_gaps_are_unknown(self):
        for attempts,gaps in (([2],1),([1,3],1),([tc.U64],tc.U64-1)):
            e=events(v=voice(attempt=attempts[0]))
            e += [(103,VOICE,voice(attempt=n)) for n in attempts[1:]]
            r=tc.score(e,scored(),'on')
            self.assertFalse(r['complete'])
            self.assertFalse(r['capture_integrity'])
            self.assertEqual(r['missing_attempts'],gaps)
            self.assertEqual(len(r['turns']),len(attempts))

    def test_uncertain_earlier_owner_does_not_shift_cross_arm_pairs(self):
        import architecture_report as ar
        from test_architecture_report import block
        plays=[{'scene':'A','i':0,'role':'line','scored':True,'t0':90,'t1':110}]
        blocks=[]
        for arm in ('baseline','new'):
            rows=[]
            for q,ts,ms in ((1,100,100),(2,104,10)):
                if not (arm=='new' and q==1):
                    rows.append((ts,VOICE,f"lamp-voice second: request {q}: memory scope the room's: counts only"))
                rows.append((ts+.1,VOICE,f'lamp-voice second: request {q} heard 3 words'))
                for attempt in ([1,2] if q==2 else [1]):
                    opts=dict(turn=q,attempt=attempt,ask=6+q,request_ns=1000000+ms*1000000)
                    rows.append((ts+.2,VOICE,voice(**opts)))
                rows.append((ts+.2,POLICY,policy(turn=q,ask=6+q)))
            b=block(arm)
            b['evaluation']['local_timing']=tc.score(rows,ev.score_played_core(rows,plays,0),'on',plays)
            blocks.append(b)
        timing=blocks[1]['evaluation']['local_timing']
        self.assertFalse(timing['complete'])
        self.assertEqual(timing['ownership_unknown'],1)
        self.assertEqual(len(timing['turns']),2)
        self.assertTrue(all(not t['pairing_reliable'] for t in timing['turns']))
        report=ar.compare({'status':'complete','blocks':blocks})
        delta=report['deltas']['final_to_request_p50_ms']
        self.assertIsNone(delta['value'])
        self.assertEqual(delta['matched_turn_pairs'],0)
        self.assertGreater(report['arms']['new']['metrics']['final_to_request_p50_ms']['n_unknown'],0)

    def test_same_missing_retry_on_both_arms_remains_unresolved(self):
        import architecture_report as ar
        from test_architecture_report import block
        blocks=[block(a) for a in ('baseline','new')]
        for b in blocks:
            b['evaluation']['local_timing']=tc.score(events(voice(attempt=2)),scored(),'on')
        r=ar.compare({'status':'complete','blocks':blocks})
        self.assertEqual(r['deltas']['final_to_request_p50_ms']['unresolved_coverage_obligations'],2)
        self.assertEqual(r['arms']['new']['metrics']['final_to_request_p50_ms']['n_unknown'],1)

    def test_two_requests_owned_by_one_play_remain_two_distinct_turns(self):
        e=events()+[(103,VOICE,"lamp-voice second: request 2: memory scope the room's: counts only"),
            (104,VOICE,'lamp-voice second: request 2 heard 3 words'),
            (105,VOICE,voice(turn=2,ask=8)),(105,POLICY,policy(turn=2,ask=8))]
        plays=[{'scene':'A','i':0,'role':'line','scored':True,'t0':90,'t1':110,'utterance_id':'utterance-0'}]
        s=ev.score_played_core(e,plays,0)
        r=tc.score(e,s,'on',plays)
        self.assertEqual(len(r['turns']),2)
        self.assertEqual([t['turn_index'] for t in r['turns']],[0,1])
        self.assertTrue(all(t['ask_to_grant_ms']==5 for t in r['turns']))


if __name__=='__main__':unittest.main()
