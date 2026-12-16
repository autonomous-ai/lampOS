#!/usr/bin/env node
'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs');
const vm=require('node:vm');
const path=require('node:path');
const {createHash}=require('node:crypto');
const context=vm.createContext({window:{},Date,Number,Object,Array,Set,Map,Math,JSON});
for(const file of ['catalog.js','feature_inventory.js','hardware_inventory.js','okr.js'])vm.runInContext(fs.readFileSync(path.join(__dirname,file),'utf8'),context,{filename:file});
const O=context.window.LampOKR;
const begin=Date.parse('2026-01-01T00:00:00Z');
const end=begin+86400000;
const options={start:begin,end,mode:'controlled'};
const counts=(passed,failed,interrupted=0,unknown=0)=>({opportunities:passed+failed+interrupted+unknown,successes:passed,failures:failed,interruptions:interrupted,unknown});
function played(passed,scored,reportedAt='2026-01-01T06:00:00Z',build='synthetic-a') {
  return {group:'rule_scenes',run:'rule_scenes',verification:'local_completed_results',rubric:'expected_A_Q_S',
    reportedAt,build,caseSetRevision:'a'.repeat(40),scoringMode:'default',formatVersion:'voiceset/1',source:'https://github.com/autonomous-ai/physical-ai/issues/1#issuecomment-1',
    expectations:{A:{passed,scored},Q:{passed:0,scored:0},S:{passed:0,scored:0}}};
}
function lamp(id,controlledEvaluations=[],metrics={},bucketSeconds=3600){return {id,controlledEvaluations,metrics,bucketSeconds,build:{version:'snapshot-not-historical'}};}
function row(result,id){return result.objectives.flatMap(o=>o.krs).find(r=>r.id===id);}
const allIds=result=>result.objectives.flatMap(o=>o.krs).map(r=>r.id).join('|');
let tests=0;
function test(name,fn){fn();tests++;process.stdout.write(`PASS ${name}\n`);}
test('source-backed registry expands every supported feature into unscored KR contracts',()=>{
  const features=[...context.window.LampFeatures.features,...context.window.LampHardwareFeatures.features];
  for(const feature of features.filter(f=>f.kind!=='experience')) {
    const children=O.krs.filter(kr=>kr.inventoryId===feature.id);
    assert.ok(children.length>=2,feature.id);
    assert.ok(children.every(kr=>kr.contractState==='draft'&&kr.target===null&&kr.targetState==='unset'));
  }
  for(const feature of features)assert.ok(O.krs.some(kr=>kr.inventoryId===feature.id),feature.id);
  for(const feature of features.filter(f=>f.kind==='skill'&&f.trigger==='on_demand'))assert.ok(O.krs.filter(kr=>kr.inventoryId===feature.id).every(kr=>kr.objective==='work'));
  const joints=features.filter(f=>f.kind==='joint');
  assert.equal(joints.length,5);
  for(const [index,name] of ['base_yaw','shoulder','elbow','head_roll','head_pitch'].entries())assert.equal(O.byId[`joint.${name}.goal`].sourceMetric,`servo_${index+1}`);
  assert.ok(!O.krs.some(kr=>/^expression\.servo_\d_(goal|limits)$/.test(kr.id)),'Canonical joint KRs must not be double-weighted.');
  const report=O.evaluate([lamp('synthetic')],options);
  assert.equal(report.score,null);assert.equal(report.coverage,0);
  assert.equal(report.measuredKrs,0);assert.equal(new Set(O.krs.map(k=>k.id)).size,O.krs.length);
});
test('Doctor measurement infrastructure stays draft and cannot inherit conversation success',()=>{
  const signals=context.window.LampFeatures.features.filter(feature=>feature.kind==='evaluation_signal');
  assert.deepEqual(Array.from(signals,feature=>feature.id).sort(),['evaluation_signal.turns.finished','evaluation_signal.voice.turn_accounting','evaluation_signal.voice.turn_record']);
  const ids=signals.flatMap(feature=>O.krs.filter(kr=>kr.inventoryId===feature.id).map(kr=>kr.id));
  assert.equal(ids.length,9);
  for(const id of ids) {
    const definition=O.byId[id];
    assert.equal(definition.objective,'evaluation');
    assert.equal(definition.contractState,'draft');
    assert.equal(definition.target,null);
    assert.match(definition.definition,/unknown|privacy/);
  }
  const evidence=lamp('synthetic',[played(5,5)],{
    answering:{counts:counts(5,0)},answer_completion:{counts:counts(5,0)}
  });
  for(const mode of ['controlled','everyday']) {
    const result=O.evaluate([evidence],{...options,mode});
    for(const id of ids) {
      const measured=row(result,id);
      assert.equal(measured.value,null,id);
      assert.equal(measured.opportunities,0,id);
      assert.equal(measured.reportingLamps,0,id);
    }
  }
  const report=O.byId['sdk_operation.log.send.result'];
  assert.equal(report.contractState,'draft');
  assert.match(report.definition,/Report grants are disabled/);
  assert.match(report.definition,/refuses log\.send/);
  assert.ok(!O.krs.some(kr=>kr.inventoryId==='action.ask_agent'));
});
test('optional Doctor app and its separate evaluator contracts add only unscored infrastructure',()=>{
  const expected=['optional_app.lamp-doctor','evaluator.lamp-doctor.watch-v1','evaluator.lamp-doctor.turns-v2'];
  const features=context.window.LampFeatures.features.filter(feature=>['optional_app','evaluator'].includes(feature.kind));
  assert.deepEqual(Array.from(features,feature=>feature.id).sort(),expected.slice().sort());
  let totalCases=0;
  for(const feature of features) {
    const definitions=O.krs.filter(kr=>kr.inventoryId===feature.id);
    assert.equal(definitions.length,3,feature.id);
    const review=definitions[0].caseReviews[0];
    totalCases+=review.cases.length;
    assert.equal(review.sourceCommit,'c89e2f50dacee2e3ad2ab9ea5853a8b67d8e5859');
    assert.equal(review.contractState,'draft');
    assert.equal(new Set(review.cases.map(row=>row.id)).size,review.cases.length);
    assert.ok(review.cases.every(row=>['source_observed','proposed_reference'].includes(row.basis)));
    assert.match(review.measurementLimit,/not measurements/);
    for(const definition of definitions) {
      assert.equal(definition.objective,'evaluation');assert.equal(definition.sourceMetric,null);
      assert.equal(definition.contractState,'draft');assert.equal(definition.target,null);
      assert.equal(definition.targetState,'unset');assert.equal(definition.caseReviews[0],review);
    }
  }
  assert.equal(totalCases,20);
  const watch=O.byId['evaluator.lamp-doctor.watch-v1.fidelity'].caseReviews[0];
  assert.match(watch.cases.find(row=>row.id==='mixed_delivery_boundaries').expected,/completion\/cut/);
  assert.match(watch.cases.find(row=>row.id==='filtered_reply').expected,/unknown/);
  const turns=O.byId['evaluator.lamp-doctor.turns-v2.accounting'].caseReviews[0];
  assert.match(turns.cases.find(row=>row.id==='kept_is_not_sent').expected,/sent=false/);
  assert.match(turns.cases.find(row=>row.id==='cumulative_window').expected,/must not be added/);
  assert.match(turns.cases.find(row=>row.id==='lost_answer_score').expected,/score 10/);
});
test('missing, filtered, cumulative and local-only Doctor evidence cannot create measured KR values',()=>{
  const at='2026-01-01T06:00:00Z';
  const report={turns:3,answered_within_5s_pct:100,score:10,band:'green',heard_to_first_sound_ms_median:0,
    heard_to_first_sound_ms_p90:0,diagnosis_version:1,day:'2026-01-01',build:1};
  const doctorMetric={source:'doctor_turns_v2',value:100,counts:counts(3,0),
    hourly:[{at,value:100,counts:counts(3,0)}]};
  const scenarios=[
    {name:'missing',patch:{}},
    {name:'filtered',patch:{doctorObservation:{nameHeard:1,deliveredReplies:0,replyScope:'withheld'}}},
    {name:'cumulative',patch:{doctorReports:[report,{...report,turns:4}]}},
    {name:'local_only',patch:{doctorReports:[report],reportReceipt:{kept:true,sent:false}}},
    {name:'unsupported_metric_source',patch:{metrics:{answering:doctorMetric,answer_completion:doctorMetric}}}
  ];
  for(const {name,patch} of scenarios)for(const mode of ['everyday','controlled']) {
    const result=O.evaluate([{...lamp('synthetic'),...patch}],{...options,mode});
    assert.equal(result.measuredKrs,0,`${name}/${mode}`);
    assert.equal(result.score,null,`${name}/${mode}`);assert.equal(result.coverage,0);
    assert.ok(result.objectives.flatMap(objective=>objective.krs).every(kr=>kr.value===null&&kr.opportunities===0));
  }
  // Even real supported evidence for other KRs cannot satisfy these new drafts.
  const supported={source:'voice_session_numeric_projection',hourly:[{at,counts:counts(2,1)}]};
  for(const mode of ['everyday','controlled']) {
    const result=O.evaluate([lamp('synthetic',[played(2,3)],{answering:supported})],{...options,mode});
    assert.equal(result.measuredKrs,1);
    for(const definition of O.krs.filter(kr=>/^(?:optional_app|evaluator)\./.test(kr.id))) {
      const observed=row(result,definition.id);
      assert.equal(observed.value,null,definition.id);assert.equal(observed.opportunities,0);
      assert.equal(observed.reportingLamps,0);assert.equal(observed.status,'no_data');
    }
  }
});
test('routing consent and skill permission reviews append versioned draft cases to existing KRs',()=>{
  assert.equal(context.window.LampFeatures.features.length,417);assert.equal(O.krs.length,1733);
  const groups=[
    ['agent_own_model_route_2026_11_27','work.routing',12],
    ['spoken_desk_consent_2026_11_27','action.look_at_my_desk.selection',9],
    ['skill_task_no_yes_2026_11_27','sdk_operation.service.write.acceptance',11]
  ];
  for(const [id,representative,count] of groups) {
    const review=O.byId[representative].caseReviews.find(item=>item.id===id);
    assert.ok(review,id);assert.equal(review.contractState,'draft');
    assert.equal(review.sourceCommit,'4c77c6e45c71e67142003a0eb003f4321e376c71');
    assert.equal(review.previousSourceCommit,'c89e2f50dacee2e3ad2ab9ea5853a8b67d8e5859');
    assert.equal(review.cases.length,count);
    assert.equal(new Set(review.cases.map(item=>item.id)).size,count);
    assert.ok(Object.isFrozen(review)&&Object.isFrozen(review.cases)&&review.cases.every(Object.isFrozen));
    assert.ok(review.cases.every(item=>['source_observed','proposed_reference'].includes(item.basis)));
    assert.match(review.applicability,/older build and rubric cohorts/);assert.ok(review.privacy);
    for(const kr of O.krs.filter(kr=>kr.caseReviews?.includes(review))) {
      assert.equal(kr.target,null);assert.equal(kr.targetState,'unset');assert.equal(kr.rubricVersion,O.version);
      assert.equal(kr.contractState,'draft');
    }
  }
  const own=O.byId['work.routing'].caseReviews.find(item=>item.id===groups[0][0]);
  assert.equal(own.dependency.issue,8741);assert.equal(own.dependency.state,'not_in_reviewed_source');
  assert.match(own.dependency.meaning,/Combined #8741\/#8742/);
  assert.match(own.measurementLimit,/ordinary keys.set at this pin leaves the agent on the relay/);
  assert.equal(own.cases.find(item=>item.id==='stop_drain').drainMs,10000);
  const desk=O.byId['action.look_at_my_desk.selection'].caseReviews.find(item=>item.id===groups[1][0]);
  assert.match(desk.cases.find(item=>item.id==='already_on_noop').expected,/before the heard check/);
  assert.equal(desk.cases.find(item=>item.id==='intent_reference').basis,'proposed_reference');
  const task=O.byId['sdk_operation.service.write.acceptance'].caseReviews.find(item=>item.id===groups[2][0]);
  assert.equal(task.limitsMs.spokenAskInclusive,300000);
  assert.equal(task.cases.find(item=>item.id==='spoken_record_at_limit').ageMs,300000);
  assert.equal(task.cases.find(item=>item.id==='spoken_record_past_limit').ageMs,300001);
  assert.match(task.cases.find(item=>item.id==='done_is_not_success').expected,/error and SkillStage::Done/);
  assert.deepEqual(Array.from(O.byId['work.failure'].caseReviews,item=>item.id),[
    'task_restart_notice_2026_11_27',groups[0][0],groups[2][0],'named_agent_routing_2026_11_27',
    'task_lifecycle_evidence_2026_11_27','task_delivery_and_skill_coverage_2026_11_27',
    'task_news_delivery_policy_2026_11_28']);
  assert.equal(O.byId['evaluator.lamp-doctor.turns-v2.accounting'].caseReviews.length,1);
});
test('route logs consent receipts and skill statuses cannot become measured fulfillment or guard rates',()=>{
  const evidence=lamp('synthetic-contract',[],{tasks:{status:'ok',counts:counts(100,0)}});
  Object.assign(evidence,{ownModel:{route:'own',ended:10,cut:0},consentReceipt:{ok:true},
    skillEvents:[{stage:'Done',error:true},{ok:true,result:{held:true}},{ok:true,result:{sent:true}}]});
  const selected=O.krs.filter(kr=>kr.caseReviews?.some(review=>review.sourceCommit==='4c77c6e45c71e67142003a0eb003f4321e376c71'));
  for(const mode of ['everyday','controlled']) {
    const result=O.evaluate([evidence],{...options,mode});
    for(const kr of selected) {
      const measured=row(result,kr.id);
      assert.equal(measured.value,null,kr.id);assert.equal(measured.eligible,0,kr.id);
      assert.equal(measured.status,'no_data',kr.id);
    }
  }
});
test('Store publication prerequisites stay separate from installed-app outcomes and authoritative state',()=>{
  const ids=['work.custom_app','control.permissions','control.account_scope'];
  const review=O.byId[ids[0]].caseReviews.find(item=>item.id==='sdk_store_publication_2026_11_27');
  assert.equal(review.sourceCommit,'bc1921510a009098774cfbb57fab12f95394afa5');
  assert.equal(review.previousSourceCommit,'4c77c6e45c71e67142003a0eb003f4321e376c71');
  assert.equal(review.contractState,'draft');assert.equal(review.cases.length,8);
  assert.equal(review.cases.find(item=>item.id==='guided_refusals').codes.length,7);
  assert.match(review.cases.find(item=>item.id==='missing_state_and_page_fields').expected,/unknown source evidence/);
  assert.equal(review.cases.find(item=>item.id==='version_signing_and_retry').basis,'proposed_reference');
  assert.ok(Object.isFrozen(review)&&Object.isFrozen(review.cases)&&review.cases.every(Object.isFrozen));
  assert.deepEqual(Array.from(O.krs.filter(kr=>kr.caseReviews?.includes(review)),kr=>kr.id).sort(),ids.slice().sort());
  assert.equal(context.window.LampFeatures.features.length,417);assert.equal(O.krs.length,1733);
  const evidence=lamp('synthetic-publisher');
  evidence.storeReports=[{status:1,data:{review_status:'approved',visibility:'public',public_requested:true}},
    {status:1,data:{}},{error_code:'skill_version_exists'}];
  for(const mode of ['everyday','controlled'])for(const id of ids) {
    const result=row(O.evaluate([evidence],{...options,mode}),id);
    assert.equal(result.value,null);assert.equal(result.eligible,0);assert.equal(result.status,'no_data');
    assert.equal(O.byId[id].target,null);assert.equal(O.byId[id].rubricVersion,O.version);
  }
});
test('posture adds only five draft skill contracts and appends source-specific boundary cases',()=>{
  const feature=context.window.LampFeatures.features.find(item=>item.id==='skill.posture');
  assert.equal(feature.trigger,'event_driven');
  const children=O.krs.filter(kr=>kr.inventoryId===feature.id);
  assert.deepEqual(Array.from(children,kr=>kr.id).sort(),
    ['eligibility','execution','effect','usefulness','guardrails'].map(suffix=>`skill.posture.${suffix}`).sort());
  assert.ok(children.every(kr=>kr.objective==='proactivity'&&kr.contractState==='draft'&&kr.target===null&&kr.targetState==='unset'));
  const groups=[
    ['posture_window_and_trigger_2026_11_27','skill.posture.eligibility',15,16],
    ['posture_stop_and_retry_2026_11_27','action.wellbeing_nudges.selection',8,17],
    ['records_source_dark_2026_11_27','action.record_source.selection',3,6]
  ];
  for(const [id,representative,caseCount,attached] of groups) {
    const review=O.byId[representative].caseReviews.find(item=>item.id===id);
    assert.equal(review.sourceCommit,'b6b36b826d4e74ca0358b941c9b0a5054d208b05');
    assert.equal(review.previousSourceCommit,'bc1921510a009098774cfbb57fab12f95394afa5');
    assert.equal(review.contractState,'draft');assert.equal(review.cases.length,caseCount);
    assert.equal(new Set(review.cases.map(item=>item.id)).size,caseCount);
    assert.ok(Object.isFrozen(review)&&Object.isFrozen(review.cases)&&review.cases.every(Object.isFrozen));
    assert.ok(review.cases.every(item=>['source_observed','proposed_reference'].includes(item.basis)));
    assert.equal(O.krs.filter(kr=>kr.caseReviews?.includes(review)).length,attached);
    assert.match(review.applicability,/Preserve prior build, producer and rubric cohorts/);
    assert.ok(review.measurementLimit&&review.privacy);
  }
  const windowReview=children[0].caseReviews.find(item=>item.id===groups[0][0]);
  const expected=id=>windowReview.cases.find(item=>item.id===id);
  assert.match(expected('two_samples_with_bounded_age').expected,/exactly 120 s survives/);
  assert.match(expected('trigger_thresholds').expected,/bad_share > 0\.5999 and window_s > 59/);
  assert.match(expected('region_tie_and_general').expected,/all-good samples/);
  assert.match(expected('voice_and_context_guards').expected,/no faces_at_most guard and no quiet-hours/);
  assert.equal(expected('optional_agent_brief_duration_gap').knownGap,true);
  assert.equal(expected('wire_enum_compatibility_gap').knownGap,true);
  assert.equal(expected('delivery_and_usefulness').basis,'proposed_reference');
  assert.equal(context.window.LampFeatures.features.filter(item=>item.id==='action.wellbeing_nudges').length,1);
});
test('posture predictions authored fixtures and stop receipts cannot fill outcome denominators',()=>{
  const evidence=lamp('synthetic-posture',[],{
    posture:{status:'ok',value:1,counts:counts(100,0)},
    services:{status:'ok',value:1},tasks:{status:'ok',counts:counts(100,0)}
  });
  Object.assign(evidence,{posture:{window_s:60,bad_share:1,region:'neck'},
    authoredReplays:[{skill:'posture',passed:15}],stopReceipt:{ok:true},
    sourceReceipt:{ok:true},skillRuns:[{stage:'Done',body:{look_at:'face'}}]});
  const selected=O.krs.filter(kr=>kr.caseReviews?.some(review=>review.sourceCommit==='b6b36b826d4e74ca0358b941c9b0a5054d208b05'));
  assert.equal(selected.length,28);
  for(const mode of ['everyday','controlled']) {
    const report=O.evaluate([evidence],{...options,mode});
    for(const kr of selected) {
      const observed=row(report,kr.id);
      assert.equal(observed.value,null,kr.id);assert.equal(observed.eligible,0,kr.id);
      assert.equal(observed.status,'no_data',kr.id);assert.equal(observed.reportingLamps,0,kr.id);
      assert.equal(kr.target,null);assert.equal(kr.rubricVersion,O.version);
    }
  }
});
test('key coordination and sign-in routing changes append draft cases without reversioning earlier contracts',()=>{
  assert.equal(context.window.LampFeatures.features.length,417);assert.equal(O.krs.length,1733);
  const groups=[
    ['model_key_coordination_2026_11_27','app_operation.keys.set.acceptance',10,18],
    ['spoken_sign_in_admission_2026_11_27','action.sign_in_computer.selection',9,11],
    ['named_agent_routing_2026_11_27','work.routing',12,25]
  ];
  const reviews=[];
  for(const [id,representative,count,attached] of groups) {
    const review=O.byId[representative].caseReviews.find(item=>item.id===id);
    reviews.push(review);
    assert.equal(review.sourceCommit,'7b5ba34f5fd1ff37aa0fb0a222fdb182780ffb30');
    assert.equal(review.previousSourceCommit,'b6b36b826d4e74ca0358b941c9b0a5054d208b05');
    assert.equal(review.contractState,'draft');assert.equal(review.cases.length,count);
    assert.equal(new Set(review.cases.map(item=>item.id)).size,count);
    assert.ok(Object.isFrozen(review)&&Object.isFrozen(review.cases)&&review.cases.every(Object.isFrozen));
    assert.ok(review.cases.every(item=>['source_observed','proposed_reference'].includes(item.basis)));
    assert.equal(O.krs.filter(kr=>kr.caseReviews?.includes(review)).length,attached);
    assert.ok(review.privacy&&review.measurementLimit);
    assert.match(review.applicability,/Preserve older build, dependency, rubric and reference cohorts/);
  }
  assert.equal(reviews[0].dependency.issue,8741);
  assert.equal(reviews[0].dependency.state,'implemented_in_reviewed_source');
  const old=O.byId['work.routing'].caseReviews.find(item=>item.id==='agent_own_model_route_2026_11_27');
  assert.equal(old.dependency.state,'not_in_reviewed_source');
  assert.equal(old.sourceCommit,'4c77c6e45c71e67142003a0eb003f4321e376c71');
  const find=(review,id)=>review.cases.find(item=>item.id===id);
  assert.equal(find(reviews[0],'receipt_persistence_is_not_atomic_attestation').knownGap,true);
  assert.match(find(reviews[0],'probe_result_is_limited_evidence').expected,/entries, function name and arguments are not independently validated/);
  assert.match(find(reviews[0],'reply_then_coordinated_restarts').expected,/fixed five seconds/);
  assert.match(find(reviews[1],'recent_uncut_offer').expected,/Exactly 120 s remains eligible/);
  assert.match(find(reviews[1],'unknown_words_and_other_languages').expected,/bypasses it/);
  assert.match(find(reviews[1],'kept_code_reuse').expected,/not a newly authorized or completed sign-in/);
  assert.equal(find(reviews[2],'computer_prepare_and_protocol_comment').knownGap,true);
  assert.equal(find(reviews[2],'precall_route_scorer_limit').knownGap,true);
  assert.ok(!O.byId['conversation.followup'].caseReviews?.some(review=>reviews.includes(review)),
    'Sign-in acceptance is not ordinary continued conversation.');
});
test('configured routes pairing codes and target listings do not become measured coordination outcomes',()=>{
  const evidence=lamp('synthetic-coordination',[],{
    provider:{status:'ok',counts:counts(100,0)},sign_in:{status:'ok',counts:counts(100,0)},
    tasks:{status:'ok',counts:counts(100,0)}
  });
  Object.assign(evidence,{keyReceipt:{code:'works',in_use:{agent:'own'}},restartReceipt:{ok:true},
    signIn:{codeKept:true,admission:true},targets:[{agents:['hermes'],status:'online',used:12}],
    routeScore:{passed:12,scored:12},handed:{stage:'prepared',engine:'hermes'}});
  const reviewIds=['model_key_coordination_2026_11_27','spoken_sign_in_admission_2026_11_27','named_agent_routing_2026_11_27'];
  const selected=O.krs.filter(kr=>kr.caseReviews?.some(review=>reviewIds.includes(review.id)));
  assert.equal(selected.length,51);
  for(const mode of ['everyday','controlled']) {
    const report=O.evaluate([evidence],{...options,mode});
    for(const kr of selected) {
      const observed=row(report,kr.id);
      assert.equal(observed.value,null,kr.id);assert.equal(observed.eligible,0,kr.id);
      assert.equal(observed.status,'no_data',kr.id);assert.equal(observed.reportingLamps,0,kr.id);
      assert.equal(kr.target,null);assert.equal(kr.targetState,'unset');assert.equal(kr.rubricVersion,O.version);
    }
  }
});
test('task snapshots launch receipts told and skill events cannot create fulfillment or complete history',()=>{
  const ids=['task_lifecycle_evidence_2026_11_27','task_history_coverage_2026_11_27','task_delivery_and_skill_coverage_2026_11_27'];
  const selected=O.krs.filter(kr=>kr.caseReviews?.some(review=>ids.includes(review.id)));
  const reviews=[...new Map(selected.flatMap(kr=>kr.caseReviews).filter(review=>ids.includes(review.id)).map(review=>[review.id,review])).values()];
  assert.equal(reviews.length,3);
  assert.ok(reviews.every(review=>review.contractState==='draft'&&review.sourceCommit==='7b5ba34f5fd1ff37aa0fb0a222fdb182780ffb30'));
  assert.ok(selected.some(kr=>kr.id==='work.handover')&&selected.some(kr=>kr.id==='work.fulfillment'));
  const evidence=lamp('synthetic-task',[played(10,10)],{
    tasks:{status:'ok',counts:counts(10,0)},task_status:{status:'ok',counts:counts(10,0)},
    task_delivery:{status:'ok',counts:counts(10,0)},skills:{status:'ok',counts:counts(10,0)}
  });
  Object.assign(evidence,{taskStore:{confirmed:10,attempting:10,completion:'unverified'},
    taskStatus:{tasks:[],unread:[],settled:[{state:'idle',count:10}],repeatedSnapshots:20},
    taskDelivery:{told:10,speakerAccepted:10,textIncluded:10,fullyPlayed:null},
    skillTasks:{started:10,finished:10,coverage:'unknown'}});
  for(const mode of ['controlled','everyday']) {
    const report=O.evaluate([evidence],{...options,mode});
    for(const kr of selected) {
      const observed=row(report,kr.id);
      assert.equal(observed.value,null,kr.id);assert.equal(observed.eligible,0,kr.id);
      assert.equal(observed.status,'no_data',kr.id);assert.equal(observed.reportingLamps,0,kr.id);
    }
  }
  const review=reviews.find(item=>item.id==='task_history_coverage_2026_11_27');
  assert.equal(review.cases.find(item=>item.id==='failed_latest_publish_advances_ack').knownGap,true);
  assert.equal(O.krs.length,1733);assert.equal(context.window.LampFeatures.features.length,417);
});
test('restart-notice cases remain versioned draft metadata without adding measurements or changing denominators',()=>{
  const expected=['work.failure',...['eligibility','execution','effect','usefulness','guardrails'].map(suffix=>`skill.task-news.${suffix}`)].sort();
  const reviewed=O.krs.filter(kr=>kr.caseReviews?.some(review=>review.id==='task_restart_notice_2026_11_27'));
  assert.deepEqual(Array.from(reviewed,kr=>kr.id).sort(),expected);
  assert.equal(O.byId['work.failure'].definition,'Accurate failure notices / classified failures requiring a notice; technical failure is still counted.');
  for(const kr of reviewed) {
    assert.equal(kr.contractState,'draft');assert.equal(kr.sourceMetric,null);
    assert.equal(kr.target,null);assert.equal(kr.rubricVersion,O.version);
    const review=kr.caseReviews[0];
    assert.equal(review.sourceCommit,'caf32aad92d91a854d9bba92c12e34422708ed4d');
    assert.equal(review.previousSourceCommit,'3e8af97d64bd5b4992bda939141dfe84840d0c43');
    assert.equal(review.contractState,'draft');
    assert.equal(review.limitsMs.confirmationAgeInclusive,2_400_000);
    assert.equal(review.limitsMs.finishedAgeInclusive,600_000);
    assert.equal(review.limitsMs.queuedLife,1_800_000);
    assert.ok(Object.isFrozen(review)&&Object.isFrozen(review.cases)&&review.cases.every(Object.isFrozen));
    const cases=Object.fromEntries(review.cases.map(entry=>[entry.id,entry]));
    assert.equal(cases.confirmation_at_limit.confirmationAgeMs,2_400_000);
    assert.equal(cases.confirmation_past_limit.confirmationAgeMs,2_400_001);
    assert.equal(cases.finish_at_limit.finishedAgeMs,600_000);
    assert.equal(cases.finish_past_limit.finishedAgeMs,600_001);
    assert.equal(cases.persisted_told_key.basis,'source_observed');
    assert.equal(cases.audible_failure_notice.basis,'proposed_reference');
    assert.equal(cases.speech_guardrails_and_interruption.basis,'proposed_reference');
    assert.match(review.measurementLimit,/not measured on a lamp/);
    assert.match(review.measurementLimit,/task remains unsuccessful/);
  }
  const evidence=['old-build','reviewed-build'].map(id=>lamp(id,[played(4,5)],{
    tasks:{counts:counts(8,2)},answering:{counts:counts(4,1)}
  }));
  for(const mode of ['everyday','controlled']) {
    const result=O.evaluate(evidence,{...options,mode});
    for(const id of expected) {
      const measured=row(result,id);
      assert.equal(measured.value,null);assert.equal(measured.status,'no_data');
      assert.equal(measured.opportunities,0);assert.equal(measured.eligible,0);
      assert.equal(measured.reportingLamps,0);
    }
  }
});
test('fleet sums denominators and lamp view uses the identical objective tree',()=>{
  const a=lamp('a',[played(1,2)]),b=lamp('b',[played(90,100)]),missing=lamp('missing');
  const fleet=O.evaluate([a,b,missing],options),single=O.evaluate([a],options);
  const result=row(fleet,'conversation.reference_answer');
  assert.equal(result.passed,91);assert.equal(result.failed,11);assert.equal(result.eligible,102);
  assert.equal(result.value,91/102*100);assert.notEqual(result.value,70);
  assert.equal(result.reportingLamps,2);assert.equal(result.expectedLamps,3);
  assert.equal(result.status,'partial');assert.equal(fleet.coverage,2/(3*fleet.totalKrs)*100);
  assert.equal(allIds(fleet),allIds(single));
});
test('latest primary controlled suite excludes older builds and overlapping other suites',()=>{
  const old=played(0,10,'2026-01-01T01:00:00Z','old');
  const latest=played(4,5,'2026-01-01T05:00:00Z','new');
  const other={...played(100,100),group:'greeted_room_talk',run:'greeted_room_talk'};
  const r=row(O.evaluate([lamp('a',[other,old,latest,latest])],options),'conversation.reference_answer');
  assert.equal(r.passed,4);assert.equal(r.eligible,5);assert.equal(r.builds.join(','),'new');
  assert.equal(r.confidence,null,'A fixed non-random reference suite is not a population confidence interval.');
});
test('fleet controlled rates require the same immutable reference case set',()=>{
  const a=played(4,5), b={...played(3,5),caseSetRevision:'b'.repeat(40)};
  let result=row(O.evaluate([lamp('a',[a]),lamp('b',[b])],options),'conversation.reference_answer');
  assert.equal(result.value,null);assert.equal(result.comparable,false);assert.equal(result.reportingLamps,0);
  delete b.caseSetRevision;
  result=row(O.evaluate([lamp('a',[a]),lamp('b',[b])],options),'conversation.reference_answer');
  assert.equal(result.value,null);assert.equal(result.comparable,false);
  assert.equal(row(O.evaluate([lamp('b',[b])],options),'conversation.reference_answer').value,60,'A single unversioned run remains inspectable.');
  b.caseSetRevision=a.caseSetRevision;
  assert.equal(row(O.evaluate([lamp('a',[a]),lamp('b',[b])],options),'conversation.reference_answer').value,70);
});
test('ambiguous equal-time controlled reports fail closed and boundaries exclude out-of-window runs',()=>{
  const same=played(3,5),conflict=played(4,5);
  assert.equal(row(O.evaluate([lamp('a',[same,conflict])],options),'conversation.reference_answer').value,null);
  const outside=[played(4,5,'2025-12-31T23:00:00Z'),played(4,5,'2026-01-02T00:00:00Z')];
  assert.equal(O.evaluate([lamp('a',outside)],options).score,null);
});
test('controlled comparability includes actual scoring mode and format, never just the commit',()=>{
  const a=played(4,5), b=played(3,5);
  for(const patch of [{scoringMode:'hey_only'},{scoringMode:null},{formatVersion:'voiceset/2'},{formatVersion:null}]) {
    const r=row(O.evaluate([lamp('a',[a]),lamp('b',[{...b,...patch}])],options),'conversation.reference_answer');
    assert.equal(r.comparable,false);assert.equal(r.value,null);assert.equal(r.opportunities,0);
  }
  const unknown={...played(3,5),scoringMode:null};
  assert.equal(row(O.evaluate([lamp('legacy',[unknown])],options),'conversation.reference_answer').value,60);
});
test('unheard quiet lines are observed but excluded from both scored outcomes and unknown-outcome bounds',()=>{
  const run={...played(0,0),formatVersion:'voiceset/2',played:3,scored:1,unheard:2,
    expectations:{A:{passed:0,scored:0,played:0,unheard:0},
      Q:{passed:1,scored:1,played:3,unheard:2},S:{passed:0,scored:0,played:0,unheard:0},unscored:0}};
  let r=row(O.evaluate([lamp('a',[run])],options),'conversation.reference_quiet');
  assert.equal(r.passed,1);assert.equal(r.failed,0);assert.equal(r.unknown,0);assert.equal(r.unheard,2);
  assert.equal(r.opportunities,3);assert.equal(r.eligible,1);assert.equal(r.value,100);
  assert.equal(r.status,'partial');assert.ok(Math.abs(r.outcomeCoverage-100/3)<1e-10);
  assert.equal(r.rateBounds.low,100);assert.equal(r.rateBounds.high,100);
  const only={...run,scored:0,played:2,expectations:{...run.expectations,Q:{passed:0,scored:0,played:2,unheard:2}}};
  r=row(O.evaluate([lamp('a',[only])],options),'conversation.reference_quiet');
  assert.equal(r.opportunities,2);assert.equal(r.value,null);assert.equal(r.rateBounds,null);
  assert.equal(r.outcomeCoverage,0);assert.equal(r.reportingLamps,0);
  const mixed=row(O.evaluate([lamp('a',[run]),lamp('b',[{...only,scoringMode:'hey_only'}])],options),'conversation.reference_quiet');
  assert.equal(mixed.comparable,false,'A different all-unheard cohort must not disappear before comparison.');
});
test('controlled successes never populate everyday or semantic correctness KRs',()=>{
  const a=lamp('a',[played(10,10)]);
  assert.equal(O.evaluate([a],{...options,mode:'everyday'}).score,null);
  assert.equal(row(O.evaluate([a],options),'answers.correct').value,null);
  assert.equal(row(O.evaluate([a],options),'conversation.call').value,null);
});
test('dated software proxies retain unknowns and interruptions, without snapshot build attribution',()=>{
  const a=lamp('a',[],{answering:{source:'voice_session_numeric_projection',hourly:[{at:'2026-01-01T02:00:00Z',counts:counts(6,2,1,3)}]}});
  const r=row(O.evaluate([a],{...options,mode:'everyday'}),'conversation.answer_start');
  assert.equal(r.value,75);assert.equal(r.opportunities,12);assert.equal(r.eligible,8);
  assert.equal(r.unknown,3);assert.equal(r.interrupted,1);assert.equal(r.status,'partial');
  assert.equal(r.rateBounds.low,6/11*100);assert.equal(r.rateBounds.high,9/11*100);
  assert.equal(r.outcomeCoverage,8/11*100);assert.equal(r.builds.join(','),'historical_build_unrecorded');
  assert.equal(r.confidence,null,'Bounded correlated session scans do not establish a population confidence interval.');
});
test('daily buckets cannot masquerade as an hourly or partial-day rate',()=>{
  const a=lamp('a',[],{answering:{source:'voice_session_numeric_projection',hourly:[{at:'2026-01-01T00:00:00Z',counts:counts(5,0)}]}},86400);
  assert.equal(O.evaluate([a],{start:begin,end:begin+3600000,mode:'everyday'}).score,null);
  assert.equal(row(O.evaluate([a],{...options,mode:'everyday'}),'conversation.answer_start').value,100);
  a.metrics.answering.hourly.push({at:'2026-01-01T01:00:00Z',counts:counts(5,0)});
  assert.equal(O.evaluate([a],{...options,end:end+86400000,mode:'everyday'}).score,null,'Overlapping daily intervals fail closed.');
});
test('snapshots, undated totals, malformed counts and missing observation are never successful KRs',()=>{
  const a=lamp('a',[],{answering:{source:'voice_session_numeric_projection',value:100,counts:counts(100,0),
    hourly:[{at:'2026-01-01T02:00:00Z',counts:{...counts(2,0),opportunities:1}}]},services:{status:'ok',value:100}});
  assert.equal(O.evaluate([a],{...options,mode:'everyday'}).score,null);
  a.metrics.answering.hourly[0].counts=counts(0,0,2,3);
  const r=row(O.evaluate([a],{...options,mode:'everyday'}),'conversation.answer_start');
  assert.equal(r.value,null);assert.equal(r.status,'no_data');assert.equal(r.opportunities,5);
});
test('zero scored reference opportunities do not become a successful unused feature',()=>{
  const r=row(O.evaluate([lamp('a',[played(0,0)])],options),'conversation.reference_answer');
  assert.equal(r.value,null);assert.equal(r.status,'no_data');assert.equal(r.reportingLamps,0);
});
test('duplicates, bad modes, inverted windows and unsafe total counts are rejected',()=>{
  assert.throws(()=>O.evaluate([lamp('a'),lamp('a')],options));
  assert.throws(()=>O.evaluate([],{...options,mode:'mixed'}));
  assert.throws(()=>O.evaluate([],{...options,end:begin}));
  const max=Number.MAX_SAFE_INTEGER;
  assert.throws(()=>O.evaluate([lamp('a',[played(max,max)]),lamp('b',[played(1,1)])],options));
});
const sourceWatchIds=[
  'heartbeat_engine_inventory_2026_11_28','noticing_default_cohort_2026_11_28',
  'posture_compatibility_2026_11_28','task_news_delivery_policy_2026_11_28',
  'queued_motion_mode_2026_11_28','offline_reminder_cache_2026_11_28',
  'denied_capture_shutdown_2026_11_28','wellbeing_timers_and_retries_2026_11_28'
];
const sourceWatchKrs=O.krs.filter(kr=>kr.caseReviews?.some(review=>sourceWatchIds.includes(review.id)));
const sourceWatchReviews=new Map(sourceWatchKrs.flatMap(kr=>kr.caseReviews)
  .filter(review=>sourceWatchIds.includes(review.id)).map(review=>[review.id,review]));
test('eight pinned source reviews add cases without feature IDs targets or evidence adapters',()=>{
  assert.deepEqual([...sourceWatchReviews.keys()].sort(),sourceWatchIds.slice().sort());
  assert.equal(O.krs.length,1733);
  assert.equal(context.window.LampFeatures.features.length,417);
  assert.equal(context.window.LampHardwareFeatures.features.length,64);
  let cases=0;
  for(const review of sourceWatchReviews.values()) {
    assert.equal(review.sourceCommit,'94eedc6fdb414743c481dd33d3239829ea066e92');
    assert.equal(review.previousSourceCommit,'7b5ba34f5fd1ff37aa0fb0a222fdb182780ffb30');
    assert.equal(review.contractState,'draft');
    assert.ok(Object.isFrozen(review)&&Object.isFrozen(review.sources)&&Object.isFrozen(review.cases));
    assert.ok(review.cases.every(entry=>Object.isFrozen(entry)&&['source_observed','proposed_reference'].includes(entry.basis)));
    assert.equal(new Set(review.cases.map(entry=>entry.id)).size,review.cases.length);
    assert.ok(review.sources.every(source=>/^(crates|deploy|skills|sdk)\/[A-Za-z0-9_./@-]+:[1-9][0-9]*$/.test(source)));
    assert.match(review.applicability,/no device behavior or historical result is relabelled/);
    assert.ok(review.measurementLimit.length>40&&review.privacy.length>40);
    cases+=review.cases.length;
  }
  assert.equal(cases,45);
  for(const kr of sourceWatchKrs) {
    assert.equal(kr.contractState,'draft',kr.id);
    assert.equal(kr.target,null,kr.id);assert.equal(kr.targetState,'unset',kr.id);
  }
  assert.ok(O.byId['sdk_operation.move.result'].caseReviews.some(review=>review.id==='queued_motion_mode_2026_11_28'));
  assert.ok(O.byId['joint.elbow.goal'].caseReviews.some(review=>review.id==='queued_motion_mode_2026_11_28'));
  assert.ok(O.byId['action.wellbeing_nudges.effect'].caseReviews.some(review=>review.id==='wellbeing_timers_and_retries_2026_11_28'));
});
test('new cohort reviews preserve historical gaps and distinguish defaults software evidence and outcomes',()=>{
  const find=(review,id)=>review.cases.find(entry=>entry.id===id);
  const oldDesk=O.byId['control.settings'].caseReviews.find(review=>review.id==='spoken_desk_consent_2026_11_27');
  assert.equal(oldDesk.sourceCommit,'4c77c6e45c71e67142003a0eb003f4321e376c71');
  assert.match(find(oldDesk,'default_noticing_variant').expected,/remains absent from product/);
  assert.match(find(sourceWatchReviews.get('noticing_default_cohort_2026_11_28'),'product_default_source_change').expected,/does not prove any lamp applied it/);
  const oldPosture=O.byId['perception.activity'].caseReviews.find(review=>review.id==='posture_window_and_trigger_2026_11_27');
  assert.equal(find(oldPosture,'wire_enum_compatibility_gap').knownGap,true);
  assert.equal(find(oldPosture,'optional_agent_brief_duration_gap').knownGap,true);
  assert.match(find(sourceWatchReviews.get('posture_compatibility_2026_11_28'),'legacy_reader_input_alias').expected,/does not make an old reader accept/);
  const wellbeing=sourceWatchReviews.get('wellbeing_timers_and_retries_2026_11_28');
  assert.match(find(wellbeing,'unsaid_attempt_spacing_and_fairness').expected,/30 seconds/);
  assert.match(find(wellbeing,'unsaid_attempt_spacing_and_fairness').expected,/apart mark remains/);
  assert.match(find(wellbeing,'posture_is_not_spacing_member').expected,/no apart/);
  assert.match(find(wellbeing,'windows_and_installation_distinct').expected,/not in the product install list/);
  assert.match(find(sourceWatchReviews.get('queued_motion_mode_2026_11_28'),'notice_wait_not_latency_target').expected,/not approved physical responsiveness targets/);
  assert.match(find(sourceWatchReviews.get('offline_reminder_cache_2026_11_28'),'cleanup_count_is_lower_evidence').expected,/Zero does not prove/);
  assert.match(find(sourceWatchReviews.get('denied_capture_shutdown_2026_11_28'),'speaker_exit_still_checked').expected,/still checks and reaps/);
});
test('source defaults snapshots and software receipts cannot score the watched fleet or lamp KRs',()=>{
  const evidence=lamp('synthetic-watch',[played(4,5)],{
    reminders:{value:100,status:'ok',counts:counts(8,0)},motion:{value:100,status:'ok',counts:counts(8,0)},
    tasks:{value:100,status:'ok',counts:counts(8,0)},privacy_switch:{status:'ok'},offline:{status:'ok'}
  });
  Object.assign(evidence,{
    healthReports:{records:[{level:'ok'}]},crashReports:{records:[]},
    heartbeat:{engines:{openclaw:{installed:true,version:'PRIVATE_CANARY'}}},
    sourceDefaults:{offlineRings:true,noticing:true,bodyQueue:false},
    motionReceipt:{finished:8},ringClips:{removed:0},wellbeing:{tries:8,unsaid:0},
    taskNews:{shortNotice:8,wholeResult:null},captureStop:{clean:8}
  });
  for(const lamps of [[evidence],[evidence,lamp('unobserved')]])for(const mode of ['controlled','everyday']) {
    const result=O.evaluate(lamps,{...options,mode});
    for(const kr of sourceWatchKrs) {
      const observed=row(result,kr.id);
      assert.equal(observed.value,null,kr.id);assert.equal(observed.opportunities,0,kr.id);
      assert.equal(observed.reportingLamps,0,kr.id);assert.equal(observed.status,'no_data',kr.id);
    }
    assert.ok(!JSON.stringify(result).includes('PRIVATE_CANARY'));
  }
});
const maintenanceIds=[
  'heartbeat_product_default_2026_11_28','own_gemini_voice_route_2026_11_28',
  'own_voice_cache_recovery_2026_11_28','after_news_task_handoff_2026_11_28',
  'gateway_start_readiness_2026_11_28','held_look_rest_glance_2026_11_28',
  'reach_map_shadow_2026_11_28'
];
const maintenanceKrs=O.krs.filter(kr=>kr.caseReviews?.some(review=>maintenanceIds.includes(review.id)));
test('new settings default and software receipts cannot fabricate fleet outcomes or expose text',()=>{
  const emptyLamp=lamp('synthetic-maintenance');
  const claimed=lamp('synthetic-maintenance');
  Object.assign(claimed,{
    heartbeat:{engines:{hermes:{installed:true,version:'PRIVATE_MAINTENANCE_CANARY'}}},
    voiceKey:{checked:'works',in_use:'gemini_voice',voice:'PRIVATE_MAINTENANCE_CANARY'},
    sourceDefaults:{tasksAfterNews:true,beatEngines:true},
    voiceFallback:{own:10,lamps:0},taskNews:{forced:10,started:10},
    gateway:{started:true,allowlisted:true},look:{there:true},reachMap:{outside:0},
    healthReports:{records:[{level:'ok'}]},crashReports:{records:[]}
  });
  for(const extra of [[],[lamp('unobserved')]])for(const mode of ['controlled','everyday']) {
    const result=O.evaluate([claimed,...extra],{...options,mode});
    const baseline=O.evaluate([emptyLamp,...extra],{...options,mode});
    assert.deepEqual(result,baseline);
    for(const kr of maintenanceKrs) {
      const observed=row(result,kr.id);
      assert.equal(observed.value,null,kr.id);assert.equal(observed.reportingLamps,0,kr.id);
    }
    assert.ok(!JSON.stringify(result).includes('PRIVATE_MAINTENANCE_CANARY'));
  }
});
test('setup trial receipts cannot create measured outcomes or disclose personal evidence',()=>{
  const ids=['setup_walk_outcomes_2026_11_29','setup_face_evidence_2026_11_29'];
  const affected=O.krs.filter(kr=>kr.caseReviews?.some(review=>ids.includes(review.id)));
  const reviews=O.byId['connections.setup'].caseReviews.filter(review=>ids.includes(review.id));
  assert.deepEqual(Array.from(reviews,review=>review.id).sort(),ids.slice().sort());
  assert.equal(reviews.reduce((total,review)=>total+review.cases.length,0),16);
  assert.equal(O.krs.length,1733);
  for(const review of reviews) {
    assert.equal(review.sourceCommit,'2c1447d3ad368692498674722544259eb8d69233');
    assert.equal(review.contractState,'draft');
    assert.ok(Object.isFrozen(review)&&Object.isFrozen(review.sources)&&Object.isFrozen(review.cases));
    assert.equal(new Set(review.cases.map(entry=>entry.id)).size,review.cases.length);
    assert.ok(review.cases.every(entry=>Object.isFrozen(entry)&&['source_observed','proposed_reference'].includes(entry.basis)));
  }
  assert.ok(O.byId['perception.identity'].caseReviews.some(review=>review.id==='temporal_presence_evidence_2026_11_29'));
  const emptyLamp=lamp('synthetic-setup');
  const claimed=lamp('synthetic-setup');
  Object.assign(claimed,{
    sourceDefaults:{walkV2:true},
    onboarding:{done_at_unix_ms:begin+240000,steps_ended:[{step:'who_you_are',outcome:'done'}]},
    requiredFace:{durable:true,wholeSuccess:true,anchors:9,similarity:0.99,person:'PRIVATE_SETUP_CANARY'},
    skillReceipt:{made:'PRIVATE_SETUP_CANARY',on:true,blue:true},
    trialGeometry:{accepted:300,rejected:0}
  });
  claimed.metrics={setup:{status:'ok',value:100,counts:counts(4,0)},
    face_detection:{status:'ok',value:100},identity:{name:'PRIVATE_SETUP_CANARY',correct:300}};
  for(const extra of [[],[lamp('unobserved')]])for(const mode of ['controlled','everyday']) {
    const result=O.evaluate([claimed,...extra],{...options,mode});
    assert.deepEqual(result,O.evaluate([emptyLamp,...extra],{...options,mode}));
    for(const kr of affected) {
      const observed=row(result,kr.id);
      assert.equal(observed.value,null,kr.id);assert.equal(observed.reportingLamps,0,kr.id);
      assert.equal(observed.opportunities,0,kr.id);
    }
    assert.ok(!JSON.stringify(result).includes('PRIVATE_SETUP_CANARY'));
  }
});
test('turn wire reviews preserve prior contracts and add only three draft accounting KRs',()=>{
  const added='evaluation_signal.voice.turn_accounting';
  const prior=O.krs.filter(kr=>kr.inventoryId!==added);
  assert.equal(prior.length,1730);
  // Frozen IDs, objectives, attribution, targets, states and adapters at fb20984dbd,
  // excluding action.ask_agent, app_operation.skills.write and both retired visit-sharing actions.
  const stable=prior.map(k=>({id:k.id,objective:k.objective,inventoryId:k.inventoryId,
    sourceMetric:k.sourceMetric,target:k.target,targetState:k.targetState,contractState:k.contractState,adapter:k.adapter}))
    .sort((a,b)=>a.id<b.id?-1:a.id>b.id?1:0);
  assert.equal(createHash('sha256').update(JSON.stringify(stable)).digest('hex'),
    'f4230c45fd6d2776f30b1632e635b7110ab62a22976a7abb199d82cefe70d82c');
  const features=context.window.LampFeatures;
  assert.equal(features.sourceCommit,'fb20984dbdf39c09da929e8504a102028ddff125');
  assert.equal(features.features.length,417);
  assert.equal(features.features.find(feature=>feature.id===added).trigger,'scheduled');
  const groups=[
    ['evaluation_signal.voice.turn_record','turn_record_v2_2026_11_29',8],
    [added,'turn_accounting_v1_2026_11_29',8],
    ['evaluation_signal.turns.finished','app_turn_projection_v1_2026_11_29',4]
  ];
  for(const [inventoryId,reviewId,count] of groups) {
    const children=O.krs.filter(kr=>kr.inventoryId===inventoryId);
    assert.equal(children.length,3);
    const review=children[0].caseReviews.find(review=>review.id===reviewId);
    assert.equal(review.sourceCommit,features.sourceCommit);
    assert.equal(review.producerCommit,'7b0e689d1649ebc0f2285860baa9b9e832af77a2');
    assert.equal(review.cases.length,count);
    assert.equal(new Set(review.cases.map(entry=>entry.id)).size,count);
    assert.ok(Object.isFrozen(review)&&Object.isFrozen(review.sources)&&Object.isFrozen(review.cases));
    assert.ok(review.cases.every(entry=>Object.isFrozen(entry)&&['source_observed','proposed_reference'].includes(entry.basis)));
    for(const child of children) {
      assert.equal(child.objective,'evaluation');assert.equal(child.target,null);
      assert.equal(child.targetState,'unset');assert.equal(child.contractState,'draft');
      assert.equal(child.sourceMetric,null);assert.ok(child.caseReviews.includes(review));
    }
    assert.equal(O.krs.filter(kr=>kr.caseReviews?.includes(review)).length,3);
  }
  for(const id of ['optional_app.lamp-doctor.activation','evaluator.lamp-doctor.watch-v1.fidelity','evaluator.lamp-doctor.turns-v2.accounting']) {
    assert.equal(O.byId[id].caseReviews.length,1);
    assert.equal(O.byId[id].caseReviews[0].sourceCommit,'c89e2f50dacee2e3ad2ab9ea5853a8b67d8e5859');
  }
});
test('claimed turn records and accounting never supply scores coverage or private event content',()=>{
  const at='2026-01-01T06:00:00Z';
  const record={epoch:1,seq:1,admission:'admitted',origin:'person',terminal:'completed',
    provider_wrote:'yes',local_wrote:'no',provider_audio:'yes',settled:'yes',provider_complete:'yes',
    playback_gaps:0,clock_set:'yes',build_id:'a'.repeat(12),signals_measured:false,
    heard_wrongly:false,name_missed:false,held_then_repeated:false,heard_to_first_sound_ms:0,
    words:'PRIVATE_TURN_WIRE_CANARY'};
  const account={epoch:1,seq:1,prev_seq:0,admitted:1,finalized:1,finalized_unadmitted:0,
    unfinished:0,evicted:0,late_finish:0,last_seq:1,published:1,refused:0,bus_failed:0,
    lost_queue:0,pending:0,reason:'periodic',clean_stop:false,clock_jump:false,saturated:false};
  const patches=[{}, {pending:1,published:0}, {lost_queue:1,published:0},
    {seq:3,prev_seq:2}, {epoch:2}, {saturated:true}, {clock_jump:true},
    {clock_set:'unknown'}, {reason:'stop',clean_stop:true,unfinished:1,admitted:2}];
  for(const patch of patches)for(const extra of [[],[lamp('unobserved')]])for(const mode of ['controlled','everyday']) {
    const emptyLamp=lamp('synthetic-wire');
    const claimed={...emptyLamp,turnRecords:[record,record],turnAccounting:[account,{...account,...patch}],
      appEvents:[{ev:'turns.finished',...record}],doctorReports:[{score:10}],
      metrics:{answering:{source:'turn_record_v2',hourly:[{at,counts:counts(1,0)}]},
        answer_completion:{source:'turn_accounting_v1',hourly:[{at,counts:counts(1,0)}]}}};
    const result=O.evaluate([claimed,...extra],{...options,mode});
    assert.deepEqual(result,O.evaluate([emptyLamp,...extra],{...options,mode}));
    assert.equal(result.measuredKrs,0);assert.equal(result.coverage,0);assert.equal(result.score,null);
    assert.ok(!JSON.stringify(result).includes('PRIVATE_TURN_WIRE_CANARY'));
  }
});
process.stdout.write(`${tests} OKR aggregation checks passed; ${O.objectives.length} objectives, ${O.krs.length} KR definitions.\n`);
