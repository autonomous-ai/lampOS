import base64
import contextlib
import copy
import io
import importlib.util
import json
from pathlib import Path
import tempfile
import time
import unittest

from contracts import Decoder, Stop, gate_metadata, line_metadata
from exporter import export_block, normalized_lines
from player import Controller, HERE, ORDER, OwnedChildren, Track, live, plan
from standins import ClipStandin, RealClock, RecorderStandin, VirtualClock

CASES = json.loads((HERE/'cases.json').read_text())


def setup(rows=None, case='repeat', startup=0, deadline=1_000_000_000, clock=None, cancelled=lambda:False, session='service-1'):
    rows = rows or [next(r for r in plan() if r['kind']=='F')]
    clock = clock or VirtualClock()
    durations = {r['call_clip']: 3_000_000 for r in rows}
    durations.update({r['room_clip']: 3_000_000 if r['kind']=='F' else 12_000_000 for r in rows})
    source = RecorderStandin(clock,session=session, options=CASES[case])
    sink = ClipStandin(source,durations,startup)
    control = Controller(clock,source,sink,durations,deadline,cancelled)
    return rows,clock,source,sink,control


def export(run, out):
    rows, clock, source, sink, control = run
    return export_block(out,rows,control.ledger,source.events,source.confirmations,source.gates,
                        {source.publisher['voice/turn']:[source.boot,source.session]},source.inventory)


class AdapterTests(unittest.TestCase):
    def test_full_card_same_halves_actual_control_path(self):
        planned = plan()
        all_ledger=[]
        clock = VirtualClock()
        for block in ORDER:
            rows = [r for r in planned if r['block']==block]
            run = setup(rows,clock=clock,deadline=20_000_000_000,session='service-'+block)
            run[-1].block(rows)
            with tempfile.TemporaryDirectory(dir=HERE) as tmp:
                report=export(run,Path(tmp)/'export')
                self.assertEqual(report['counts'][block[0]+':F'][:2],[24,24])
                self.assertEqual(report['counts'][block[0]+':O'][:2],[9,9])
                self.assertEqual(report['counts'][block[0]+':S'][:2],[9,9])
            all_ledger += run[-1].ledger
        self.assertEqual(len(all_ledger),168)
        self.assertTrue(all(a['gap_error_us']==0 for a in all_ledger))

    def test_first_repeat_slow_dependency(self):
        measurements=[]
        for case in ('first','repeat','slow_dependency'):
            rows=[next(r for r in plan() if r['kind']=='F' and r['gap']==str(g)) for g in (2,6,12,18)]
            run=setup(rows,case=case,startup=20_000,deadline=2_000_000_000)
            began=time.perf_counter_ns()
            run[-1].block(rows)
            cpu_ms=(time.perf_counter_ns()-began)/1e6
            ledger=run[-1].ledger
            self.assertEqual(len(ledger),4)
            self.assertTrue(all(0 <= a['gap_error_us'] <=100_000 for a in ledger))
            if case=='first':
                self.assertGreaterEqual(ledger[0]['call_start_us'],7_100_000)
            measurements.append(dict(case=case,clock='virtual_us',control_wall_ms=round(cpu_ms,3),
                                     gap_errors_us=[a['gap_error_us'] for a in ledger],
                                     boundaries='committed final fixture playout end to observed inert clip start',
                                     call_starts_us=[a['call_start_us'] for a in ledger]))
        (HERE/'synthetic-timing.json').write_text(json.dumps(measurements,indent=2)+'\n')

    def test_unanswered_once_tail_retry(self):
        run=setup(case='unanswered_once')
        run[-1].block(run[0])
        self.assertEqual([a['status'] for a in run[-1].ledger],['unanswered','complete'])
        self.assertEqual([p['name'] for p in run[3].plays], [run[0][0]['call_clip']]*2+[run[0][0]['room_clip']])
        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
            self.assertEqual(export(run,Path(tmp)/'out')['unanswered'],1)

    def test_retries_are_after_all_original_trials(self):
        candidates=[r for r in plan() if r['block']=='P1' and r['kind']=='F']
        rows=[candidates[0],next(r for r in candidates if r['voice']!=candidates[0]['voice'])]
        run=setup(rows,case='unanswered_once');run[-1].block(rows)
        self.assertEqual([(a['trial'],a['attempt']) for a in run[-1].ledger],
                         [(rows[0]['trial_key'],1),(rows[1]['trial_key'],1),(rows[0]['trial_key'],2),(rows[1]['trial_key'],2)])
        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
            self.assertEqual(export(run,Path(tmp)/'out')['counts']['P:F'][:2],[2,2])

    def test_later_chain_is_scored_inside_own_block(self):
        rows=[next(r for r in plan() if r['block']=='P1' and r['kind']=='O')]
        run=setup(rows)
        original=run[2].observed_clip
        def observed(name,start,end,n):
            original(name,start,end,n)
            if name.startswith('O_'):
                original('F_synthetic_chain.wav',end+5_000_000,end+8_000_000,1)
        run[2].observed_clip=observed
        run[-1].block(rows)
        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
            report=export(run,Path(tmp)/'out')
            self.assertEqual(report['counts']['P:O'][:2],[1,2])

    def test_registered_quiet_keeps_a_chain_starting_after_twenty_seconds(self):
        rows=[next(r for r in plan() if r['block']=='P1' and r['kind']=='O')]
        run=setup(rows)
        original=run[2].observed_clip
        late=[]
        def observed(name,start,end,n):
            original(name,start,end,n)
            if name.startswith('O_'):
                original('F_synthetic_late_chain.wav',end+22_000_000,end+25_000_000,1)
                late.append(end+25_600_000)
        run[2].observed_clip=observed
        run[-1].block(rows)
        self.assertEqual(Controller.QUIET,25_000_000)
        self.assertGreaterEqual(run[-1].ledger[0]['end_us'],late[0]+25_000_000)
        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
            self.assertEqual(export(run,Path(tmp)/'out')['counts']['P:O'][:2],[1,2])

    def test_file_export_rejects_terminal_before_final_playout(self):
        from offline import export_bundle
        for request in (1,2):
            with self.subTest(request=request), tempfile.TemporaryDirectory(dir=HERE) as tmp:
                run=setup();run[-1].block(run[0])
                rows,clock,source,sink,control=run
                folder=Path(tmp)/'bundle';folder.mkdir()
                metadata=dict(synthetic=True,planned_rows=rows,attempts=control.ledger,
                              confirmations=source.confirmations,gates=source.gates,
                              bindings={source.publisher['voice/turn']:[source.boot,source.session]},
                              inventory=source.inventory,clips=sink.plays)
                (folder/'metadata.json').write_text(json.dumps(metadata))
                final=max(e.payload['end_us'] for e in source.events
                          if e.topic=='voice/playout' and e.payload['request']==request)
                for topic,raws in source.raw.items():
                    changed=[];first=True
                    for raw in raws:
                        record=json.loads(raw)
                        if topic=='voice/timing' and 'payload_b64' in record:
                            payload=json.loads(base64.b64decode(record['payload_b64']))
                            if payload['request']==request and payload['event']=='finished':
                                if first:payload['stamp']['at_us']=final-1;first=False
                                else:payload['event']='state'
                                record['payload_b64']=base64.b64encode(json.dumps(payload).encode()).decode()
                        changed.append(json.dumps(record))
                    (folder/(topic.replace('/','_')+'.jsonl')).write_text('\n'.join(changed)+'\n')
                out=Path(tmp)/'score'
                with self.assertRaisesRegex(Stop,'finished before committed'):
                    export_bundle(folder,out)
                self.assertFalse(out.exists(),'refuse before writing any score')

    def test_file_export_requires_full_quiet_after_room_and_late_reply(self):
        from offline import export_bundle
        for case in ('short_room_drain', 'short_late_reply_drain', 'exact_late_reply_drain', 'missing_coverage'):
            with self.subTest(case=case), tempfile.TemporaryDirectory(dir=HERE) as tmp:
                rows=[next(r for r in plan() if r['block']=='P1' and r['kind']=='O')]
                run=setup(rows)
                if case=='short_room_drain':
                    run[-1].QUIET=1_000_000
                else:
                    original=run[2].observed_clip
                    def observed(name,start,end,n):
                        original(name,start,end,n)
                        if name.startswith('O_'):
                            original('F_synthetic_late_chain.wav',end+22_000_000,end+25_000_000,1)
                    run[2].observed_clip=observed
                run[-1].block(rows)
                rows,clock,source,sink,control=run
                attempt=control.ledger[0]
                last=max(e.payload['end_us'] for e in source.events if e.topic=='voice/playout')
                if case!='short_room_drain':
                    attempt['end_us']=max(attempt['room_end_us'],last)+25_000_000
                    if case=='short_late_reply_drain':
                        attempt['end_us']-=1
                folder=Path(tmp)/'bundle';folder.mkdir()
                metadata=dict(synthetic=True,planned_rows=rows,attempts=control.ledger,
                              confirmations=source.confirmations,gates=source.gates,
                              bindings={source.publisher['voice/turn']:[source.boot,source.session]},
                              inventory=source.inventory,clips=sink.plays)
                (folder/'metadata.json').write_text(json.dumps(metadata))
                for topic,raws in source.raw.items():
                    kept=[]
                    for raw in raws:
                        record=json.loads(raw)
                        if case=='missing_coverage' and topic=='voice/timing' and 'payload_b64' in record:
                            payload=json.loads(base64.b64decode(record['payload_b64']))
                            if payload['stamp']['at_us']>=attempt['end_us']-1_000_000:
                                continue
                        kept.append(raw)
                    (folder/(topic.replace('/','_')+'.jsonl')).write_text('\n'.join(kept)+'\n')
                out=Path(tmp)/'score'
                if case=='exact_late_reply_drain':
                    self.assertEqual(export_bundle(folder,out)['counts']['P:O'][:2],[1,2])
                else:
                    reason='timing coverage' if case=='missing_coverage' else 'quiet drain'
                    with self.assertRaisesRegex(Stop,reason):
                        export_bundle(folder,out)
                    self.assertFalse(out.exists(),'refuse before writing any score')

    def test_cleanup_attempts_both_and_preserves_primary_failure(self):
        for failed_trial in (False,True):
            with self.subTest(failed_trial=failed_trial):
                run=setup(case='missing_playout' if failed_trial else 'repeat')
                def sink_cleanup():
                    run[3].cancelled=True
                    raise RuntimeError('sink cleanup failed')
                def source_cleanup():
                    run[2].closed=True
                    raise ValueError('source cleanup failed')
                run[3].cancel_owned=sink_cleanup
                run[2].close_owned=source_cleanup
                with self.assertRaises(Stop if failed_trial else RuntimeError):
                    run[-1].block(run[0])
                self.assertTrue(run[2].closed and run[3].cancelled)

    def test_unanswered_twice_no_third_attempt(self):
        run=setup(case='unanswered_twice')
        run[-1].block(run[0])
        self.assertEqual(len(run[3].plays),2)
        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
            self.assertEqual(export(run,Path(tmp)/'out')['counts'],{})

    def test_missing_evidence_stops_and_cleans_own(self):
        for case in ('missing_playout','missing_finish','missing_events','missing_follower'):
            with self.subTest(case=case):
                run=setup(case=case)
                with self.assertRaises(Stop): run[-1].block(run[0])
                self.assertTrue(run[2].closed and run[3].cancelled)
                self.assertLessEqual(len(run[3].plays),1)

    def test_deadline_never_starts_trial_without_budget(self):
        run=setup(deadline=100_000_000)
        with self.assertRaisesRegex(Stop,'budget'): run[-1].block(run[0])
        self.assertEqual(run[3].plays,[])

    def test_cold_readiness_consumes_budget(self):
        run=setup(case='first',deadline=195_000_000)
        with self.assertRaisesRegex(Stop,'budget'): run[-1].block(run[0])
        self.assertEqual(run[3].plays,[])

    def test_cancel_during_call(self):
        clock=VirtualClock()
        run=setup(clock=clock,cancelled=lambda:clock.now()>=2_000_000)
        with self.assertRaisesRegex(Stop,'cancelled'): run[-1].block(run[0])
        self.assertEqual(run[-1].ledger[0]['status'],'interrupted')
        self.assertTrue(run[2].closed and run[3].cancelled)

    def test_deadline_during_dependency(self):
        run=setup(case='slow_dependency')
        # Change deadline after admission to test absolute enforcement, independent of estimates.
        original=run[3].begin
        def begin(name,now):
            run[-1].deadline=now+4_000_000
            return original(name,now)
        run[3].begin=begin
        with self.assertRaisesRegex(Stop,'deadline'): run[-1].block(run[0])
        self.assertEqual(len(run[3].plays),1)

    def test_late_clip_edge_refused(self):
        run=setup(startup=150_000)
        with self.assertRaisesRegex(Stop,'observed gap'): run[-1].block(run[0])

    def test_chain_bound(self):
        run=setup()
        original=run[2].observed_clip
        def observed(name,start,end,n):
            original(name,start,end,n)
            if not name.startswith('call_'):
                run[2].timing(end+1_000_000,999,'thinking')
        run[2].observed_clip=observed
        with self.assertRaisesRegex(Stop,'chain did not drain'): run[-1].block(run[0])

    def test_orphan_and_no_cut_f_denominator(self):
        for case,good,no_cut,orphan in [('orphan',0,0,1),('no_cut',0,1,0)]:
            run=setup(case=case)
            run[-1].block(run[0])
            with tempfile.TemporaryDirectory(dir=HERE) as tmp:
                report=export(run,Path(tmp)/'out')
                self.assertEqual(report['counts']['P:F'][:2],[good,1])
                self.assertEqual(len(report['no_cut_F']),no_cut)
                self.assertEqual(report['orphan'],orphan)

    def test_f_credit_requires_verdict_and_speech_but_os_costs_orphans(self):
        for kind in ('F','O','S'):
            for outcome in ('answered','silent','orphan'):
                for printed in (True,False):
                    with self.subTest(kind=kind,outcome=outcome,printed=printed):
                        rows=[next(r for r in plan() if r['block']=='P1' and r['kind']==kind)]
                        run=setup(rows,case='orphan' if outcome=='orphan' else 'repeat')
                        source=run[2]
                        if not printed:
                            source.options=dict(source.options,gate='caller: no print of its own')
                        original=source.observed_clip
                        # Give O/S the same reply as F to isolate scoring kind.
                        def observed(name,start,end,n):
                            original(name if name.startswith('call_') else 'F_control.wav',start,end,n)
                        source.observed_clip=observed
                        run[-1].block(rows)
                        if outcome=='silent':
                            # An answered verdict with zero-level playout does
                            # not prove speech, even with a speaking state.
                            for event in source.events:
                                if event.topic=='voice/playout' and event.payload['request']==2:
                                    event.payload['level']=0
                        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
                            report=export(run,Path(tmp)/'out')
                            good=int(outcome=='answered') if kind=='F' else int(outcome=='silent')
                            self.assertEqual(report['counts']['P:'+kind],
                                             [good,1,0 if printed else good,0 if printed else 1])
                            self.assertEqual(report['orphan'],int(outcome=='orphan'))
                            self.assertEqual(report['no_cut_F'],[])

    def test_frozen_scorer_refuses_unknown_codes_before_any_verdict(self):
        scorer_path=HERE.parent/'inputs/reference/quiet/bars9012.py'
        spec=importlib.util.spec_from_file_location('frozen_scorer_test',scorer_path)
        scorer=importlib.util.module_from_spec(spec)
        spec.loader.exec_module(scorer)
        cases=[('O',x) for x in ('Answered','ORPHAN','answered ','spoke','')]
        cases += [(x,'held') for x in ('o','OTHER','F ','')]
        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
            trials,lines=Path(tmp)/'trials.tsv',Path(tmp)/'lines.tsv'
            for kind,outcome in cases:
                with self.subTest(kind=kind,outcome=outcome):
                    trials.write_text('build\ttrial\tkind\tcall_start\tsaid_end\troom_start\troom_end\n'
                                      f'P\t1\t{kind}\t0\t1\t3\t15\n'
                                      'P\t2\tF\t30\t31\t33\t36\n')
                    lines.write_text('build\tt\toutcome\tprinted\tcosine\n'
                                     f'P\t4\t{outcome}\ty\t0.2\n'
                                     'P\t34\tanswered\ty\t0.9\n')
                    out,err=io.StringIO(),io.StringIO()
                    with contextlib.redirect_stdout(out),contextlib.redirect_stderr(err):
                        rc=scorer.main([str(trials),str(lines)])
                    self.assertEqual(rc,2)
                    self.assertEqual(out.getvalue(),'')
                    self.assertIn('refused',err.getvalue())

    def test_export_refuses_unknown_kind_even_when_receipt_matches(self):
        run=setup();run[-1].block(run[0])
        run[0][0]['kind']='OTHER'
        run[-1].ledger[0]['kind']='OTHER'
        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
            with self.assertRaisesRegex(Stop,'unknown trial kind'):
                export(run,Path(tmp)/'out')
            self.assertFalse((Path(tmp)/'out').exists())

    def test_missing_print_or_cut_is_unknown(self):
        for field in ('gates','confirmations','inventory'):
            run=setup(); run[-1].block(run[0]); getattr(run[2],field).pop()
            with tempfile.TemporaryDirectory(dir=HERE) as tmp:
                with self.assertRaises(Stop): export(run,Path(tmp)/'out')
                self.assertFalse((Path(tmp)/'out').exists())

    def test_g_no_prints_fatal_but_unprinted_individual_counts(self):
        rows=[next(r for r in plan() if r['block']=='G1' and r['kind']=='F')]
        run=setup(rows,case='printer_failure')
        with self.assertRaisesRegex(Stop,'fatal G'):run[-1].block(rows)
        self.assertTrue(run[3].cancelled)
        run=setup(rows);run[-1].block(rows)
        run[2].gates[-1]['message']=run[2].gates[-1]['message'].replace('caller cosine 0.95 against the bar 0.30','caller: no prints on this lamp')
        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
            with self.assertRaisesRegex(Stop,'fatal G'):export(run,Path(tmp)/'out')
        run=setup(rows);run[2].options={'gate':'caller: no print of its own'};run[-1].block(rows)
        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
            self.assertEqual(export(run,Path(tmp)/'out')['counts']['G:F'],[1,1,1,1])

    def test_reused_request_ids_across_service_restarts_do_not_join(self):
        runs=[]
        for session in ('start-1','start-2'):
            run=setup(session=session);run[-1].block(run[0]);runs.append(run)
        # Publishers may use a new token; request 1 must retain TWO service identities.
        lines=[]
        for run in runs:
            source=run[2]
            lines += normalized_lines(source.events,source.confirmations,source.gates,
                {source.publisher['voice/turn']:[source.boot,source.session]},source.inventory)
        self.assertEqual(len({(x['clock_id'],x['session_id'],x['request']) for x in lines}),4)
        track=Track()
        track.accept(runs[0][2].events[0])
        with self.assertRaisesRegex(Stop,'restarted'):track.accept(runs[1][2].events[0])

    def test_wrong_verdict_binding_refuses(self):
        run=setup();run[-1].block(run[0]);s=run[2]
        with self.assertRaises(Stop):
            normalized_lines(s.events,s.confirmations,s.gates,{s.publisher['voice/turn']:['wrong','service']},s.inventory)

    def test_raw_recorder_missing_sequence_refuses(self):
        run=setup();run[-1].block(run[0]);raw=run[2].raw['voice/timing']
        decoder=Decoder('voice/timing');decoder.feed(raw[0]);decoder.feed(raw[1])
        with self.assertRaisesRegex(Stop,'missing event'):decoder.feed(raw[3])

    def test_no_text_schema_or_payload_leak(self):
        with self.assertRaises(Stop):line_metadata('private speech words')
        with self.assertRaises(Stop):gate_metadata('private speech words')
        run=setup();run[-1].block(run[0]);raw=json.loads(run[2].raw['voice/timing'][1])
        payload=json.loads(base64.b64decode(raw['payload_b64']));payload['text']='CANARY_PRIVATE_WORDS'
        raw['payload_b64']=base64.b64encode(json.dumps(payload).encode()).decode()
        d=Decoder('voice/timing');d.feed(run[2].raw['voice/timing'][0])
        with self.assertRaises(Stop) as caught:d.feed(json.dumps(raw))
        self.assertNotIn('CANARY',str(caught.exception))

    def test_only_registered_child_handles_cancelled(self):
        class Child:
            def __init__(self):self.ended=False
            def poll(self):return 0 if self.ended else None
            def terminate(self):self.ended=True
            def wait(self,timeout):return 0
        owned,foreign=Child(),Child()
        handles=OwnedChildren();handles.add(owned);handles.cancel()
        self.assertTrue(owned.ended);self.assertFalse(foreign.ended)

    def test_startup_offset_keeps_closing_recorder_coverage(self):
        run=setup(startup=20_000);run[-1].block(run[0])
        with tempfile.TemporaryDirectory(dir=HERE) as tmp:
            self.assertEqual(export(run,Path(tmp)/'out')['counts']['P:F'][:2],[1,1])

    def test_reference_formatter_literal(self):
        message = "lamp-voice second: request 7: the same caller: path begun within 20 s of the lamp's words; caller cosine 0.18 against the bar 0.30; face not turned; line 820 ms, over the 600 ms length bar (shown only); voiced 120 ms of 800 ms (0.15), levels 40/60; confidence 0.91 mean, 0.84 least, of 2 finals; the lamp's words ended 12400 ms before it; moving 300 ms of the 15 s before it (last 4000 ms before), sounding 0 ms (last none); held: another voice than the caller's"
        self.assertEqual(gate_metadata(message)['gate_reason'],'held')
        with self.assertRaises(Stop):gate_metadata(message.replace('voiced 120 ms of 800 ms (0.15), levels 40/60','CANARY_PRIVATE_WORDS'))

    def test_real_clock_inert_edge_timing(self):
        measurements=[]
        for name,cold,delay in [('first',100_000,100_000),('repeat',0,100_000),('slow_dependency',0,900_000)]:
            clock=RealClock()
            run=setup(clock=clock,startup=20_000)
            source,sink,control=run[2:]
            source.ready_at=1_000_000+cold
            source.options={'answer_delay_us':delay,'no_cut':True}
            for clip in control.durations:control.durations[clip]=30_000
            # Only quiet drain is shortened for the wall-clock experiment; actual
            # gap remains 2 seconds, and all default windows run in full-card tests.
            control.QUIET=100_000
            start=time.monotonic_ns()
            control.block(run[0])
            a=control.ledger[0]
            self.assertLessEqual(a['gap_error_us'],100_000)
            measurements.append(dict(case=name,clock='host_monotonic',elapsed_ms=(time.monotonic_ns()-start)/1e6,
                response_dependency_us=delay,cold_ready_us=cold,actual_gap_us=a['room_start_us']-a['said_end_us'],
                target_gap_us=2_000_000,gap_error_us=a['gap_error_us'],
                boundary='fixture committed playout end to inert sink recorded start; not physical output'))
        (HERE/'realtime-synthetic-timing.json').write_text(json.dumps(measurements,indent=2)+'\n')

    def test_live_refuses_unconditionally(self):
        with self.assertRaisesRegex(Stop,'LIVE DISABLED'):live()


if __name__=='__main__':
    unittest.main(verbosity=2)
