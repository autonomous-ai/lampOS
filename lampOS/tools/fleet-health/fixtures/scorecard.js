'use strict';
// Synthetic aggregates only; never loaded by the dashboard automatically.
const E=require('../experience.js');
const NOW=Date.parse('2026-11-29T12:00:00Z');
const DAY=86400000;
const iso=at=>new Date(at).toISOString();
function record(metric='hey_lamp',patch={}) {
  const definition=E.byId[metric];
  const base={id:`sample-${metric}`,metric,lampId:metric==='ships'?null:'synthetic-lamp',sample:false,channel:'current',measuredAt:iso(NOW),windowStart:iso(NOW-12*3600000),windowEnd:iso(NOW),clockTrusted:true,complete:true,build:'test-build',cohort:'frozen-suite-v1',method:definition.method,source:{kind:{hey_lamp:'wake_test',quiet:'wake_test',answers_right:'release_gate',answers_fast:'release_gate',knows_you:'nightly_export',setup:'setup_export',ghosts:'nightly_export',ships:'promotion_workflow'}[metric],sha256:'a'.repeat(64),reference:null}};
  const counts=definition.unit==='percent'?{passed:300,opportunities:300,unknown:0}:metric==='answers_fast'?{medianMs:1500,sampleCount:100,unknown:0}:metric==='ships'?{events:1,day:'2026-11-29',timezone:'Asia/Ho_Chi_Minh',workingDay:true}:{events:0,durationSeconds:43200,unknown:0};
  return {...base,...counts,...(metric==='knows_you'?{ageBand:'day1'}:{}),...patch};
}
const envelope=records=>({schema:E.schema,records});
function diagnostic(method='journal_turn_activity_v1',patch={}) {
  const specs={
    journal_turn_activity_v1:{metric:'quiet',wakes:6,answeredTurns:4,heldBackTurns:2,unknown:0,durationSeconds:3600,exposureVerified:true},
    journal_listening_without_answer_v1:{metric:'answers_right',listeningShown:6,listeningWithoutAnswer:2,unknown:0,durationSeconds:3600,exposureVerified:true},
    journal_face_sightings_v1:{metric:'knows_you',knownSightings:5,unknownSightings:3}
  };
  for(const metric of ['cut_ins','stops','repeats','pull_aways','false_starts','engagement']) {
    specs[`journal_${metric}_v1`]={metric,events:6,unknown:0,durationSeconds:null};
  }
  const spec=specs[method],base=record();
  const shared=Object.fromEntries(['id','lampId','sample','channel','measuredAt','windowStart','windowEnd','clockTrusted','complete','build','cohort'].map(key=>[key,base[key]]));
  return {...shared,id:`sample-${spec.metric}`,...spec,method,source:{kind:'nightly_export',sha256:'d'.repeat(64),reference:null},...patch};
}
module.exports={record,diagnostic,envelope,NOW};
