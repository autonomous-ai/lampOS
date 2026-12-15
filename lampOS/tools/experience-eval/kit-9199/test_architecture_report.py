import copy
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import architecture_report as ar


def result(*,latency=1.,outcome='answered',correct='correct',uid='test-0'):
    return {'lines':[{'scene':'A','i':0,'role':'line','utterance_id':uid,
                     'outcome':outcome,'latency_s':latency,'lamp_spoke_over_it':False}],
            'measurement':{'duration_s':100,'complete':True},'journal_capture_complete':True,
            'clock_uncertainty_s':.002,
            'answer_correctness':{'qualification':'qualified','lines':[
                {'utterance_id':uid,'verdict':correct}]},
            'measured_bad_moments':{'coverage':['false_wake','repeat'],'events':[]}}


def block(arm,pair=0,**kwargs):
    return {'arm':arm,'pair':pair,'evaluation':ar.snapshot(result(**kwargs))}


class ArchitectureTests(unittest.TestCase):
    def test_two_pairs_never_become_many_independent_turn_trials(self):
        blocks=[block(a,p) for p in range(2) for a in ('baseline','new')]
        report=ar.compare({'status':'complete','blocks':blocks})
        self.assertEqual(report['n_pairs'],2)
        self.assertEqual(report['n_nights'],1)
        self.assertEqual(report['overall'],'INCONCLUSIVE')
        self.assertIsNone(report['deltas']['first_answer_proxy_p50_ms']['ci95']['high'])

    def test_quantiles_use_all_samples_not_average_block_quantiles(self):
        a=block('baseline');b=block('baseline',1)
        b['evaluation']['lines']=[{**b['evaluation']['lines'][0],'i':i,'latency_s':v}
                                  for i,v in enumerate([2.,3.,10.])]
        metrics=ar.aggregate([a,b])['metrics']
        self.assertEqual(metrics['first_answer_proxy_p50_ms']['value'],2500)
        self.assertAlmostEqual(metrics['first_answer_proxy_p90_ms']['value'],7900)

    def test_missingness_is_a_bound_not_a_zero_error_rate(self):
        r=result(correct='unknown')
        row=ar.aggregate([{'evaluation':ar.snapshot(r)}])['metrics']['answered_right_pct']
        self.assertIsNone(row['value']);self.assertEqual(row['identification_bounds'],[0,100])
        self.assertEqual(row['n_unknown'],1)

    def test_missing_log_continuity_does_not_prove_no_hearing(self):
        r=result(outcome='not heard',latency=None,correct='not_answered')
        del r['journal_capture_complete']
        m=ar.aggregate([{'evaluation':ar.snapshot(r)}])['metrics']['missed_calls_pct']
        self.assertIsNone(m['value']);self.assertEqual(m['n_unknown'],1)
        for key in ('answered_right_pct','wrong_answers_pct'):
            self.assertEqual(ar.aggregate([{'evaluation':ar.snapshot(r)}])['metrics'][key]['n_unknown'],1)

    def test_arm_name_alone_never_labels_loop_state(self):
        rows=[block('baseline'),block('new')]
        value={'status':'complete','blocks':rows}
        self.assertEqual(ar.compare(value)['arm_labels']['baseline'],'unverified baseline')
        rows[0]['arm_verification']={'status':'verified','loop':'off'}
        rows[1]['arm_verification']={'status':'verified','loop':'on'}
        self.assertEqual(ar.compare(value)['arm_labels'],{'baseline':'loop off','new':'loop on'})

    def test_wrong_count_is_raw_not_deduplicated_burden_contribution(self):
        r=result(correct='wrong');r['lines'][0]['lamp_spoke_over_it']=True
        m=ar.aggregate([{'evaluation':ar.snapshot(r)}])['metrics']
        self.assertEqual(m['wrong_answers_pct']['numerator'],1)

    def test_diagnostics_cannot_close_main_scene_coverage(self):
        b=block('new');b['evaluation']['bad_moments']['complete']=False
        b['diagnostics']={'rows':[{'kind':'false_wakes','count':0,'exposure_s':120,'complete':True,'unknown_count':0}]}
        m=ar.aggregate([b])['metrics']
        self.assertEqual(m['false_wakes_per_hour']['value'],0)
        self.assertIsNone(m['bad_moments_per_hour']['value'])

    def test_cpu_uses_counter_weights_and_blocks_are_the_sample_unit(self):
        blocks=[block('baseline',i) for i in range(2)]
        for b,total,idle in zip(blocks,[100,900],[50,900]):
            b['evaluation']['lamp_cpu']={'status':'measured','total_ticks':total,
                'idle_iowait_ticks':idle,'duration_s':total}
        m=ar.aggregate(blocks)['metrics']['lamp_cpu_pct']
        self.assertEqual(m['value'],5)
        self.assertEqual(m['n_valid'],2)

    def test_mismatched_prompt_ids_and_duplicate_pairs_do_not_pair(self):
        a,b=block('baseline'),block('new');b['evaluation']['lines'][0]['i']=9
        r=ar.compare({'status':'complete','blocks':[a,b]})
        self.assertIn('unmatched_opportunities',r['reasons'])
        r=ar.compare({'status':'complete','blocks':[a,a,b]})
        self.assertEqual(r['n_pairs'],0)

    def test_point_regression_is_visible_even_without_inference(self):
        r=ar.compare({'status':'complete','blocks':[block('baseline'),block('new',correct='wrong')]})
        self.assertIn('A_right_regressed',r['observed_quality_regressions'])
        self.assertIn('A_wrong_regressed',r['observed_quality_regressions'])
        self.assertEqual(r['overall'],'INCONCLUSIVE')

    def test_interval_gates_include_exact_limits_but_strict_improvement(self):
        ci=lambda lo,hi:{'status':'estimated','low':lo,'high':hi}
        self.assertEqual(ar.ci_gate(ci(0,10),10),'PASS')
        self.assertEqual(ar.ci_gate(ci(10.001,20),10),'FAIL')
        self.assertEqual(ar.ci_gate(ci(9,11),10),'INCONCLUSIVE')
        self.assertEqual(ar.ci_gate(ci(-2,0),0,improvement=True),'INCONCLUSIVE')
        self.assertEqual(ar.ci_gate(ci(-2,-.001),0,improvement=True),'PASS')
        self.assertEqual(ar.ci_gate(ci(0,2),0,higher_is_better=True),'PASS')
        self.assertEqual(ar.ci_gate(ar.interval('missing'),10),'INCONCLUSIVE')

    def test_local_turn_pairs_use_fixture_and_attempt_not_request_numbers(self):
        a,b=block('baseline'),block('new')
        for target,values in ((a,[(0,1),(1,10)]),(b,[(0,5),(1,11),(2,100)])):
            target['evaluation']['local_timing']={'turns':[{
                'scene':'A','i':0,'role':'line','attempt':attempt,
                'final_to_request_ms':value,'ask_to_grant_ms':None} for attempt,value in values]}
        report=ar.compare({'status':'complete','blocks':[a,b]})
        p50=report['deltas']['final_to_request_p50_ms']
        self.assertEqual(p50['value'],2.5)
        self.assertEqual(p50['matched_turn_pairs'],2)
        self.assertEqual(p50['unresolved_turn_pairs'],1)
        self.assertIsNone(p50['ci95']['high'])
        pairs=report['paired_blocks'][0]['local_turn_pairs']
        self.assertIsNone(pairs[-1]['final_to_request']['delta_ms'])

    def test_policy_off_is_na_on_cost_is_not_a_fabricated_measurement(self):
        a,b=block('baseline'),block('new')
        row={'scene':'A','i':0,'role':'line','attempt':1,'turn_index':0,'final_to_request_ms':2}
        a['evaluation']['local_timing']={'turns':[{**row,'loop':'off','ask_to_grant_ms':None,
                                                 'ask_to_grant_status':'not_applicable'}]}
        b['evaluation']['local_timing']={'turns':[{**row,'loop':'on','ask_to_grant_ms':5}]}
        r=ar.compare({'status':'complete','blocks':[a,b]})
        off=r['arms']['baseline']['metrics']['ask_to_grant_p50_ms']
        self.assertIsNone(off['value']);self.assertEqual(off['status'],'not_applicable')
        self.assertEqual(r['deltas']['ask_to_grant_p50_ms']['value'],5)
        pair=r['paired_blocks'][0]['local_turn_pairs'][0]['ask_to_grant']
        self.assertIsNone(pair['baseline_ms']);self.assertTrue(pair['baseline_structural_na'])

    def test_snapshot_does_not_copy_text_audio_or_voice(self):
        r=result();r['text']='content-canary';r['plays']=[{'text':'content-canary','voice':'name-canary'}]
        encoded=json.dumps(ar.snapshot(r))
        self.assertNotIn('content-canary',encoded);self.assertNotIn('name-canary',encoded)

    def test_cli_refuses_existing_evidence_and_keeps_source_unchanged(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);source=root/'in.json';source.write_text(json.dumps({'version':'interleaved-eval/1',
                'status':'complete','blocks':[block('baseline'),block('new')]}))
            before=source.read_bytes();out=root/'out'
            with patch('sys.stdout',io.StringIO()):
                self.assertEqual(ar.main(['--interleaved',str(source),'--out',str(out)]),0)
            with patch('sys.stderr',io.StringIO()),self.assertRaises(SystemExit):
                ar.main(['--interleaved',str(source),'--out',str(out)])
            self.assertEqual(source.read_bytes(),before)
            self.assertEqual(json.loads((out/'report.json').read_text())['overall'],'INCONCLUSIVE')


if __name__=='__main__':unittest.main()
