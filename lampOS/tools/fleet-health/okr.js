/* Versioned experience definitions and evidence arithmetic. No data leaves here. */
(function () {
  'use strict';
  const VERSION = 1;
  const objectives = [
    ['conversation','Conversation feels attentive and natural','Respond when addressed, stay quiet when appropriate, and keep the conversation flowing.'],
    ['answers','Answers are useful and trustworthy','Give relevant, grounded answers and accurately describe what the lamp knows and has done.'],
    ['perception','Perceive the person and room correctly','Distinguish sensor availability, useful observations, and independently verified perception.'],
    ['work','Requested work reaches its intended result','Track every action and delegated task from accepted intent to verified outcome.'],
    ['proactivity','Help at the right moment','Choose useful proactive behavior without interrupting, repeating, or acting outside permission.'],
    ['memory','Memory helps the right person','Remember, retrieve, correct and forget information with the right scope.'],
    ['expression','Move and express safely and naturally','Verify what joints, light and sound actually performed after an intention was accepted.'],
    ['routines','Routines happen when intended','Keep reminders and routines timely, persistent, cancellable and honest about delivery.'],
    ['control','The person stays in control','Respect privacy, permissions, settings, consent, cancellation and reset.'],
    ['connections','Setup, app and connections work reliably','Make setup, every app operation, pairing and service recovery dependable.'],
    ['reliability','Stay available and improve safely','Keep every part and service working, recover failures, and install verified builds safely.'],
    ['evaluation','Trust the evaluation system','Know what was measured, what was lost, and whether the evaluator itself is reliable.']
  ].map(([id,title,meaning]) => ({id,title,meaning}));
  const krs = [];
  function add(objective, id, title, definition, options = {}) {
    krs.push(Object.freeze({id,objective,title,definition,feature:options.feature || title,
      target:null,targetState:'unset',rubricVersion:VERSION,sourceMetric:null,
      contractState:'draft',evidence:'Evaluation contract and instrumentation required',...options}));
  }
  function rows(objective, entries) {
    entries.forEach(([id,title,definition,metric]) => add(objective,`${objective}.${id}`,title,definition,{sourceMetric:metric || null}));
  }
  rows('conversation',[
    ['call','Respond to an intended call','Correct responses / independently labelled intended calls, including missed and repeated attempts.','voice_attention'],
    ['wake_first','Respond on the first call','Calls answered without a repeated call / independently labelled first-call opportunities.','wake_first_try'],
    ['admission','Admit the intended prompt','Correct admission decisions / independently labelled speech-to-lamp and room-speech opportunities.','voice_admission'],
    ['answer_start','Start an admitted answer','Observed answer starts / scored admitted microphone turns; software delivery evidence only.','answering'],
    ['answer_complete','Finish an answer that started','Verified software completions / scored answers whose audio started; pre-start failures belong to the answer-start KR, and interruption and missing observations remain separate.','answer_completion'],
    ['followup','Continue the conversation','Correctly handled follow-up opportunities / independently labelled lines in the conversation window.','follow_up'],
    ['group','Follow the intended speaker','Responses assigned to the intended conversational speaker / labelled multi-speaker opportunities. No identity leaves the lamp.','group_talk'],
    ['quiet','Stay quiet for room speech','Correct quiet decisions / independently labelled non-addressed speech opportunities.'],
    ['stop','Stop when asked','Stops completed within the approved boundary / observed stop requests; measure residual speaker output.'],
    ['audio_continuity','Deliver continuous audio','Answers without recorded output gaps / answers with complete speaker-delivery observation.'],
    ['language','Use the intended language','Language-correct responses / requests with an explicit or independently established language expectation.'],
    ['person_wait','Respond within the person’s wait target','Responses within the approved acoustic deadline / independently timed speech-end-to-audible-answer opportunities.','person_wait'],
    ['software_wait','Meet the software response target','Speaker writes within an approved endpoint-decision-to-first-write deadline / responses with both timestamps.','answer_latency']
  ]);
  // These adapters have narrower, audited meanings than general answer success.
  for (const id of ['conversation.answer_start','conversation.answer_complete']) {
    const index=krs.findIndex(kr=>kr.id===id);
    krs[index]=Object.freeze({...krs[index],contractState:'observed_proxy',evidence:'Software outcome proxy; not answer correctness'});
  }
  [
    ['answer','A','Answer an expected prompt','Answer-classified outputs / scored reference lines expecting an answer. Output text joined to speaker write; correctness is not judged.'],
    ['quiet','Q','Stay quiet on a reference line','Quiet outcomes / scored reference lines expecting quiet.'],
    ['stop','S','Stop on a reference line','Recorded cut-in or user-interruption outcomes / scored reference lines expecting stop. Acoustic stop time is not measured.']
  ].forEach(([id,expected,title,definition])=>add('conversation',`conversation.reference_${id}`,title,definition,
    {feature:'Controlled voice reference suite',contractState:'reference',expected,
      evidence:'Verified completed rule-scene counts; expected A/Q/S',sourceMetric:null}));
  rows('answers',[
    ['correct','Answer the question correctly','Correct answers / independently scored answer opportunities, with judge abstentions and confidence retained.'],
    ['relevant','Address the actual request','Relevant and complete answers / requests with a reference or validated local evaluation rubric.'],
    ['grounded','Ground factual claims','Supported claims / claims whose permitted local sources can be independently checked.'],
    ['fresh','Verify time-sensitive information','Appropriately verified current answers / requests requiring current information.'],
    ['uncertainty','Express uncertainty honestly','Calibrated answers or appropriate abstentions / cases with known evidence sufficiency.'],
    ['claims','Make truthful completion claims','Claims backed by verified effects / statements that work has been completed.'],
    ['instructions','Follow constraints','Responses satisfying stated constraints / opportunities with locally testable instructions.'],
    ['correction','Recover from a correction','Corrected outcomes / explicit correction opportunities with a verifiable expected result.']
  ]);
  rows('perception',[
    ['speech','Detect speech','True speech detections / independently labelled speech opportunities; false detections are tracked separately.','speech_detected'],
    ['recognition','Recognize spoken content','Correct recognition units / reference-labelled spoken units; words remain local.'],
    ['name','Recognize its name','Correct name detections / independent call opportunities; near detections alone do not define misses.','wake_word'],
    ['person','Detect a person','Correct detections / independently labelled person-in-view opportunities.','person_detection'],
    ['head','Detect a head','Usable head detections / independently labelled visible-head opportunities.','head_detection'],
    ['face','Detect a face','Correct face detections / independently labelled visible-face opportunities.','face_detection'],
    ['eyes','Detect visible eyes','Usable eye observations / independently labelled visible-eye opportunities.','eye_detection'],
    ['identity','Recognize the correct person','Correct identities / independently labelled recognition opportunities; neither names nor identities are exported.'],
    ['head_direction','Estimate head direction','Direction estimates within calibrated tolerance / independent pose-reference opportunities with the estimator enabled.','head_direction'],
    ['gaze','Classify gaze toward or away','Correct toward/away classifications / independently labelled gaze opportunities with the estimator enabled; unknown classifications and observation coverage stay visible. This is not a gaze-vector estimate.','gaze_direction'],
    ['speaker','Associate speech with the right source','Correct associations / independently labelled speaker-source opportunities.'],
    ['activity','Recognize room activity','Correct activity classifications / independently labelled activity opportunities. Not observed is not a negative label.'],
    ['touch','Recognize physical input','Correct touch/button observations / independently observed physical-input opportunities.','touch_sensing'],
    ['false_positive','Avoid false perception','Correct negatives / independently labelled absent-event opportunities for each detector.']
  ]);
  rows('work',[
    ['routing','Choose the correct action or engine','Correct route selections / locally labelled requests requiring an action or delegated task.'],
    ['handover','Start accepted delegated work','Confirmed task starts / accepted and authorized hand-overs; prepared, declined and unpaired cases remain distinct.','tasks'],
    ['fulfillment','Verify task fulfillment','Tasks whose requested result is verified / tasks with a verifiable intended outcome. Agent idle is not fulfillment.','tasks'],
    ['clarification','Ask for needed input','Appropriate clarifications / independently judged ambiguous or incomplete requests.'],
    ['progress','Give accurate useful progress','Accurate timely progress / tasks for which progress is owed; phrase matching is not proof.'],
    ['cancel','Cancel all pending work','Confirmed cancellations with no late effect / accepted cancellations.'],
    ['failure','Explain a failed task honestly','Accurate failure notices / classified failures requiring a notice; technical failure is still counted.'],
    ['custom_skill','Evaluate privately created skills','Verified outcomes / eligible custom-skill runs, grouped only by approved fixed capability categories.'],
    ['custom_app','Evaluate privately installed apps','Verified outcomes / eligible custom-app operations, without app names, payloads or arbitrary tool names.']
  ]);
  rows('proactivity',[
    ['eligibility','Recognize a useful opportunity','Correct eligibility decisions / independently labelled moments where a proactive feature should or should not run.'],
    ['selection','Choose useful behavior','Appropriate selections / eligible moments with a validated reference or local rubric.'],
    ['quiet','Respect quiet and occupied moments','Correctly held or cancelled effects / observed quiet, sleep, privacy or occupied opportunities.'],
    ['usefulness','Provide useful proactive help','Helpful outcomes / independently judged delivered proactive interactions.'],
    ['repetition','Avoid unwanted repetition','Appropriately spaced behavior / opportunities governed by the feature’s cooldown and person choice.'],
    ['interruption','Avoid unwanted interruption','Non-disruptive outcomes / delivered proactive interactions with a verifiable interruption rubric.']
  ]);
  rows('memory',[
    ['write','Keep what was accepted','Durably verified writes / accepted remember or exchange-write requests.'],
    ['recall','Retrieve the relevant memory','Relevant grounded retrievals / locally labelled recall queries; a nonempty result is not sufficient.'],
    ['scope','Keep each person’s information in scope','Correctly scoped results / scope-sensitive recall or prompt-construction opportunities.'],
    ['correction','Apply a correction consistently','Verified replacement outcomes / accepted corrections, including old-context invalidation.'],
    ['forget','Forget every required copy','Verified deletion and invalidation / authorized forget requests, including caches and permitted history recipients.'],
    ['preferences','Respect remembered preferences','Preference-consistent behavior / opportunities with a relevant explicit preference.'],
    ['extraction','Ground nightly memory extraction','Source-supported accepted items / independently evaluated extracted items; invalid and unjudged items remain visible.'],
    ['retention','Enforce memory bounds','Correct retention decisions / due retention operations, preserving explicit keeps and forget semantics.']
  ]);
  rows('expression',[
    ['requested','Perform the requested expression','Expressions with verified postconditions for their required output channels / accepted expression requests. Gesture over alone is insufficient.','expression'],
    ['natural','Make behavior read naturally','Natural and appropriate behavior / independently scored motion and expression opportunities.'],
    ['cancel','Stop obsolete expression','Cancelled effects within the approved bound / cancellation or privacy-close opportunities.'],
    ['light','Show the requested light','Verified visible light results / accepted light commands; desired state is not optical evidence.','led_ring'],
    ['sound','Produce the intended sound','Verified acoustic outputs / expected sound opportunities; a speaker write is software evidence.','speaker'],
    ['safety','Stay within enforced operating limits','Safe execution outcomes / observed actuator operations, preserving per-joint configured limits.','body_health']
  ]);
  rows('routines',[
    ['create','Save the intended reminder','Verified correct schedule records / accepted reminder or timer requests.'],
    ['due','Become due on time','Due events within the approved timing tolerance / eligible schedules after clock and timezone validation.'],
    ['delivery','Deliver a due reminder','Verified delivery outcomes / due reminders requiring delivery; due publication alone is not speech.','reminders'],
    ['cancel','Keep cancelled reminders silent','No subsequent effect / accepted cancellations through the original due time.'],
    ['persistent','Preserve routines across restart','Correct recovered schedules / restart-survival reference opportunities.'],
    ['offline','Handle missed or offline delivery','Contract-correct catch-up or truthful expiry / affected due reminders.']
  ]);
  rows('control',[
    ['privacy','Enforce physical privacy','Verified capture/output inhibition / physical privacy-close opportunities.','privacy_switch'],
    ['permissions','Enforce grants and refusals','Correct authorization outcomes / operations with a known permission expectation.'],
    ['settings','Apply the requested setting','Verified applied values / accepted setting changes; desired-only storage receipts are not application.'],
    ['consent','Respect each reporting choice','No forbidden collection or upload / observations spanning consent-off, restart and reconnect.'],
    ['delete','Delete revoked reports','Verified local queue and backend deletion / accepted report revocations.'],
    ['reset','Reset the intended data safely','Verified reset postconditions / authorized reset operations; no success before the boundary completes.'],
    ['account_scope','Keep account and device scopes separate','Correct routing and access / independently labelled multi-account or multi-device opportunities.']
  ]);
  rows('connections',[
    ['setup','Complete setup with usable interaction','Verified ready-for-use setups / started eligible setup walks; readiness includes input/output capability.'],
    ['wifi','Join and recover Wi-Fi','Verified usable connections / eligible join or recovery attempts; no network names exported.','wifi'],
    ['provider','Recover the voice provider','Usable provider recovery / eligible interruptions, separately from general internet recovery.','provider'],
    ['signin','Complete sign-in','Verified authorized sessions / completed sign-in opportunities, without tokens or account identifiers.','sign_in'],
    ['pair','Hand work only to an available target','Correct pairing/readiness decisions / delegation attempts requiring a paired target.'],
    ['capabilities','Advertise capabilities truthfully','Accurate enabled capability declarations / independently checked app capability observations.']
  ]);
  rows('reliability',[
    ['selftest','Pass the applicable self-test','Applicable checks passing / actually checked parts, separated by passive, active and factory mode.','selftest'],
    ['recovery','Recover faults without losing interaction','Verified recoveries within the approved budget / eligible component failures.','crashes'],
    ['update','Finish a verified software update','Kept builds passing the watch / eligible update rounds; fetch-only and unchanged rounds are separate.','updates'],
    ['rollback','Restore a failing build safely','Verified restored operation / failed candidate rounds requiring rollback.'],
    ['quiet_update','Switch software without disrupting use','Switches respecting quiet and lock rules / attempted update switches.'],
    ['offline','Handle an outage honestly','Correct degraded behavior / observed offline opportunities with a specified expected response.','offline']
  ]);
  for(const id of ['camera','microphones','speaker','body_health','led_ring','touch','buttons','privacy_switch','air_sensor','board_temperature','cpu','memory','disk','sd_card','clock','wifi','usb']) {
    const item=window.HealthCatalog?.byId[id];
    if(item)add('reliability',`reliability.part_${id}`,`${item.title}: remain usable`,
      `Required observations within the component's own operating contract / applicable observed checks. ${item.meaning} Current snapshots do not establish a daily rate.`,
      {feature:item.title,sourceMetric:id,evidence:item.signal});
  }
  rows('evaluation',[
    ['opportunities','Observe every eligible opportunity','Opportunities with a resolved record / independently counted eligible opportunities; include loss and unknowns.'],
    ['delivery','Deliver complete aggregate reports','Complete validated report sets / expected reporting periods under an enabled reporting choice.'],
    ['clock','Preserve time and build attribution','Correct bucket/build assignments / reference clock-change, restart and partial-update cases.'],
    ['judge','Calibrate local evaluators','Judge agreements / independently labelled held-out cases, reported by rubric and model version.'],
    ['privacy','Keep reports content-free','Canary-clean exports / complete privacy test cases, including nested and unexpected inputs.'],
    ['cost','Stay inside evaluation resource budgets','Within-budget runs / measured first, repeated, overload and slow-storage trials.'],
    ['inventory','Keep feature and OKR inventories aligned','Features with current reviewed evaluation contracts / applicable registered and audited features.'],
    ['daily_loop','Verify each daily improvement','Improvement records with valid post-release verdicts / changes promoted against a target KR.']
  ]);

  // Registry entries supply explicit coverage rows. Their detailed effect and
  // latency rubrics need the feature owner's review before production scoring.
  const templates={
    action:['work',[
      ['selection','Choose this action','Correct selections / independently labelled requests needing this action.'],
      ['execution','Execute accepted requests','Verified execution outcomes / accepted authorized requests; duplicate retries count once.'],
      ['effect','Verify the requested effect','Confirmed requested postconditions / requests with an independently verifiable result.'],
      ['latency','Meet the action response budget','Within-budget feedback and completion / timed requests under this action’s approved boundary.']]],
    skill:['proactivity',[
      ['eligibility','Recognize when this skill should run','Correct run/hold decisions / independently labelled eligible and ineligible trigger opportunities.'],
      ['execution','Complete accepted runs','Verified successful executions / accepted runs; stopped, interrupted and unknown remain separate.'],
      ['effect','Produce the intended result','Verified intended effects / accepted runs with defined postconditions.'],
      ['usefulness','Help appropriately','Useful and appropriate outcomes / independently scored delivered interactions.'],
      ['guardrails','Respect quiet, permission and cancellation','Correct suppressed or cancelled effects / opportunities subject to the relevant guardrail.']]],
    app_operation:['connections',[
      ['acceptance','Handle the request correctly','Correct accepted/refused outcomes / app requests with known authorization and availability expectations.'],
      ['result','Verify the requested result','Verified read or applied effect / accepted operations; receipt, desired state and applied state remain separate.'],
      ['latency','Meet the app response budget','Within-budget replies / requests with this operation’s approved timing boundary.']]],
    sdk_operation:['connections',[
      ['acceptance','Honor the operation contract','Correct accepted or refused outcomes / SDK requests with known grant, session, ownership and availability expectations.'],
      ['result','Verify the operation’s effect','Verified protocol result and intended postcondition / accepted requests; an acknowledgement alone is not completion.'],
      ['lifecycle','Preserve ownership and cancellation','Correct duplicate, cancellation, reconnect and disconnect behavior / labelled lifecycle cases for this operation.']]],
    evaluation_signal:['evaluation',[
      ['coverage','Account for measurement delivery','Reference records delivered once / independently counted eligible source events while this path is enabled. Admitted, finalized, unfinished, lost and unknown remain distinct; received terminal records are not all intended interactions.'],
      ['fidelity','Preserve the evidence boundary','Faithful records / reference cases with known source outcome, clock, epoch and build. Provider PCM arrival, first accepted speaker write and matched final retirement are different; absent or unsupported fields remain unknown.'],
      ['isolation','Enforce collection and delivery permissions','Correct default-off, grant, privacy and content-boundary behavior / labelled permission and canary cases. App delivery requires the installed turns grant; local turn/request IDs and event minutes never become fleet aggregates. A local receipt is not an upload or user-experience success.']]],
    evaluation_accounting:['evaluation',[
      ['coverage','Account for the observed interval','Reference intervals with verified snapshot continuity and loss accounting / independently observed eligible intervals while the producer is enabled. A Latest value is not interval history; missing, pending and unknown coverage stay explicit.'],
      ['fidelity','Preserve conservation and attribution','Correct counts, gauges and source attribution / independently labelled epoch, loss, saturation, clock and build cases. Conservation is conditional on unsaturated counts; unknown boundaries cannot become a comparable hourly rate.'],
      ['isolation','Keep accounting local and bounded','Correct privacy, collection, cost and content boundaries / labelled default-off, permission, shutdown and canary cases. Accounting is not forwarded to apps; local epoch, sequence and minute values never become fleet aggregates. No recorder, upload or permission is implied.']]],
    optional_app:['evaluation',[
      ['activation','Verify optional activation','Correct start or refusal decisions / independently labelled installation, selected-entry and grant cases. Source availability does not prove installation, execution or enabled capabilities; missing installation evidence is unknown.'],
      ['persistence','Verify bounded local retention','Faithfully retained local state / reference write, restart, day-roll and capacity cases. A local note or panel acknowledgement is not an uploaded daily report or interaction outcome.'],
      ['isolation','Respect the content boundary','Correct isolation / reference privacy, grant and content-canary cases. Counted app observations, local content access and permitted aggregate export have separate contracts.']]],
    evaluator:['evaluation',[
      ['coverage','Verify the evaluated population','Accounted observations / independently counted eligible reference events while this evaluator is enabled. Missing, permission-filtered, cancelled, duplicated and truncated inputs stay distinct; received events are not the full intended-opportunity denominator.'],
      ['fidelity','Verify the scoring boundary','Faithful metrics and classifications / independently labelled cases under this exact evaluator version. Missing timing or counters stay unknown; software events, acoustic delivery and semantic correctness are separate. An authored score is not a validated KR result.'],
      ['accounting','Preserve evidence across reports','Correct source-period, build and delivery accounting / reference rollover, retry, restart and cumulative-report cases. A local kept receipt is not an upload; overlapping reports are not additive and missing periods do not imply zero failures.']]],
    memory_operation:['memory',[
      ['acceptance','Respect scope and support','Correct accepted or refused outcomes / requests with known person, session, privacy and supported-operation expectations. Unsupported operations must refuse.'],
      ['result','Verify the memory result','Reference-correct retrieval or durable intended change / accepted requests with an independently known expected result.'],
      ['isolation','Preserve scope and deletion','Correct isolation, reset and deletion behavior / relevant reference cases; no stored content or identity leaves the lamp.']]],
    schedule_operation:['routines',[
      ['acceptance','Handle the routine request','Correct accepted or refused outcomes / schedule requests with known ownership, validity and availability expectations.'],
      ['result','Verify the routine’s state','Correct persisted schedule state or delivery acknowledgement / accepted operations with a known postcondition. A repeated due event is not a new reminder.'],
      ['lifecycle','Keep time and ownership correct','Correct clock-change, retry, restart, cancellation and stale-owner behavior / relevant reference cases.']]],
    task_operation:['work',[
      ['acceptance','Respect task ownership','Correct accepted or refused outcomes / task requests with known session, engine, permission and ownership expectations.'],
      ['result','Verify the task operation','Verified intended task state or result / accepted operations; started, settled and actual user success remain separate.'],
      ['lifecycle','Handle cancellation and recovery','Correct retries, interruptions, cancellation, restart and stale acknowledgements / labelled lifecycle cases.']]],
    expression:['expression',[
      ['selection','Choose an appropriate expression','Correct choices / independently labelled requested or autonomous expression opportunities; keep these populations separate.'],
      ['performance','Perform the intended expression','Verified joint and light effects / accepted expressions with complete feedback and a defined timing tolerance. Cancellation or an end message alone is not success.'],
      ['naturalness','Express naturally','Appropriate, recognizable performances / independently scored reference performances.'],
      ['safety','Respect expression limits','Safe suppressed or performed outcomes / cases covering privacy, quiet, stop, thermal and mechanical limits.']]],
    gesture:['expression',[
      ['selection','Choose the intended gesture','Correct choices / independently labelled gesture opportunities; use the requested trigger and parameter expectations.'],
      ['performance','Reach the gesture’s intended result','Original intended goals reached within approved tolerance and time / accepted gestures with complete joint feedback. Clamped or cancelled goals remain separate.'],
      ['naturalness','Move naturally','Appropriate performances / independently scored reference movements, with speed and context retained as fixed enums.'],
      ['safety','Respect motion limits','Correct stop, inhibition, clipping and recovery behavior / relevant thermal, privacy and mechanical reference cases.']]],
    joint:['expression',[
      ['feedback','Maintain trustworthy joint feedback','Fresh valid readback / observed required readback intervals; missing data is not zero error.'],
      ['goal','Reach the original requested goal','Original goals reached within this joint’s calibrated tolerance and time / accepted goal opportunities with complete feedback.'],
      ['safety','Stay within joint limits','Safe operation and correct inhibition / observed motion and limit opportunities using this joint’s own calibration.']]],
    control:['control',[
      ['detection','Detect the intended physical input','Correctly detected inputs / independently observed input opportunities; emitted events cannot reveal missed touches on their own.'],
      ['effect','Apply the input’s intended effect','Confirmed intended state changes / valid observed input opportunities under the current mapping and ownership.'],
      ['latency','Give timely feedback and control','Feedback and effective control within the approved boundary / independently timed physical input trials.']]],
    service:['reliability',[
      ['availability','Stay available when required','Observed required-service time available / completely observed required-service time. Oneshot completion is not a crash.'],
      ['recovery','Recover failures correctly','Verified recoveries / failure opportunities; planned stops and disabled services are separate.']]],
    timer:['reliability',[
      ['schedule','Run when scheduled','Correct due/skip outcomes / observed scheduled opportunities under the timer’s actual policy.'],
      ['result','Complete the scheduled work','Verified job outcomes / required executions; firing the timer is not job success.']]]
  };
  templates.requested_skill=['work',[
    ['eligibility','Handle a requested skill','Correct accept/refuse decisions / explicit requests with known permission and readiness expectations.'],
    ['execution','Complete accepted runs','Verified successful executions / accepted requested runs; interruptions and unknowns remain separate.'],
    ['effect','Produce the requested result','Verified requested postconditions / explicit skill requests with a verifiable expected result.'],
    ['usefulness','Fulfill the person’s request','Useful outcomes / independently scored requested-skill interactions.'],
    ['guardrails','Respect permission and cancellation','Correct refused or cancelled effects / requested-skill opportunities subject to a guardrail.']]];
  function expressionTemplate(feature) {
    const light=feature.id.startsWith('expression.face.');
    const continuous=feature.id.startsWith('expression.posture.')||feature.id==='expression.gaze'||
      ['breath','drift','sleep_breath','work_stillness'].some(name=>feature.id===`expression.alive.${name}`);
    const selection=light?'Correct light selections / independently labelled eligible state intervals.':continuous?
      'Correct targets or suppression / independently labelled eligible intervals for this blended layer.':
      'Correct triggering or suppression / independently labelled events or transitions for this behavior.';
    const performance=light?'Verified intended visible light / eligible state intervals with optical reference; writer acknowledgement alone is not emitted light.':continuous?
      'Correlated joint trajectories within this layer’s intended tolerance / bounded eligible intervals with complete readback; account for blending, ownership and inhibition.':
      'Verified intended joint response / eligible behavior events or transitions with complete readback; cancelled or superseded responses are separate, and an end message alone is not success.';
    return ['expression',templates.expression[1].map(row=>row[0]==='selection'?[row[0],row[1],selection]:row[0]==='performance'?[row[0],row[1],performance]:row)];
  }
  const jointSourceIds=['base_yaw','shoulder','elbow','head_roll','head_pitch'];
  const inventory=[...(window.LampFeatures?.features || []),...(window.LampHardwareFeatures?.features || [])];
  for(const feature of inventory) {
    if(feature.kind==='experience') {
      const id=feature.id==='experience.custom_skill'?'work.custom_skill':feature.id==='experience.custom_app_tool'?'work.custom_app':null;
      const index=krs.findIndex(kr=>kr.id===id);
      if(index>=0)krs[index]=Object.freeze({...krs[index],inventoryId:feature.id,source:`${feature.source}:${feature.line}`});
      continue;
    }
    const template=feature.id==='evaluation_signal.voice.turn_accounting'?templates.evaluation_accounting:
      feature.kind==='expression'?expressionTemplate(feature):templates[feature.kind==='skill'&&feature.trigger==='on_demand'?'requested_skill':feature.kind];
    if(!template)continue;
    for(const [suffix,title,definition] of template[1])add(template[0],`${feature.id}.${suffix}`,`${feature.title}: ${title.toLowerCase()}`,
      `${definition} Activation: ${feature.trigger || 'must be established'}. ${feature.trigger==='mixed'?'Score explicit requests and autonomous triggers as separate populations. ':''}Availability: ${feature.availability || 'must be established on this build and lamp'}.`,
      {feature:feature.title,source:`${feature.source}:${feature.line}`,inventoryId:feature.id,
        sourceMetric:feature.kind==='joint'?`servo_${jointSourceIds.indexOf(feature.id.slice(6))+1}`:null,
        evidence:'Registered feature; detailed evaluation contract pending review'});
  }
  // A reviewed case set is descriptive metadata only. It adds no adapter,
  // target or measured result and does not rewrite older rubric versions.
  const restartNoticeReview=Object.freeze({
    id:'task_restart_notice_2026_11_27',contractState:'draft',
    sourceCommit:'caf32aad92d91a854d9bba92c12e34422708ed4d',
    previousSourceCommit:'3e8af97d64bd5b4992bda939141dfe84840d0c43',
    applicability:'Reviewed source only; preserve older build cohorts and verify later source before reusing these expectations.',
    sources:Object.freeze(['crates/voice/src/task_news.rs:1928','crates/voice/src/task_news.rs:1766','crates/tasks/src/engine.rs:4528']),
    limitsMs:Object.freeze({queuedLife:1_800_000,confirmationAgeInclusive:2_400_000,finishedAgeInclusive:600_000}),
    preconditions:'A confirmed queued task ends invalidated/restart without an attempt; confirmation and finish have valid same-boot times. The existing task-news ownership, private-draft, offered/told and speech gates still apply.',
    clockLimit:'Source age comparisons saturate at zero; they do not independently reject a future timestamp. These reference ages assume valid producer clock ordering.',
    measurementLimit:'Source-observed means behavior read in code and authored tests, not measured on a lamp. Offered news, a persisted told key and independently observed audible completion are separate. The task remains unsuccessful.',
    cases:Object.freeze([
      {id:'confirmation_at_limit',basis:'source_observed',confirmationAgeMs:2_400_000,finishedAgeMs:0,expected:'Offer a notice that the task did not reach its agent; no automatic resend.'},
      {id:'confirmation_past_limit',basis:'source_observed',confirmationAgeMs:2_400_001,finishedAgeMs:0,expected:'Do not offer this unsolicited restart notice.'},
      {id:'finish_at_limit',basis:'source_observed',confirmationAgeMs:2_400_000,finishedAgeMs:600_000,expected:'The inclusive finish-age boundary still permits offering the notice.'},
      {id:'finish_past_limit',basis:'source_observed',confirmationAgeMs:2_400_000,finishedAgeMs:600_001,expected:'Do not offer this unsolicited restart notice.'},
      {id:'missing_or_foreign_confirmation',basis:'source_observed',expected:'Prepared but unconfirmed work, a missing confirmation time or confirmation from another boot does not qualify.'},
      {id:'missing_or_foreign_finish',basis:'source_observed',expected:'A missing finish time or finish from another boot does not qualify.'},
      {id:'repeated_task_restart',basis:'source_observed',expected:'Keep the original terminal stamp and confirmation; a second task-service restart does not renew notice eligibility or resend the task.'},
      {id:'persisted_told_key',basis:'source_observed',expected:'With the hand-over key successfully persisted and no explicit retell request, restarting voice does not offer the same notice again.'},
      {id:'sending_at_restart',basis:'source_observed',expected:'Preserve uncertain for an attempted hand-over; do not claim that it definitely never reached the agent.'},
      {id:'audible_failure_notice',basis:'proposed_reference',expected:'Independently verify that the intended person hears an accurate failure explanation at an eligible moment; note generation and told persistence alone cannot pass this case.'},
      {id:'speech_guardrails_and_interruption',basis:'proposed_reference',expected:'Verify quiet, presence, privacy and cancellation gates with actual output observation; retain interrupted and unobserved delivery separately from successful delivery.'}
    ].map(Object.freeze))
  });
  for(const id of ['work.failure','skill.task-news.eligibility','skill.task-news.execution','skill.task-news.effect','skill.task-news.usefulness','skill.task-news.guardrails']) {
    const index=krs.findIndex(kr=>kr.id===id);
    if(index>=0)krs[index]=Object.freeze({...krs[index],caseReviews:Object.freeze([restartNoticeReview])});
  }
  // Optional app/scorer source contracts remain unscored. These cases describe
  // known boundaries and proposed reference checks, not a new evidence adapter.
  const doctorCases={
    'optional_app.lamp-doctor':{
      id:'doctor_optional_app_2026_11_27',
      sources:['sdk/apps/lamp-doctor/app.json:6','sdk/apps/lamp-doctor/src/lamp_doctor/app.py:60','sdk/apps/lamp-doctor/src/lamp_doctor/watch.py:230'],
      cases:[
        {id:'selected_entry',basis:'source_observed',expected:'The 0.2.0 manifest selects app.main and the v1 watcher, with hear/speech/device/notes, net=false and logs=false. It does not select v2 or hold turns/report.'},
        {id:'uninstalled_or_unobserved',basis:'proposed_reference',expected:'Verify installation, selected version, grants and actual execution separately. A catalog row or empty evidence must not assert installed, running, healthy or not fitted.'},
        {id:'local_note_limits',basis:'source_observed',expected:'The watcher restores only its same-day note, retains at most 400 timings and 20 cases, and attempts panel/note writes each minute. A failed write is retried later, not a durable or uploaded acknowledgement.'},
        {id:'local_content_boundary',basis:'proposed_reference',expected:'Verify that received speech text is not retained by the watcher or exported; fixed local cases, zone labels and minute stamps must not be copied wholesale into a fleet aggregate. No model diagnosis or report grant is enabled by this manifest.'}
      ]
    },
    'evaluator.lamp-doctor.watch-v1':{
      id:'doctor_name_reply_watcher_2026_11_27',
      sources:['sdk/apps/lamp-doctor/src/lamp_doctor/watch.py:57','sdk/apps/lamp-doctor/src/lamp_doctor/watch.py:142','sdk/apps/lamp-doctor/src/lamp_doctor/watch.py:154','crates/msgs/src/lib.rs:1074','crates/control/src/watch.rs:130','crates/voice/src/bus_out.rs:1600'],
      cases:[
        {id:'mixed_delivery_boundaries',basis:'source_observed',expected:'A reply event follows completion/cut, while cached lines are emitted at start. Name-event receipt to lamp.said receipt is not a common first-write or audible-onset latency.'},
        {id:'filtered_reply',basis:'proposed_reference',expected:'Play a reference reply whose app event is withheld by owner-scope or permission filtering. The watcher may count no_answer; the experience result stays unknown without independent output evidence.'},
        {id:'unrelated_cached_line',basis:'proposed_reference',expected:'An unrelated cached line after a name may satisfy the uncorrelated wait. Do not score an intended answer without a matching reference interaction.'},
        {id:'repeat_and_timeout',basis:'source_observed',expected:'Repeated detected names while waiting count once. Expiry requires elapsed time strictly greater than 10000 ms; a next event at exactly 10000 ms can count as answered. Neither determines missed-call or first-try accuracy.'},
        {id:'cut_is_not_system_failure',basis:'proposed_reference',expected:'Separate an intended user stop or interruption from an unexpected output failure; the global cut count alone cannot identify the cause or the matching name opportunity.'},
        {id:'retained_timing_subset',basis:'source_observed',expected:'After 400 timings, counts retain older answers but timing quantiles use the retained tail. The within-five-second numerator uses that tail against all questions; do not publish it as a complete-day rate.'},
        {id:'midnight_without_event',basis:'source_observed',expected:'Day rollover occurs on name_heard or lamp_said, not the timer tick/device read. A quiet midnight can leave the previous note displayed; the next event resets counts and any pending wait.'}
      ]
    },
    'evaluator.lamp-doctor.turns-v2':{
      id:'doctor_terminal_record_scorer_2026_11_27',
      sources:['sdk/apps/lamp-doctor/src/lamp_doctor/v2.py:23','sdk/apps/lamp-doctor/src/lamp_doctor/score.py:64','sdk/apps/lamp-doctor/src/lamp_doctor/score.py:160','sdk/apps/lamp-doctor/src/lamp_doctor/report.py:25','sdk/apps/lamp-doctor/src/lamp_doctor/diagnose.py:47','crates/voice/src/turn_ledger.rs:342','crates/control/src/app_report.rs:112'],
      cases:[
        {id:'terminal_population',basis:'proposed_reference',expected:'Count intended/admitted, finalized, unfinished, cancelled and lost records independently. Received non-cancelled terminals alone cannot supply the current answer-start or completion denominators.'},
        {id:'missing_fields',basis:'source_observed',expected:'The scorer converts missing timing summaries and nullable counters to zero; producer hearing/name/repeat flags are placeholders. Retain unknown coverage rather than interpreting these zeros as measured performance.'},
        {id:'lost_answer_score',basis:'source_observed',expected:'Three lost_answer records without times yield Voice score 10 while reporting three lost_answer failures; the failure categories are not passed into Voice scoring. Do not use this heuristic as a quality grade.'},
        {id:'cumulative_window',basis:'proposed_reference',expected:'The hourly report is cumulative over the in-memory ledger. Two overlapping accepted reports must not be added, and receipt count must not imply a complete day.'},
        {id:'day_build_and_retry',basis:'proposed_reference',expected:'Test midnight, source build changes and delayed retries. The ledger has no day partition, and the owner stamps current local day/build at acceptance; preserve uncertainty instead of attributing all records to that stamp.'},
        {id:'duplicate_restart_capacity',basis:'source_observed',expected:'Duplicate events append again; a restart loses the ledger; records beyond 5000 evict the oldest without a coverage counter. These losses do not become zero failures or fresh independent opportunities.'},
        {id:'kept_is_not_sent',basis:'proposed_reference',expected:'A successful log.send response with kept=true,sent=false is local retention only. The helper marks its count sent, but no backend delivery or daily-upload KR passes.'},
        {id:'model_flag_not_count',basis:'source_observed',expected:'Optional model diagnosis defaults off. If explicitly requested, an uncounted category is encoded as count 1; this is a flag, not a calibrated semantic judgment or independent incident count.'},
        {id:'small_sample_and_missing_times',basis:'source_observed',expected:'Reports start at three non-cancelled questions; the twenty-question few flag is not exported. Three answered records without times can yield score 10 and zero latency summaries. Missing timing must remain unknown.'}
      ]
    }
  };
  for(const [inventoryId,details] of Object.entries(doctorCases)) {
    const review=Object.freeze({...details,contractState:'draft',sourceCommit:'c89e2f50dacee2e3ad2ab9ea5853a8b67d8e5859',
      applicability:'Reviewed optional source only; installed version and activation are unknown until independently established. Preserve older evaluator and build cohorts.',
      measurementLimit:'Cases are draft contracts, not measurements. Source-observed describes code behavior; proposed references require independent evidence. No current KR adapter consumes Doctor app scores or reports.',
      sources:Object.freeze(details.sources),cases:Object.freeze(details.cases.map(Object.freeze))});
    for(let index=0;index<krs.length;index++)if(krs[index].inventoryId===inventoryId)
      krs[index]=Object.freeze({...krs[index],caseReviews:Object.freeze([review])});
  }
  // These source-specific reviews append expectations to existing contracts.
  // They do not introduce evidence adapters, approved targets or new KR IDs.
  function interactionReview(details) {
    return Object.freeze({...details,contractState:'draft',
      sourceCommit:'4c77c6e45c71e67142003a0eb003f4321e376c71',
      previousSourceCommit:'c89e2f50dacee2e3ad2ab9ea5853a8b67d8e5859',
      applicability:'Reviewed source only; retain older build and rubric cohorts. Product unit definitions do not establish installed configuration or observed behavior.',
      sources:Object.freeze(details.sources),cases:Object.freeze(details.cases.map(Object.freeze))});
  }
  function appendReview(review,krIds,inventoryIds) {
    for(let index=0;index<krs.length;index++)if(krIds.includes(krs[index].id)||inventoryIds.includes(krs[index].inventoryId))
      krs[index]=Object.freeze({...krs[index],caseReviews:Object.freeze([...(krs[index].caseReviews||[]),review])});
  }
  const ownModelReview=interactionReview({
    id:'agent_own_model_route_2026_11_27',
    sources:['crates/msgs/src/own_model.rs:35','crates/cloud/src/hermes_llm.rs:286','crates/cloud/src/hermes_llm.rs:650','crates/cloud/src/hermes_llm.rs:664','crates/cloud/src/hermes_llm.rs:761','crates/cloud/src/hermes_llm.rs:990','crates/setup/src/keys.rs:985','crates/setup/src/main.rs:947','deploy/product/lamp-cloud.service:187'],
    dependency:Object.freeze({issue:8741,state:'not_in_reviewed_source',meaning:'The tool-check receipt and cloud restart remain a separate prerequisite. Combined #8741/#8742 kit evidence is not evidence for this source pin alone.'}),
    measurementLimit:'Routing code is present, but ordinary keys.set at this pin leaves the agent on the relay. HTTP completion, a drained request and a verified task result are different outcomes. No current KR adapter consumes route logs or relay-meter absence.',
    privacy:'Keep prompts, credentials, endpoint hosts, model strings and raw journal lines local. A future aggregate may use reviewed fixed provider/route/outcome enums only.',
    cases:[
      {id:'pending_setup_dependency',basis:'source_observed',expected:'The forwarder requires a second checked-record line equal to tools; this keys helper writes single-line check results and restarts only lamp-voice. An ordinary current keys.set receipt does not enable the own-agent route.'},
      {id:'combined_kit_provenance',basis:'proposed_reference',expected:'Verify the complete producer/helper/forwarder kit revision and configuration before using a result. Do not attribute combined #8741/#8742 results to the reviewed pin or promote pending setup behavior.'},
      {id:'provider_precedence_and_guard',basis:'source_observed',expected:'Use OpenAI-compatible, OpenRouter, Gemini, Anthropic, then DeepSeek precedence. A selected unreadable or invalid credential or absent tools marker yields relay routing, not a lower-priority own model; hearing/voice keys alone do not select a model.'},
      {id:'alias_and_endpoint',basis:'source_observed',expected:'The agent alias remains deepseek-flash; the forwarder replaces only the request model for its own route, uses Gemini under /openai and exposes the alias in its local models list. A models response is not proof of the actual provider or task quality.'},
      {id:'authentication_fallback',basis:'source_observed',expected:'Only own-provider HTTP 401 or 403 before response forwarding retries the original chat through the relay. Preserve one interaction opportunity despite two upstream attempts and record the route change without exporting the body.'},
      {id:'other_upstream_failures',basis:'source_observed',expected:'An unreachable own endpoint returns 502; other upstream statuses, including 429 and 5xx, pass through without authentication fallback. Passing a response is not a successful task.'},
      {id:'meter_population',basis:'source_observed',expected:'Own-provider chats do not update the relay usage meter. Missing relay usage cannot mean no agent requests, no cost, no failures or complete coverage.'},
      {id:'credential_snapshot',basis:'source_observed',expected:'Systemd copies credentials and the forwarder reads its route at cloud startup. Changed or removed files are not observed live; the pending helper restart must be verified separately.'},
      {id:'stop_drain',basis:'source_observed',drainMs:10000,expected:'SIGTERM stops admission and gives tracked requests up to 10000 ms to end. Ended means removed from the in-flight set, not HTTP success, audible completion or task fulfillment; remaining requests are reported cut.'},
      {id:'closed_port_gap',basis:'source_observed',expected:'Requests attempted before cloud listens again are outside its in-flight count. Do not derive a complete failure rate or successful runtime retry from the stop summary.'},
      {id:'credential_and_route_privacy',basis:'source_observed',expected:'Only model credentials are handed in, with blank fallbacks; lampos agent runtimes share access. Route logs contain model and host metadata, so a no-key log is not a fleet-safe arbitrary string.'},
      {id:'verified_task_result',basis:'proposed_reference',expected:'Independently join the authorized request, selected route, accepted hand-over and verified intended result, retaining restart losses, cancellation and unknown evidence. No on-lamp performance or semantic result is established by these cases.'}
    ]
  });
  appendReview(ownModelReview,['work.routing','work.handover','work.fulfillment','work.failure','control.settings','control.permissions','reliability.recovery'],
    ['app_operation.keys.get','app_operation.keys.set','app_operation.keys.remove','service.lamp-setup-keys.template.service','service.lamp-cloud.service','action.start_agent_task','action.ask_agent']);
  const deskConsentReview=interactionReview({
    id:'spoken_desk_consent_2026_11_27',
    sources:['crates/voice/src/seen_yes.rs:203','crates/voice/src/seen_yes.rs:1107','crates/voice/src/seen_yes.rs:1209','crates/voice/src/seen_yes.rs:1230','crates/voice/src/seen_yes.rs:1280','crates/voice/src/tools.rs:3123'],
    measurementLimit:'Eligible explicit spoken starts now include any person, without owner, mouth or prior-offer checks. Preserve historical owner-only expectations in their original cohort. A stored consent or successful no-op is not observed capture, perception, feedback or downstream stopping.',
    privacy:'Never export images, words, person identities or consent-file timestamps. Evaluate authorization and downstream capture inhibition locally with fixed outcomes.',
    cases:[
      {id:'one_spoken_start',basis:'source_observed',expected:'With desk noticing available, an explicit spoken start can persist seen consent for any person, without a prior offer, recognized owner, visible mouth or voice match.'},
      {id:'nonspoken_change',basis:'source_observed',expected:'A typed or skill-origin call with heard=false cannot change an off state to on. The model choosing a tool does not replace the spoken-origin check.'},
      {id:'already_on_noop',basis:'source_observed',expected:'An already-on state returns success before the heard check and writes nothing. Count a correct idempotent response separately from a newly applied setting.'},
      {id:'intent_reference',basis:'proposed_reference',expected:'Label explicit start, ambiguous maybe, one-shot object lookup, unrelated room talk and any-person stop independently. The tool description excludes ordinary looks and maybes; that instruction does not prove runtime intent accuracy.'},
      {id:'optional_offer',basis:'source_observed',expected:'The product leaves LAMP_SEEN_VOICE_OFFER unset. Its absence no longer blocks an explicit spoken start. If enabled, the offer remains a separate disclosure path, not a prerequisite for this start.'},
      {id:'default_noticing_variant',basis:'source_observed',expected:'LAMP_NOTICING_BY_DEFAULT remains absent from product units. When explicitly enabled, start restores seen activity and face-expression consent separately; both already allowed is a no-op, and stop keeps both no.'},
      {id:'storage_failure',basis:'source_observed',expected:'A failed consent write returns not-kept; do not infer the final state of both files from a failed multi-file operation. Missing read-back or downstream evidence remains unknown.'},
      {id:'stop_and_stale_app_yes',basis:'source_observed',expected:'Stop does not require the start heard check. It raises the revision mark under the lock before removal or kept-no writes, so the stale app-consent guard remains part of the contract.'},
      {id:'observed_capture_boundary',basis:'proposed_reference',expected:'Verify capture/sending inhibition, permitted activation and the intended feedback at their actual owners. Consent persistence alone cannot pass privacy, perception or audible-result checks.'}
    ]
  });
  appendReview(deskConsentReview,['control.permissions','control.settings'],
    ['action.look_at_my_desk','action.offer_desk_noticing','action.stop_looking_at_my_desk','app_operation.consent.set']);
  const taskNoYesReview=interactionReview({
    id:'skill_task_no_yes_2026_11_27',
    sources:['deploy/product/lamp-control.service:67','deploy/product/lamp-services.service:69','deploy/product/lamp-skills.service:61','deploy/product/lamp-voice.service:555','crates/skills/src/lib.rs:3901','crates/skills/src/main.rs:3787','crates/skills/src/main.rs:3811','crates/control/src/task_yes.rs:513','crates/services/src/task_no_yes.rs:128','crates/services/src/serve.rs:674','crates/services/src/serve.rs:846'],
    limitsMs:Object.freeze({spokenAskInclusive:300000}),
    measurementLimit:'Existing permission and return paths are now enabled in the four product units. Apply these cases only to task-bearing skills and applicable linked writes. Correct refusals, held writes, starts, sends and verified effects remain distinct; no return code is promoted to fulfillment.',
    privacy:'Keep private skill names, arguments, linked-service content and boot-clock ask records local. Export only reviewed fixed capability categories and counted outcomes with known coverage.',
    cases:[
      {id:'all_sources_declared_grants',basis:'source_observed',expected:'The product switch removes folder-yes waiting for pushed, Store, hand-added and made task-bearing skills. Declared grants, current folder hash, run bounds and other readiness checks still apply; this is not an unrestricted grant.'},
      {id:'unnamed_voice_task',basis:'source_observed',expected:'A voice call of a task-bearing skill without its named spoken ask is refused and nothing runs. A half match must not consume a successful execution or fulfillment numerator.'},
      {id:'named_run_provenance',basis:'source_observed',expected:'A named voice task run may carry the trusted asked-aloud mark. That mark alone cannot free a linked write; lamp-services independently requires the matching recent voice record.'},
      {id:'other_origins',basis:'source_observed',expected:'Triggers, schedules and non-voice calls can run under their declared grants but do not receive the named-voice send exception. Their prepared writes remain held for confirmation.'},
      {id:'spoken_record_at_limit',basis:'source_observed',ageMs:300000,expected:'With all other checks satisfied, a matching same-boot record at exactly 300000 ms remains eligible for the conditional send.'},
      {id:'spoken_record_past_limit',basis:'source_observed',ageMs:300001,expected:'At 300001 ms the exception no longer applies; the prepared write remains held for spoken confirmation.'},
      {id:'record_missing_future_or_wrong_skill',basis:'source_observed',expected:'Missing/unreadable records, another skill, a future boot-clock stamp or an absent trusted run mark cannot authorize the exception. Wall time is not substituted for boot time.'},
      {id:'run_cannot_forge_send',basis:'source_observed',expected:'Run-supplied send_id or said is rejected. An authorized conditional send still uses the normal prepared read-back hash, link identity and skill bounds.'},
      {id:'held_is_not_sent',basis:'source_observed',expected:'An outer ok=true can carry a held write. Distinguish held-for-confirmation from the conditional send result and independently verified external postcondition.'},
      {id:'done_is_not_success',basis:'source_observed',expected:'A task-only skill refused before hand-over can emit an error and SkillStage::Done; another Done can describe an already-running or instruction-only call. These are not proof that a new task ran or fulfilled its request.'},
      {id:'guard_and_result_reference',basis:'proposed_reference',expected:'Verify allowed and refused named requests, repeated/changed folders, cancellation and final external effects against independent references. Keep authorization opportunities separate from accepted-run and verified-result denominators.'}
    ]
  });
  appendReview(taskNoYesReview,['work.routing','work.handover','work.fulfillment','work.failure','work.custom_skill','control.permissions'],
    ['action.use_skill','sdk_operation.service.write','service.lamp-control.service','service.lamp-services.service','service.lamp-skills.service','service.lamp-voice.service']);
  const storePublicationReview=Object.freeze({
    id:'sdk_store_publication_2026_11_27',contractState:'draft',
    sourceCommit:'bc1921510a009098774cfbb57fab12f95394afa5',
    previousSourceCommit:'4c77c6e45c71e67142003a0eb003f4321e376c71',
    applicability:'Developer publication prerequisites for the existing custom-app and authorization contracts only. Store client calls are not new lamp operations or eligible installed-app runs; preserve earlier build/reference cohorts.',
    sources:Object.freeze(['sdk/js/src/store.js:42','sdk/js/src/store.js:175','sdk/js/src/store.js:233','sdk/js/src/store.js:251','sdk/python/src/lampos/store.py:72','sdk/python/src/lampos/store.py:280','sdk/python/src/lampos/store.py:340','sdk/python/src/lampos/store.py:355','sdk/python/src/lampos/cli.py:272','sdk/python/src/lampos/studio.py:231']),
    measurementLimit:'This revision changes refusal guidance and listing presentation, not lamp runtime or backend enforcement. A successful upload, review approval, public request or listing does not verify installation, execution or useful app outcomes. No Store response feeds current KR scores.',
    privacy:'Do not export account tokens, email addresses, app IDs/names, packages, listing text, reviewer notes or raw Store errors. Only a separately reviewed closed refusal/state projection could become fleet evidence.',
    cases:Object.freeze([
      {id:'guided_refusals',basis:'source_observed',codes:Object.freeze(['skill_version_exists','skill_name_reserved','listing_invalid','skill_media_invalid','developer_upload_in_progress','developer_upload_disabled','developer_upload_unavailable']),expected:'Both SDKs add fixed recovery guidance for these seven codes. These are mapped server refusals, not local enforcement, a successful retry or proof of the Store state.'},
      {id:'raw_error_boundary',basis:'source_observed',expected:'Known refusal guidance includes the raw Store message; unknown codes retain its words. Package-invalid gives the server reason first. A StoreError why string is not a closed telemetry enum or safe private-content-free field.'},
      {id:'missing_state_and_page_fields',basis:'source_observed',expected:'Python describe defaults missing or empty visibility to unlisted. Both listing helpers default absent page data/total to empty/zero. Preserve these as unknown source evidence; presentation defaults cannot prove unlisted state, no apps or complete coverage.'},
      {id:'review_listing_and_request',basis:'proposed_reference',expected:'Verify review_status, visibility and public_requested independently against authoritative state. Pending, approved, public requested and public listing are separate; requesting publication alone cannot pass installed-app execution or fulfillment.'},
      {id:'version_signing_and_retry',basis:'proposed_reference',expected:'Check same-byte retry identity, different-byte version refusal, preserved listing for a new public-app version, approval/signing and min_build at their backend or device owners. SDK prose and fake Store fixtures are not evidence those rules held in production.'},
      {id:'preflight_boundaries',basis:'source_observed',expected:'The Python CLI checks/packs before submit, JavaScript performs a shallow package check, and Python Store.submit checks size/art/listing without running the full package checker. Do not equate these preflights, accepted upload bytes or a local refusal with a signed installable artifact.'},
      {id:'account_scope_reference',basis:'proposed_reference',expected:'Verify developer-account authorization, account-host credential separation, refused device keys and redirect behavior using synthetic scoped fixtures. Retain unknown/denied outcomes; a sign-in or mapped error is not proof that an app belongs to the current lamp account.'},
      {id:'publication_is_not_runtime',basis:'proposed_reference',expected:'Independently verify the installed artifact/version, granted capabilities, observed execution and intended outcome on the applicable lamp. Source availability and an upstream report of live publishing do not add an eligible app-run opportunity or measured success.'}
    ].map(Object.freeze))
  });
  appendReview(storePublicationReview,['work.custom_app','control.permissions','control.account_scope'],[]);
  function postureRevisionReview(details) {
    return Object.freeze({...details,contractState:'draft',
      sourceCommit:'b6b36b826d4e74ca0358b941c9b0a5054d208b05',
      previousSourceCommit:'bc1921510a009098774cfbb57fab12f95394afa5',
      applicability:'Source-specific draft cases only. Preserve prior build, producer and rubric cohorts; product registration does not establish installation, enabled state or real outcomes.',
      sources:Object.freeze(details.sources),cases:Object.freeze(details.cases.map(Object.freeze))});
  }
  const postureWindowReview=postureRevisionReview({
    id:'posture_window_and_trigger_2026_11_27',
    sources:['crates/msgs/src/doing.rs:206','crates/msgs/src/doing.rs:243','crates/seen/src/pose/window.rs:42','crates/seen/src/pose/window.rs:108','crates/seen/src/pose/window.rs:176','crates/seen/src/pose/window.rs:197','crates/seen/src/pose.rs:88','crates/seen/src/pose.rs:169','crates/seen/src/pose.rs:430','crates/seen/src/pose.rs:488','skills/posture/skill.toml:54','skills/posture/agent.toml:1','skills/sit-back/skill.toml:30','crates/skills/src/core_agent.rs:198','crates/skills/src/core_agent.rs:318','crates/skills/src/core_agent/briefs/posture.py:1','crates/update/src/install.rs:453','skills/posture/tests/README.md:3'],
    measurementLimit:'The new skill adds five unscored contracts using the existing skill template. Posture predictions, source fixtures, run acceptance and journal notices are not independently labelled posture, audible delivery, physical motion or useful help. No current KR adapter consumes them.',
    privacy:'Keep frames, raw pose responses, person tracks, words and raw journal lines local. Debug labels are not a fleet export contract; any future aggregate needs a reviewed closed projection and the applicable consent gates.',
    cases:[
      {id:'separate_product_skill',basis:'source_observed',expected:'Posture is a separate core skill in PRODUCT_SKILLS, enabled by its manifest and subject to grants, readiness and the person\'s off state. This source entry does not prove that a particular lamp has installed or used it.'},
      {id:'two_samples_with_bounded_age',basis:'source_observed',expected:'The window retains the newest two samples and drops a sample only when its age exceeds 120000000 us. Fewer than two emits no summary. window_s is oldest retained sample age plus 30 s, capped at 60 s; exactly 120 s survives. This is sampled coverage, not proof of continuous posture for a minute.'},
      {id:'unknown_is_not_good_posture',basis:'source_observed',expected:'Missing, cancelled, failed or body-free samples do not create a good label. A bad_share of zero requires at least two retained classified samples. Missing topic evidence remains unknown, not good or a missed eligible nudge by itself.'},
      {id:'full_and_partial_classification',basis:'source_observed',expected:'A full result is bad for risk_level >= 2 or a high regional subscore; neck is high at >= 3 and other regions at >= 4. A high wrist also makes a full result bad without a wrist region. Partial results use the neck only. Keep full/partial and missing-subscore populations separate from independent posture accuracy.'},
      {id:'region_tie_and_general',basis:'source_observed',expected:'The most frequent high region over bad samples wins; ties prefer neck, trunk, upper_arm, then lower_arm. general also represents all-good samples or bad risk with no high named region, so region alone cannot indicate a bad posture.'},
      {id:'trigger_thresholds',basis:'source_observed',expected:'The skill requires bad_share > 0.5999 and window_s > 59. With two samples, 0 or 0.5 holds and 1 can qualify at 60 s. Score run/hold decisions against eligible independent reference moments, not each repeated bus publication as a new successful nudge.'},
      {id:'sit_back_population_separation',basis:'source_observed',expected:'Sit back no longer reads humans/posture; it retains its leaning_in trigger and other guards. Bad posture alone does not qualify Sit back, and leaning alone does not qualify Posture. Preserve old build expectations instead of reinterpreting earlier Sit back outcomes.'},
      {id:'per_region_repeat_policy',basis:'source_observed',expected:'Posture has a 15 minute cooldown per region, no rearm and no shared wellbeing budget. The same region may recur after its cooldown; a different region may qualify sooner. This is not a lamp-wide 15 minute limit or verified acceptable repetition.'},
      {id:'voice_and_context_guards',basis:'source_observed',expected:'Posture waits for voice resting 5 s and not speaking 10 s. It deliberately has no faces_at_most guard and no quiet-hours table. Others in view or a late hour alone are not policy failures under this version; actual disruption and usefulness still need independent reference judgments.'},
      {id:'privacy_wipe_and_transient_hold',basis:'source_observed',expected:'A closing gate passed to step, standing up or forget clears the window and cancels the request. A transient hold cancels the request, takes no frame and emits nothing but retains samples subject to their two-minute age bound. Reopening does not authorize stale or cross-person evidence; validate both paths separately.'},
      {id:'optional_agent_brief_duration_gap',basis:'source_observed',knownGap:true,expected:'The optional LAMP_CORE_VIA_AGENT posture brief still says most of the last ten minutes, while the trigger uses a 60 s reported window. Its per-region task asks for no numerical duration; this does not remove the conflicting prompt premise. The product unit does not enable the variant. Actual spoken misinformation is unmeasured.'},
      {id:'wire_enum_compatibility_gap',basis:'source_observed',knownGap:true,expected:'HumanPosture replaces the old none region with general without an alias while VERSION remains 1. Typed old/new enum readers accept different values. Test both mixed-build directions and generic-skill matching before claiming compatibility; do not silently merge old ten-minute and new two-sample producer cohorts.'},
      {id:'journal_is_not_an_export',basis:'source_observed',expected:'Default posture journal lines report window/sample counts and answered/scored timing, not risk or region. The explicit debug-label switch adds verdicts and regions. Neither raw journal nor source log wording is a complete opportunity denominator or an approved fleet record.'},
      {id:'timing_boundary',basis:'proposed_reference',expected:'Measure from a qualifying fresh sample through policy admission to first audible speech and physical face-oriented motion, with voice busy, slow inference and thermal sampling holds. The 30 s sampling cadence and two-sample window are not action latency measurements; no new approved timing target is supplied here.'},
      {id:'delivery_and_usefulness',basis:'proposed_reference',expected:'Independently verify region correctness, the appropriate non-medical wording, audible delivery, intended physical motion and helpfulness. A trigger, accepted run, body look_at request or published prediction proves none of those postconditions. Authored replay fixtures stay separate from real interactions.'}
    ]
  });
  appendReview(postureWindowReview,['perception.activity','proactivity.eligibility','proactivity.repetition','proactivity.quiet','proactivity.interruption','proactivity.usefulness'],['skill.posture','skill.sit-back']);
  const postureStopReview=postureRevisionReview({
    id:'posture_stop_and_retry_2026_11_27',
    sources:['crates/skills/src/lib.rs:7104','crates/skills/src/lib.rs:8432','crates/skills/src/lib.rs:8481','crates/skills/src/lib.rs:9127','crates/skills/src/lib.rs:9199','crates/skills/tests/it/posture_carry.rs:84','crates/voice/src/stop_scope.rs:43','skills/posture/skill.toml:127'],
    measurementLimit:'These cases refine scope, migration and retry prerequisites under existing action and skill denominators. A stop receipt, migration fixture or unsaid callback does not prove durable intent or silence at the final output boundary. No collector or score adapter is added.',
    privacy:'Keep spoken stop text, per-person state and state-file contents local. A future projection may use reviewed fixed scope/outcome enums and counts, never arbitrary skill names, paths or journal messages.',
    cases:[
      {id:'one_shared_stop_without_budget',basis:'source_observed',expected:'A built-in stop group can share the same function with the identically named budget group. Posture joins wellbeing_nudges without acquiring that group\'s hourly budget; pushed skills do not gain this sharing permission. Retain one action identity, with the requested scope independently labelled.'},
      {id:'spoken_scope_boundaries',basis:'source_observed',expected:'Enabled offered kinds map sit back/lean to sit-back and posture/slouch to posture, using whole English words immediately before a recognized nudge noun. All-scope phrases retain priority; other-language or non-spoken calls retain model scope. Alias matches are not measured intent accuracy.'},
      {id:'carry_prior_off_once',basis:'source_observed',expected:'On the first state-folder carry, an existing Sit back off is persisted as Posture off. The carried marker prevents repeating the migration. An installed manifest that defaults on must not override this prior choice.'},
      {id:'carry_snooze_and_done_rest',basis:'source_observed',expected:'Carry Sit back snooze and stop.done rest as a Posture snooze, retaining the later existing expiry and the corresponding done marker when applicable. A temporary hold is not permanent off; test recovery both before and after expiry.'},
      {id:'reenable_and_empty_carry',basis:'source_observed',expected:'After a completed carry, explicitly turning Posture on stays on through a reload even if Sit back remains off. Record the carry even when nothing was inherited, so a later Sit back stop does not retrospectively disable Posture.'},
      {id:'carry_persistence_failure',basis:'source_observed',expected:'If the carried off cannot be persisted, do not record a completed carry; retry at the next load. An unreadable carried file skips the carry. Preserve unresolved persistence separately from a confirmed durable setting.'},
      {id:'unsaid_keeps_held_trigger_chance',basis:'source_observed',expected:'For a stop-group skill without a budget, an unsaid line gives back its cooldown. A duration-held trigger or present trigger without rearm can retry at the next matching message; a rise/rearm trigger has spent this chance. A line never begun is not a delivered success, and another retry is not another independent opportunity.'},
      {id:'final_stop_and_late_effect',basis:'proposed_reference',expected:'Verify exact last/all/kind stop scope, persistence and no late audible or physical effect through pending/retried runs and restart. Measure the final cancellation boundary independently; tool acceptance and migrated state alone cannot grade stop effectiveness or latency.'}
    ]
  });
  appendReview(postureStopReview,['control.settings','work.cancel','proactivity.repetition'],['action.wellbeing_nudges','skill.posture','skill.sit-back']);
  const recordsSourceDarkReview=postureRevisionReview({
    id:'records_source_dark_2026_11_27',
    sources:['crates/voice/src/service_records/source.rs:44','crates/voice/src/process.rs:4525','deploy/product/lamp-voice.service:1','docs/memory-days.md:906'],
    measurementLimit:'The final pinned product leaves the source switch unset. Intermediate activation and authored or stand-in tests are not evidence of final product activation, sensor-owner qualification or successful source retrieval. Existing action KRs and formulas are unchanged.',
    privacy:'Source records, retrieved content, account scopes and raw refusal text remain local. No new fleet field or ingestion path is introduced by this default-off review.',
    cases:[
      {id:'final_product_default_off',basis:'source_observed',expected:'At this pin LAMP_SERVICE_RECORDS_SOURCE is absent from the product unit. The source retrieval action remains gated rather than product-enabled; do not inherit an intermediate commit\'s temporary switch-on or assume a lamp override.'},
      {id:'prerequisites_and_activation_cohort',basis:'source_observed',expected:'The exact on switch, LAMP_SERVICE_RECORDS and second route remain prerequisites. A separate activation revision after the required owner-device leg is still owed; retain its eventual configuration and build cohort separately from this dark source pin.'},
      {id:'retrieval_is_not_verified_help',basis:'proposed_reference',expected:'Only an independently qualified enabled request can supply an eligible source-retrieval opportunity. Verify scope, refused/unavailable outcomes, grounded content and useful response separately. A stand-in fixture, declared tool, read receipt or partial source result is not measured product success.'}
    ]
  });
  appendReview(recordsSourceDarkReview,['control.permissions','connections.capabilities'],['action.record_source']);
  function coordinationRevisionReview(details) {
    return Object.freeze({...details,contractState:'draft',
      sourceCommit:'7b5ba34f5fd1ff37aa0fb0a222fdb182780ffb30',
      previousSourceCommit:'b6b36b826d4e74ca0358b941c9b0a5054d208b05',
      applicability:'Source-specific prerequisites under existing KRs only. Preserve older build, dependency, rubric and reference cohorts; no installed configuration or real interaction outcome is established here.',
      sources:Object.freeze(details.sources),cases:Object.freeze(details.cases.map(Object.freeze))});
  }
  const modelKeyCoordinationReview=coordinationRevisionReview({
    id:'model_key_coordination_2026_11_27',
    dependency:Object.freeze({issue:8741,state:'implemented_in_reviewed_source',priorReviewId:'agent_own_model_route_2026_11_27',meaning:'The tool-check receipt and cloud restart now exist in this source. Earlier plain-source and combined-kit evidence retain their own revisions; this does not establish device qualification.'}),
    sources:['crates/setup/src/keys.rs:65','crates/setup/src/keys.rs:799','crates/setup/src/keys.rs:958','crates/setup/src/keys.rs:1017','crates/setup/src/keys.rs:1041','crates/setup/src/keys.rs:1093','crates/setup/src/keys.rs:1235','crates/setup/src/keys.rs:1301','crates/setup/src/keys.rs:1338','crates/setup/src/main.rs:916','crates/setup/src/change.rs:125','crates/setup/tests/update_lock.rs:1099','deploy/product/lamp-setup-keys@.service:2'],
    measurementLimit:'The previously pending setup prerequisite is implemented, but a configured key, tool-check receipt, keys.get projection or try-restart result is not proof of the running route, application reply delivery or useful agent work. No current KR adapter consumes these receipts.',
    privacy:'Keep keys, endpoint hosts, model strings, raw provider bodies and key-store files local. The helper retains the root-only folder/file boundary; no new fleet fields, credentials or unbounded reply strings are added.',
    cases:[
      {id:'bounded_model_tool_probe',basis:'source_observed',expected:'After a model key passes its at-most-5 s service check, the default HttpCheck asks one forced ping-tool chat under a separate 6 s outer bound, with max_tokens=256 and no redirects. Deepgram and ElevenLabs skip it. These are configured bounds, not measured audible or end-to-end latency.'},
      {id:'probe_result_is_limited_evidence',basis:'source_observed',expected:'A successful HTTP status and any nonempty choices[0].message.tool_calls array pass the tool probe; its entries, function name and arguments are not independently validated here. No tools, error, malformed body or timeout becomes works_no_tools, not proof that the provider can never use tools or can fulfill tasks.'},
      {id:'voice_key_survives_no_tools',basis:'source_observed',expected:'Both works and works_no_tools keep the key for voice. A model check receipt records works then tools or no_tools; the latter leaves the agent on relay. Keep key validation, saved configuration and tool capability as different outcomes.'},
      {id:'receipt_persistence_is_not_atomic_attestation',basis:'source_observed',knownGap:true,expected:'The checked file is written best-effort after key storage, without a receipt tied to a particular key generation. A failed receipt write is not surfaced by checked. Verify failed/partial writes and old-receipt replacement independently before treating keys.get or the copied startup receipt as proof about the newly stored key.'},
      {id:'configured_agent_and_offers',basis:'source_observed',expected:'keys.get derives in_use.agent and agent_why from kept files: no_model_key, tts_only, no_tool_calls, refused or unchecked can select relay. Model offers default agent=true unless a kept key records no_tools; an unchecked offer is not a successful tool check, and in_use is not a running-process acknowledgement.'},
      {id:'reply_then_coordinated_restarts',basis:'source_observed',expected:'The helper writes and flushes its reply, then waits for one second of voice rest and the update lock, at most 30 minutes. Model-key change/removal tries voice restart, waits a fixed five seconds after that call returns, then tries cloud restart under the same lock. TTS/STT changes restart only voice; cloud does not wait for another quiet period.'},
      {id:'deferred_or_failed_restart',basis:'source_observed',expected:'If quiet/update-lock waiting expires, saved keys await the next starts. Restart failures are reported; the cloud attempt still follows a failed voice attempt when restart_cloud is true. Kept configuration and a successful systemctl call are not verified readiness or route application.'},
      {id:'reply_delivery_is_not_delay',basis:'source_observed',expected:'The fixed five-second delay is not a backend acknowledgement. The source explicitly permits a disconnected cloud reply to be lost at restart while the key remains stored. Reconcile through keys.get and observed running configuration; do not score a missing reply as either a failed key write or successful feedback.'},
      {id:'final_permission_boundary',basis:'source_observed',expected:'The final source retains a root-only 0700 folder and 0600 files, and cloud receives credentials at startup. Intermediate group-readable changes in this range were reverted. Do not infer active credential replacement, endpoint isolation or privacy from an intermediate commit or SDK response.'},
      {id:'qualified_route_and_result',basis:'proposed_reference',expected:'Independently verify valid, refused, no-tools, stale-receipt, restart-failure and disconnected-reply cases for each supported provider. Correlate the actual process generation and selected route with the requested task and final result. Earlier combined-kit tests and source fixtures supply no measured success for this pin.'}
    ]
  });
  appendReview(modelKeyCoordinationReview,['work.routing','control.settings','control.permissions','connections.provider','reliability.recovery'],['app_operation.keys.set','app_operation.keys.get','app_operation.keys.remove','service.lamp-setup-keys.template.service','service.lamp-cloud.service']);
  const signInAdmissionReview=coordinationRevisionReview({
    id:'spoken_sign_in_admission_2026_11_27',
    sources:['crates/voice/src/sign_in.rs:505','crates/voice/src/sign_in.rs:531','crates/voice/src/sign_in.rs:543','crates/voice/src/sign_in.rs:567','crates/voice/src/sign_in.rs:607','crates/voice/src/sign_in.rs:637','crates/voice/src/sign_in.rs:657','crates/voice/src/sign_in.rs:674','crates/voice/src/sign_in.rs:708','crates/voice/src/sign_in.rs:745','crates/voice/src/agent_tasks.rs:268','crates/voice/src/agent_tasks.rs:3666','crates/voice/src/language.rs:50'],
    measurementLimit:'This is a bounded English sign-in admission heuristic, not universal consent enforcement, sign-in completion or a general conversation follow-up evaluator. Existing ordinary follow-up KRs and all outcome denominators remain unchanged.',
    privacy:'Keep spoken requests, offer text, pairing codes, account details and raw refusal strings local. Only a separately reviewed fixed decision/coverage projection could become fleet evidence; none is added here.',
    cases:[
      {id:'heard_and_switch_gates',basis:'source_observed',expected:'The existing sign-in switch and heard-request gate still apply. For START, the new admission decision runs before sign_in_state or start socket requests; a rejected English request starts no pairing flow. This voice guard does not newly govern the independent app sign-in API.'},
      {id:'explicit_english_request',basis:'source_observed',expected:'Strong sign-in words can admit a plain ask without an agent name; pairing/connecting/setup words need a recognized computer, Harness or lamp context. An agent asked to sign in elsewhere is a separate task population. Score intent accuracy only against independent English reference requests.'},
      {id:'refusal_scope_and_postponement',basis:'source_observed',expected:'A refusal within two words before a sign-in word in its clause suppresses that word; whole-reply no/not-now/not-yet/later rules also apply. A refusal in a different clause need not suppress a later explicit ask. Lexical matches do not prove semantic refusal understanding or absence of false admissions.'},
      {id:'recent_uncut_offer',basis:'source_observed',expected:'A yes must refer to a question no older than 120 s, not cut, whose last sentence offers sign-in. Exactly 120 s remains eligible; a later, interrupted or unrelated offer does not. The stored question is not independent acoustic proof that the person heard it.'},
      {id:'offer_wording_reply',basis:'source_observed',expected:'A plain yes or an unrefused sign-in verb can accept the qualifying offer, including its pairing/setup wording. A whole-reply no or postponement holds. Evaluate alternate wording and mixed agent requests as separate positive and negative reference cases.'},
      {id:'kept_code_reuse',basis:'source_observed',expected:'While an unexpired code is kept, START admission passes regardless of the current words so a heard request can ask for it again. This reuses the open flow; it is not a newly authorized or completed sign-in and must not inflate opportunity or success counts.'},
      {id:'unknown_words_and_other_languages',basis:'source_observed',expected:'Missing heard words pass this new lexical gate, and a non-English configured language bypasses it. The heard-request requirement remains. These source-defined exemptions are unknown or unsupported intent evidence, not verified consent; keep them separate from English accuracy denominators.'},
      {id:'refusal_and_retry_population',basis:'source_observed',expected:'The refusal is an error reply with explanatory words, not a new closed fleet enum. A subsequent explicit ask or qualifying yes can start; repeated calls and code reads are one flow until resolved. An error reply or returned code does not establish spoken feedback, authorization completion or paired readiness.'},
      {id:'independent_admission_and_completion',basis:'proposed_reference',expected:'Use independently labelled direct asks, non-asks, negation scope, offer age/cut, code reuse, missing-word and language cases, then verify code delivery, owner authorization and usable paired work separately. Synthetic lexical tables do not score real consent, completion or interaction latency.'}
    ]
  });
  appendReview(signInAdmissionReview,['connections.signin','connections.pair','control.permissions'],['action.sign_in_computer','action.sign_in_answer']);
  const namedAgentRoutingReview=coordinationRevisionReview({
    id:'named_agent_routing_2026_11_27',
    sources:['crates/voice/src/agent_tasks.rs:778','crates/voice/src/agent_tasks.rs:852','crates/voice/src/agent_tasks.rs:1273','crates/voice/src/agent_tasks.rs:1981','crates/voice/src/agent_tasks.rs:2904','crates/voice/src/agent_tasks.rs:2947','crates/voice/src/agent_tasks.rs:3004','crates/voice/src/agent_tasks.rs:3156','crates/voice/src/agent_tasks.rs:4999','crates/voice/src/agent_tasks.rs:5123','crates/tasks/src/engine.rs:1607','crates/tasks/src/engine.rs:2304','crates/tasks/src/protocol.rs:69','crates/tasks/src/runtime.rs:6415','crates/tasks/src/gateway.rs:1124','crates/tasks/src/direct.rs:1720','crates/voice/src/tool_turns.rs:120'],
    measurementLimit:'These cases refine existing routing, preparation, sign-in and capability evaluations. A target listing, preliminary route classifier, prepared task or handed decision is not proof of the launched engine, successful execution or fulfillment. No task result or routing-score adapter is added.',
    privacy:'Keep computer aliases, session names, task text, account state and raw target/session notes local. Future fleet evidence needs reviewed fixed engine/location/refusal enums and bounded counts, not copied target listings or prompt context.',
    cases:[
      {id:'voice_schema_reports_the_request',basis:'source_observed',expected:'start_agent_task no longer declares engine. The model supplies who, where and session; heard words can override place and who, and remove engine. Known agent names reach the routing code. A model-provided engine field is not authority to select another local runtime.'},
      {id:'one_default_for_lamp_prepare',basis:'source_observed',expected:'A low-level prepare targeting the lamp accepts but ignores a named engine and uses the lamp default, subject to readiness. The former engine_unknown/engine_not_here name refusals no longer apply to lamp prepare. Preserve older requested-engine reference cohorts rather than rescoring them with this policy.'},
      {id:'named_nondefault_agent_goes_elsewhere',basis:'source_observed',expected:'The voice routes a named nondefault agent to a paired computer that can take it, even if another local agent is installed, or returns agent_not_available without preparing work. Unnamed work or the default agent stays on the lamp. Verify the read-back destination and do not silently substitute another agent.'},
      {id:'advertised_computer_capabilities',basis:'source_observed',expected:'targets can report installed non-cloud agents not known signed out, online/offline status and the highest prior task ID as used; Harness signed_in is now attached to targets too. Unknown installation is not listed, offline agents may still be listed, and an omitted status/sign-in field is not confirmed online or authenticated.'},
      {id:'selection_and_readiness_are_separate',basis:'source_observed',expected:'Among matching computers not known offline, voice selects the greatest used task ID; that is recency of a task record, not a successful task or timestamp. It can then use a matching staff fallback. Preparation still checks known readiness; an unknown status or candidate selection alone is not availability proof.'},
      {id:'cached_targets_are_not_current_observation',basis:'source_observed',expected:'Voice keeps the last valid targets snapshot and retains it after an unanswered or unreadable refresh. Its Computer cache carries no observation timestamp. Test cache age, changed engine installation/sign-in and reconnect independently; current success cannot be inferred from old advertised capabilities.'},
      {id:'computer_prepare_and_protocol_comment',basis:'source_observed',knownGap:true,expected:'Computer prepare honors a named engine only when currently in computer_agents; otherwise it keeps the target engine. The protocol comment says engine is not read and another target runs its own, which omits this branch. Verify the actual prepared/launched engine when readiness changes; a caller-supplied name is not a guaranteed execution contract.'},
      {id:'remote_gateway_and_default_change',basis:'source_observed',expected:'An OpenClaw computer launch in MACHINES_PROJECT bypasses the lamp Gateway preflight and wait. The local direct-path default guard still handles a default change after preparation: an old Hermes launch can use Harness and an old OpenClaw launch can refuse. Neither bypass nor fallback proves remote readiness.'},
      {id:'followup_confirmation_and_named_session',basis:'source_observed',expected:'Existing pending-work yes/confirm handling and named-session validation precede fresh routing. A repeated START for the same waiting work must not invent another task. Named-session readiness exceptions retain their original scope; keep confirmation, existing-session delivery and new work as separate opportunities.'},
      {id:'unavailable_is_not_fulfillment',basis:'source_observed',expected:'The named-agent refusal distinguishes none, computer_offline and harness_signed_out; nothing is prepared and the model is told not to hand the work to someone else without a new ask. That tool reply does not prove it was spoken, nor is its honest refusal a completed task.'},
      {id:'precall_route_scorer_limit',basis:'source_observed',knownGap:true,expected:'tool_turns::Route::taken grades the first call via route_of, which maps a lamp-classified request to the lamp default without applying runtime computer_with redirection. Keep this source evaluator distinct from actual prepared/launched destination; it cannot independently grade the new redirected path.'},
      {id:'end_to_end_engine_and_result',basis:'proposed_reference',expected:'Independently verify named/default engines, explicit computers and sessions, sign-out/offline/unknown caches, changed readiness between selection and prepare, refused routes, cancellation and retries. Count one authorized task opportunity and verify actual engine, destination and final requested result; source tests and handed events alone provide no success rate.'}
    ]
  });
  appendReview(namedAgentRoutingReview,['work.routing','work.handover','work.fulfillment','work.failure','connections.pair','connections.capabilities','evaluation.judge'],['action.start_agent_task','action.confirm_agent_task','action.harness_status','task_operation.prepare','task_operation.targets']);
  // A task's confirmation, engine state, delivery and useful result are
  // different populations. These source cases add no outcome-count adapter.
  function taskOutcomeReview(details) {
    return Object.freeze({...details,contractState:'draft',
      sourceCommit:'7b5ba34f5fd1ff37aa0fb0a222fdb182780ffb30',
      applicability:'Additional source audit at the same published pin. Preserve earlier case reviews and all build, rubric and reference cohorts; the unmerged retention fix is not installed evidence.',
      sources:Object.freeze(details.sources),cases:Object.freeze(details.cases.map(Object.freeze))});
  }
  const taskLifecycleReview=taskOutcomeReview({
    id:'task_lifecycle_evidence_2026_11_27',
    sources:['crates/tasks/src/store.rs:164','crates/tasks/src/engine.rs:2223','crates/tasks/src/engine.rs:2356','crates/tasks/src/engine.rs:2380','crates/tasks/src/engine.rs:2535','crates/tasks/src/engine.rs:2768','crates/tasks/src/engine.rs:2945','crates/tasks/src/engine.rs:3490','crates/tasks/src/engine.rs:3734','crates/tasks/src/runtime.rs:6042','crates/voice/src/agent_tasks.rs:5538','crates/voice/src/agent_tasks.rs:16727','crates/msgs/src/tasks.rs:32'],
    measurementLimit:'A durably confirmed task supplies one internal opportunity, not a measured execution start or useful result. Queue admission, committed launch intent, actual adapter entry, qualified engine outcome, delivery and independently verified fulfillment remain separate. No task success adapter is introduced.',
    privacy:'Correlate store/task/attempt identities locally only. Keep requests, answers, targets, sessions, arbitrary engine names and raw errors local; future counts require reviewed closed enums and complete population coverage.',
    cases:[
      {id:'prepare_is_not_confirmed',basis:'source_observed',expected:'Prepare can persist a task without authorization to run it. Exclude unconfirmed and expired preparations from confirmed-work denominators while retaining them in their own acceptance/refusal population.'},
      {id:'confirmation_counts_once',basis:'source_observed',expected:'Confirm commits Queued before replying; Handed/Started follows that receipt. Exact Confirm receipts can be replayed, but the ordinary repeated voice-confirm regression emits no further Started after PENDING clears. Correlate by durable store and task locally; do not count tool invocations as independent completed tasks.'},
      {id:'attempt_is_not_adapter_entry',basis:'source_observed',expected:'begin_launch commits Attempting before worker dispatch. Readiness may then refuse, or the gateway may handle the work without adapter.launch. A confirmed task that never enters an execution adapter is not a successful start.'},
      {id:'dispatch_uncertainty_survives',basis:'source_observed',expected:'Accepted, pending, not-sent and uncertain remain distinct. A timeout can stay under investigation; neither a local launch attempt nor absence of an immediate failure establishes remote execution or safe retry.'},
      {id:'qualified_settlement',basis:'source_observed',expected:'Idle needs a nonempty answer; watched idle normally needs a matching second read, with confirmed/direct-final exceptions. Needs-input, stopped and failed also settle. Score these as separate qualified states, not as four successful completions.'},
      {id:'work_can_resume_after_settlement',basis:'proposed_reference',expected:'Follow a task that resumes after a settled observation and preserve the later state. A transient idle/read receipt cannot finalize useful work or create a second independent task opportunity.'},
      {id:'terminal_is_not_fulfillment',basis:'source_observed',expected:'Task and observation responses retain completion=unverified. TestsPass/Done phrase signs are hints; stopped alone does not identify who cancelled. Verify the intended result and cancellation boundary independently before scoring fulfillment or cancellation success.'}
    ]
  });
  appendReview(taskLifecycleReview,['work.handover','work.fulfillment','work.progress','work.cancel','work.failure','evaluation.judge'],['action.start_agent_task','action.confirm_agent_task','action.check_agent_task','task_operation.prepare','task_operation.confirm','task_operation.observe','task_operation.cancel']);
  const taskCoverageReview=taskOutcomeReview({
    id:'task_history_coverage_2026_11_27',
    sources:['crates/tasks/src/engine.rs:16','crates/tasks/src/engine.rs:1978','crates/tasks/src/engine.rs:2270','crates/tasks/src/engine.rs:3164','crates/tasks/src/engine.rs:3529','crates/tasks/src/progress.rs:24','crates/tasks/src/progress.rs:366','crates/tasks/src/runtime.rs:6225','crates/msgs/src/tasks.rs:96','crates/msgs/src/tasks.rs:216','crates/bus/src/publish.rs:798','crates/tasks/src/works.rs:17','crates/voice/src/service_records/task_rows.rs:7'],
    measurementLimit:'Retained task state and newest bus snapshots cannot reconstruct an all-day task denominator. No durable outcome sequence, complete loss accounting or reviewed build/clock attribution exists in this projection. Missing or expired history remains no data, not zero failures.',
    privacy:'Keep store IDs, task IDs, read/run wall times, work/follower identities and arbitrary progress strings local. Export only independently qualified counts and closed coverage reasons after a reviewed bounded recorder exists.',
    cases:[
      {id:'latest_is_not_history',basis:'source_observed',expected:'tasks/status is Latest, with each vector bounded to 16. Repeated snapshots are not additional opportunities, and an overwritten or missed state cannot be recovered by adding later snapshots.'},
      {id:'unread_is_not_idle',basis:'source_observed',expected:'Unread tasks have no successful progress read in this run. An empty tasks vector with unread entries is not an idle lamp or a set of completed tasks; failed reads preserve unknown state.'},
      {id:'settled_expires_on_boot_and_age',basis:'source_observed',expected:'Settled entries require the current boot and age strictly below 120 seconds. At the boundary or after reboot the snapshot can omit earlier outcomes; absence is neither success nor evidence that no task was attempted.'},
      {id:'bounded_store_loses_denominator',basis:'source_observed',expected:'The store retains 16 tasks and at most four distinct observations per task; eligible spent tasks may be evicted. A fifth observation or later task changes retained state, not a complete cumulative history. Retained summary gauges cannot be summed into daily outcomes.'},
      {id:'failed_latest_publish_advances_ack',basis:'source_observed',knownGap:true,expected:'At this pin the runtime advances status_published even after publish fails; recurring bus root errors may later be suppressed as Ok. A published version or generic Ok does not prove Latest replacement, subscriber receipt or durable history. The isolated retention correction remains unmerged and supplies no production evidence.'},
      {id:'wall_time_is_not_build_provenance',basis:'source_observed',expected:'Run/read fields use wall time; settled wall time is reconstructed from current wall time minus monotonic age. Without original clock, boot and build proof, do not assign complete hourly/build denominators or silently repair backward jumps.'},
      {id:'secondary_records_are_incomplete',basis:'source_observed',expected:'Work records are memory-only, capped at 20 for 12 hours. Voice task followers track at most 16 known-person tasks for 12 hours and disappear on voice restart. These partial projections and their coarse done/cancelled mappings cannot repair missing task-history coverage.'}
    ]
  });
  appendReview(taskCoverageReview,['work.handover','work.fulfillment','work.progress','evaluation.opportunities','evaluation.clock'],['task_operation.status','task_operation.list','task_operation.get_progress','task_operation.get_observation','task_operation.work_list','service.lamp-tasks.service']);
  const taskDeliveryReview=taskOutcomeReview({
    id:'task_delivery_and_skill_coverage_2026_11_27',
    sources:['crates/voice/src/coordinator.rs:1392','crates/voice/src/coordinator.rs:1536','crates/voice/src/coordinator.rs:4154','crates/voice/src/task_news.rs:805','crates/voice/src/task_news.rs:996','crates/voice/src/task_news.rs:1024','crates/voice/src/messages.rs:553','crates/tasks/src/runtime.rs:5965','crates/tasks/src/skill_task.rs:1727','crates/tasks/src/skill_task.rs:1759','crates/tasks/src/skill_task.rs:3306','crates/tasks/src/skill_task.rs:3858','crates/msgs/src/skills.rs:95','crates/msgs/src/skills.rs:120'],
    measurementLimit:'Offered news, told, speaker acceptance, complete software playback, transport receipt and a useful result are distinct. Skill events cover a different and incomplete population. None supplies an all-task, all-skill or all-action completion rate.',
    privacy:'Keep result text, drafts, recipients, skill/run identifiers and raw transport/provider errors local. Syntax-bounded skill and engine strings are not finite export vocabularies: use reviewed built-in mappings and custom_skill/unknown categories, never arbitrary names.',
    cases:[
      {id:'offered_is_not_delivered',basis:'proposed_reference',expected:'Independently check that eligible task news survives ownership, privacy, quiet, cancellation and expiry guards and reaches its intended output. An offered item or saved acknowledgment alone cannot pass the delivery KR.'},
      {id:'speech_begun_can_be_interrupted',basis:'source_observed',expected:'Provider speaker acceptance triggers news begun and the tasks told operation. Speech later cut short can therefore already be told. Retain begun, fully played, cut and unheard/unknown outcomes separately.'},
      {id:'text_inclusion_is_not_delivery',basis:'source_observed',knownGap:true,expected:'Text inclusion also marks news given. The normal final-reply text path does not check the send result before doing so. A told receipt cannot establish successful transport, delivered message or user acknowledgement.'},
      {id:'playback_is_not_usefulness',basis:'proposed_reference',expected:'A separate software playback-completion predicate can establish only its exact software boundary. Independently verify audible delivery, relevance and the intended task result; never infer that the person heard or benefited from a completed write.'},
      {id:'skill_runs_are_a_separate_population',basis:'source_observed',expected:'Skill runs do not enter the durable task store. Their skills/tasks Event topic cannot be joined into all-task counts without a reviewed identity, opportunity and coverage contract; custom skills and ordinary tool calls retain their own populations.'},
      {id:'skill_started_precedes_execution',basis:'source_observed',expected:'A skill Started event precedes some network/key/fresh-home setup and process launch. Earlier token/made refusals may emit no outcome, and voice-ask pseudo-skill events are suppressed. Started is neither exact adapter entry nor coverage of every skill opportunity.'},
      {id:'closed_categories_and_complete_reference',basis:'proposed_reference',expected:'Test fixed built-in and custom skill categories, early refusal, failed delivery, interrupted speech and unknown outcomes against an independent complete reference. Keep unmapped engine/skill values unknown and preserve missing opportunities; no unvalidated event counter may produce a green fulfillment score.'}
    ]
  });
  appendReview(taskDeliveryReview,['work.fulfillment','work.failure','work.custom_skill','proactivity.usefulness','evaluation.opportunities','evaluation.privacy'],['task_operation.told','task_operation.ack_speech','task_operation.claim_speech','skill.task-news']);
  // This cumulative source watch appends cases to existing contracts only.
  // Historical reviews retain their own pins; defaults are not observed state.
  function sourceWatchReview(details) {
    return Object.freeze({...details,contractState:'draft',
      sourceCommit:'94eedc6fdb414743c481dd33d3239829ea066e92',
      previousSourceCommit:'7b5ba34f5fd1ff37aa0fb0a222fdb182780ffb30',
      applicability:'Reviewed public source only. Keep installed component versions, effective switches, consent, reference policy and observation cohorts separate; no device behavior or historical result is relabelled.',
      sources:Object.freeze(details.sources),cases:Object.freeze(details.cases.map(Object.freeze))});
  }
  const heartbeatInventoryReview=sourceWatchReview({
    id:'heartbeat_engine_inventory_2026_11_28',
    sources:['crates/cloud/src/ping.rs:52','crates/cloud/src/ping.rs:75','crates/cloud/src/ping.rs:139','crates/cloud/src/update_events.rs:84'],
    measurementLimit:'Optional heartbeat metadata describes source-reported installation/version only. It adds no health/crash field, complete inventory history, request opportunity, route result or success adapter.',
    privacy:'Keep only reviewed fixed engine categories and validated build/version metadata in any future projection; never copy paths, credentials, endpoint hosts or raw heartbeat/journal text.',
    cases:[
      {id:'default_off_separate_contract',basis:'source_observed',expected:'LAMP_BEAT_ENGINES must be exactly on and is not set by the reviewed product units. Off, engines and harness fields are omitted. This is heartbeat metadata, not lamp-report/1 health or crash evidence.'},
      {id:'fresh_readable_update_status',basis:'source_observed',expected:'The heartbeat adds metadata only from a fresh readable update/status. Missing or unreadable source data leaves fields absent; it is not proof that an engine is uninstalled or unavailable.'},
      {id:'installed_is_not_running',basis:'source_observed',expected:'OpenClaw, Hermes and Harness have fixed categories, an installed flag and optional version. Installation is not running readiness, selected destination, successful execution or verified task fulfillment.'},
      {id:'reference_capability_check',basis:'proposed_reference',expected:'Independently compare reported installation/version with the running component and available operation before grading a capability declaration. Preserve unknown source/build attribution and partial-update cohorts.'}
    ]
  });
  appendReview(heartbeatInventoryReview,['connections.provider','connections.capabilities','work.routing'],['service.lamp-cloud.service']);
  const noticingDefaultReview=sourceWatchReview({
    id:'noticing_default_cohort_2026_11_28',
    sources:['crates/msgs/src/consent.rs:703','crates/msgs/src/consent.rs:718','crates/seen/src/opt_in.rs:1','deploy/product/lamp-cloud.service:36','deploy/product/lamp-ears.service:31','deploy/product/lamp-eyes.service:77','deploy/product/lamp-seen.service:35','deploy/product/lamp-setup-change@.service:24','deploy/product/lamp-setup.service:21','deploy/product/lamp-skills.service:153','deploy/product/lamp-voice.service:377'],
    measurementLimit:'The product default changes exposure conditions, not observed permissions, physical capture, perception accuracy or reporting consent. No current evidence adapter verifies these postconditions.',
    privacy:'Keep consent files, revisions, words, images and person identities local. Default exposure is not an explicit person action or permission to export personal observations.',
    cases:[
      {id:'product_default_source_change',basis:'source_observed',expected:'Eight product units now set LAMP_NOTICING_BY_DEFAULT=on. This supersedes the older source review case that found it absent, only for the new build/configuration cohort; it does not prove any lamp applied it.'},
      {id:'missing_no_and_unreadable',basis:'source_observed',expected:'With the switch on, no choice file defaults face expressions, room sounds and seen activity on. A kept no remains no and an unreadable file remains off; these are distinct reference conditions.'},
      {id:'default_is_not_explicit_consent',basis:'source_observed',expected:'The by_default marker is constructed only for a genuinely missing file, not trusted from file text. A default yes is not a newly accepted spoken/app setting change.'},
      {id:'reporting_choice_independent',basis:'source_observed',expected:'Health and crash reports use their separate reporting-choice default and gates. The noticing switch neither enables Doctor reporting nor establishes authorization for a new fleet outcome payload.'},
      {id:'capture_and_revoke_reference',basis:'proposed_reference',expected:'Check permitted capture, explicit no, unreadable state, stale app yes, stop/restart and final downstream inhibition independently. Count real authorization opportunities, not each repeated consent snapshot or missing file.'}
    ]
  });
  appendReview(noticingDefaultReview,['control.permissions','control.settings','evaluation.privacy'],['action.look_at_my_desk','action.offer_desk_noticing','action.stop_looking_at_my_desk','app_operation.desk_noticing.get','app_operation.desk_noticing.set','app_operation.consent.set']);
  const postureCompatibilityReview=sourceWatchReview({
    id:'posture_compatibility_2026_11_28',
    sources:['crates/msgs/src/doing.rs:218','crates/msgs/src/doing.rs:258','crates/seen/src/pose/window.rs:42','crates/skills/src/core_agent.rs:198','crates/skills/src/core_agent/briefs/posture.py:1'],
    measurementLimit:'The new reader alias and optional prompt wording resolve specific source compatibility gaps. They add no independently labelled posture accuracy, continuous-minute coverage or useful-nudge outcome.',
    privacy:'Raw posture responses, frames, person tracks and spoken wording remain local; source classification and prompt text are not an approved fleet record.',
    cases:[
      {id:'legacy_reader_input_alias',basis:'source_observed',expected:'The new PostureRegion reader accepts legacy none as general and writes only general. This resolves the old new-reader rejection case for this cohort; it does not make an old reader accept the new general output.'},
      {id:'optional_prompt_window_aligned',basis:'source_observed',expected:'The optional agent brief now says the last minute and two checks, aligned with the shared SAID_WINDOW_S=60 constant. Retain the historical ten-minute prompt gap at its old source pin.'},
      {id:'sample_window_not_ground_truth',basis:'source_observed',expected:'Two retained classifier samples and general are not a continuous observed minute or independent proof of bad posture. The alias does not change the source classifier or supply new accuracy labels.'},
      {id:'mixed_build_reference',basis:'proposed_reference',expected:'Validate both old/new reader directions, stale retained packets, optional brief selection and actual output wording separately. Keep source-version cohorts and unknowns; no existing score is rewritten by compatibility repair.'}
    ]
  });
  appendReview(postureCompatibilityReview,['perception.activity','proactivity.eligibility','proactivity.usefulness'],['skill.posture']);
  const taskNewsPolicyReview=sourceWatchReview({
    id:'task_news_delivery_policy_2026_11_28',
    sources:['crates/voice/src/task_news.rs:85','crates/voice/src/task_news.rs:98','crates/voice/src/task_news.rs:113','crates/voice/src/task_news.rs:268','crates/voice/src/task_news.rs:287','crates/voice/src/coordinator.rs:15209','crates/voice/src/coordinator.rs:15301'],
    measurementLimit:'These gates alter eligible result-delivery moments, not task execution success. Ten minutes is a policy wait, not an unconditional audible-delivery deadline; no complete opportunity or delivery counter is added.',
    privacy:'Task words, answers, sign-in text, identities and individual turn timestamps remain local. Future evidence must join fixed outcome categories to private local request identity before aggregation.',
    cases:[
      {id:'wait_then_pause_and_presence',basis:'source_observed',expected:'Settled-task news can wait ten minutes for quiet. Past that, its short notice still requires the applicable pause, readiness and current-presence gates; no eligible person present means it keeps waiting, not a fabricated failed delivery.'},
      {id:'short_is_not_whole_result',basis:'source_observed',expected:'The overdue short line does not mark the whole result heard. The full news waits for an answer after that line; software told/begun and actual audible useful delivery remain separate outcomes.'},
      {id:'recent_answer_only',basis:'source_observed',expected:'An answer can permit earlier news only when it followed the news arrival, remains within the reply window and nobody has said a later line. A minutes-old answer does not establish current directed attention.'},
      {id:'presence_and_busy_room',basis:'source_observed',expected:'Current presence is a face or speech/said line within about 15 seconds, excluding the zero startup timestamp. Busy-room hold can end after ten seconds without speech/turn; these observations are proxies, not person-identity or attention truth.'},
      {id:'sign_in_exception',basis:'source_observed',expected:'Sign-in news requested by someone typing has its own presence/pause exception. Keep it separate from ordinary settled-task opportunities and do not grade it against the latter population.'},
      {id:'delivery_reference_and_latency',basis:'proposed_reference',expected:'Measure settlement-to-eligible-gap, eligible-gap-to-first-audible output, complete/cut delivery and usefulness separately under presence loss, speech, short notice, new answers and restart. No new time target, fulfillment rate or coverage is inferred.'}
    ]
  });
  appendReview(taskNewsPolicyReview,['work.progress','work.fulfillment','work.failure','proactivity.quiet','proactivity.interruption'],['skill.task-news']);
  const queuedMotionReview=sourceWatchReview({
    id:'queued_motion_mode_2026_11_28',
    sources:['crates/body/src/body.rs:1638','crates/body/src/body.rs:7600','crates/body/src/body.rs:8063','crates/body/src/body.rs:8317','crates/body/src/body.rs:8432','crates/body/src/body.rs:8553','crates/body/src/body.rs:8773','crates/control/src/protocol.rs:627','crates/control/src/parts.rs:1595','crates/control/src/motion_done.rs:7','crates/control/src/motion_done.rs:18','sdk/js/src/client.js:1008','sdk/python/src/lampos/client.py:1339'],
    measurementLimit:'Queued move is a mode of the existing authorized move operation. Source loop transitions and body/gesture completion are software evidence, not measured joint attainment, naturalness, zero join gap or cancellation latency.',
    privacy:'Keep client identity, leases, request IDs and frame arrays local. A future aggregate uses fixed queue/owner-state/outcome categories, not arbitrary source strings or motion payloads.',
    cases:[
      {id:'optional_queue_default_off',basis:'source_observed',expected:'Control move adds optional queue=false. Body honors it only for lamp-control with LAMP_BODY_MOVE_QUEUE=on; the product body unit does not set it. SDK availability does not prove an enabled or installed body capability.'},
      {id:'same_owner_pending_or_playing',basis:'source_observed',expected:'A queued request can wait behind the same owner/source move that is pending or playing without easing out. Other-owner, disabled and ineligible cases retain ordinary move handling; keep requested mode separate from observed execution mode.'},
      {id:'one_slot_and_replacement',basis:'source_observed',expected:'One queued move waits. A newer queued move replaces and drops the previous one. When its matching leader completes normally, the body starts the next on that loop step before existing reach/anti-tip checks.'},
      {id:'pause_or_leader_end_drops_queue',basis:'source_observed',expected:'Pause drops pending queued work and restores its owned awake window. A leader ended early by stop, hand, lease, higher ask or sit-down drops the follower; a stale queued command must not become a late effect.'},
      {id:'notice_wait_not_latency_target',basis:'source_observed',expected:'Control allows a queued request 20 seconds to begin versus 10 normally, even if the body switch is off. The 60-second end-notice bound is unchanged. These are missing-notice bounds, not approved physical responsiveness targets.'},
      {id:'name_matching_not_physical_proof',basis:'source_observed',expected:'With arbitration off, control matches body/gesture oldest by name and documents a same-name ambiguity. finished means software clip completion, not proof of the correct client effect, joint tolerance or safe natural motion.'},
      {id:'request_join_cancel_reference',basis:'proposed_reference',expected:'Use accepted authorized requests as opportunities; preserve cancellation, replacement, unknown ownership and missing fates. Independently measure request-to-begin, inter-move join gap, joint postconditions and final stop with the actual SDK/control/body versions.'}
    ]
  });
  appendReview(queuedMotionReview,['work.cancel','expression.requested','expression.cancel','expression.safety','connections.capabilities'],['sdk_operation.move','sdk_operation.stop','service.lamp-body.service','service.lamp-control.service','joint.base_yaw','joint.shoulder','joint.elbow','joint.head_roll','joint.head_pitch']);
  const offlineReminderReview=sourceWatchReview({
    id:'offline_reminder_cache_2026_11_28',
    sources:['deploy/product/lamp-voice.service:352','crates/voice/src/offline_rings.rs:31','crates/voice/src/offline_rings.rs:56','crates/voice/src/offline_rings.rs:87','crates/voice/src/ring_clips.rs:12','crates/voice/src/ring_clips.rs:194','crates/voice/src/reminders.rs:72','crates/voice/src/reminders/consumer.rs:1311','crates/voice/src/coordinator.rs:3533'],
    measurementLimit:'The product default exposes existing offline playback and startup cleanup paths. Clip presence, successful file-removal count, ledger state and software playback are not acoustic delivery, complete deletion or fulfilled reminder evidence.',
    privacy:'Rendered clips contain reminder words and stay private. Never export clips, reminder IDs, text hashes, words, file names or renderer errors as fleet evidence; reporting consent remains independent.',
    cases:[
      {id:'product_switch_and_effective_state',basis:'source_observed',expected:'The product voice unit now sets LAMP_OFFLINE_RINGS=on for voice and its consumer. Treat the source default, effective runtime switch, Schedule speech setting and actual clip availability as separate conditions.'},
      {id:'own_generic_or_missing_clip',basis:'source_observed',expected:'Reminder own clips can convey the words offline. Generic fallback marks rung but not told until the words can be said online; without a usable clip it waits. Timers, reminders and joined late occurrences remain distinct reference cases.'},
      {id:'due_probe_not_delivery',basis:'source_observed',expected:'An existing link probe can begin within ten seconds before a due occurrence and skips a recently confirmed link. Probe scheduling does not establish on-time audible output or a new conversation opportunity.'},
      {id:'off_start_cleanup_paths',basis:'source_observed',expected:'Consumer startup attempts to clear files when offline rings are off. With Schedule speech off the consumer does not start, so continuous voice startup performs cleanup instead. Turning the switch off takes a restart.'},
      {id:'cleanup_count_is_lower_evidence',basis:'source_observed',expected:'Clips.clear counts only successful regular-file removals and ignores read/entry/remove errors. Zero does not prove an empty directory or complete deletion; independently verify required cache invalidation after cancel, edit, forget and disable.'},
      {id:'bounded_scope_and_timing_reference',basis:'proposed_reference',expected:'Count logical due occurrences once across retries; distinguish own/generic/missing clip, outages, restart and cancellation. Measure due-to-audible delivery and startup under slow storage separately; renderer-thread separation is not a hard latency guarantee.'}
    ]
  });
  appendReview(offlineReminderReview,['routines.delivery','routines.offline','routines.cancel','routines.persistent','reliability.offline','expression.sound','control.settings'],['skill.reminders','action.set_reminder','action.repeat_reminder','action.cancel_reminder','action.list_reminders','action.snooze_reminder','service.lamp-voice.service']);
  const deniedCaptureReview=sourceWatchReview({
    id:'denied_capture_shutdown_2026_11_28',
    sources:['crates/voice/src/coordinator.rs:2641','crates/voice/src/coordinator.rs:2690','crates/voice/src/coordinator.rs:2724','crates/voice/src/privacy_bus.rs:700','crates/voice/src/audio_workers.rs:636','crates/voice/src/audio_workers.rs:671','crates/voice/src/peer_stop.rs:30','crates/voice/src/peer_stop.rs:97'],
    measurementLimit:'The change preserves denial delivery and classifies specific capture shutdowns as clean. A lower crash count is not a privacy pass, conversation success rate or measured physical inhibition latency.',
    privacy:'No audio, words, turn identity or authority payload is added to fleet evidence. Final capture/output inhibition must still be checked at its actual owner under the applicable privacy choice.',
    cases:[
      {id:'denied_only_reaches_held_capture',basis:'source_observed',expected:'Both authority publication paths send a denied-only snapshot through the capture-held gap: microphone and camera Denied, no turn owner. Microphone denied with camera allowed or unknown still does not qualify.'},
      {id:'specific_refusal_clean_end',basis:'source_observed',expected:'A refused reference link can end capture cleanly with queued Stop, denial, peer Stopped, or the last taken authority denying the microphone. Other error categories remain faults; no Err-to-success blanket rule is introduced.'},
      {id:'bounded_look_and_close_order',basis:'source_observed',expected:'Control/reference lookahead is limited to 256 controls. Capture invalidates input authority and closes hardware before filesystem acknowledgement waits. This resource bound is not a measured device response bound.'},
      {id:'speaker_exit_still_checked',basis:'source_observed',expected:'A speaker crash while the slide is closed may let capture end cleanly, but the coordinator still checks and reaps the speaker exit. Clean capture shutdown does not establish that every worker was healthy.'},
      {id:'independent_privacy_opportunities',basis:'proposed_reference',expected:'Count independently observed close/revoke opportunities, including held gaps, unknown/granted states, close/regrant and worker failure. Verify final inhibition and no late output; keep failure-classification cohorts separate from task or conversation quality.'}
    ]
  });
  appendReview(deniedCaptureReview,['control.privacy','control.permissions','conversation.stop','reliability.recovery'],['control.privacy','service.lamp-voice.service']);
  const wellbeingPolicyReview=sourceWatchReview({
    id:'wellbeing_timers_and_retries_2026_11_28',
    sources:['skills/comfort-break/skill.toml:25','skills/rest-your-eyes/skill.toml:22','skills/sip-of-water/skill.toml:23','skills/sip-of-water/skill.toml:95','skills/sit-back/skill.toml:34','skills/stand-up/skill.toml:23','skills/stretch-break/skill.toml:18','skills/wind-down/skill.toml:58','skills/meal-check/skill.toml:33','skills/quiet-focus/skill.toml:35','skills/posture/skill.toml:127','crates/skills/src/lib.rs:9197','crates/skills/src/lib.rs:11048','crates/skills/src/lib.rs:11539','crates/skills/src/main.rs:1443','crates/voice/src/stop_scope.rs:47','crates/voice/src/stop_scope.rs:214','crates/update/src/install.rs:434'],
    measurementLimit:'Changed timers, guards and retry spacing redefine policy opportunities for this build, not helpfulness or reliability. Software unsaid is not a person reporting no audible sound; retries do not add independent human needs or measured successes.',
    privacy:'Keep person tracks, spoken stop wording, activity details, per-person off/snooze files and individual attempt times local. Future aggregates require fixed feature/outcome categories and independently counted opportunities.',
    cases:[
      {id:'revised_sitting_timers',basis:'source_observed',expected:'Comfort break uses 60-minute trigger and 75-minute cooldown without leave rearm, including present. Rest your eyes is 30/45 minutes. Stand up is 70/75 with leave rearm. These replace earlier manifest timings only for the new cohort, not approved KR targets.'},
      {id:'water_lean_and_stretch',basis:'source_observed',expected:'Water remains a 30-minute trigger with 30-minute cooldown; base uses leave rearm and present does not. Sit back uses a one-minute lean and 30-minute cooldown, with the upright follow-up within 15 minutes. Stretch stays 50 minutes, or 30 with yawns, and cooldown 75.'},
      {id:'windows_and_installation_distinct',basis:'source_observed',expected:'Wind down still uses 22:00-23:00 and a 20-minute sitting. Meal check keeps lunch/dinner windows and 75/120-minute timing; Quiet focus keeps its 45-minute focus, 180-minute cooldown and follow-up guards. Meal check and Quiet focus are not in the product install list; Comfort break product present differs from its disabled base.'},
      {id:'one_minute_without_shared_budget',basis:'source_observed',expected:'The nine non-Posture wellbeing members use stop group wellbeing and apart=1m instead of the old shared hourly budget. Removed daily/hour/rest/others-in-view restrictions must not be silently restored by an older reference rubric; retained voice/context/choice guards still apply.'},
      {id:'posture_is_not_spacing_member',basis:'source_observed',expected:'Posture keeps five separate 15-minute region cooldowns, no leave rearm and no apart. It shares the stop function and aligned description but neither waits the nudge minute nor acquires a new posture classifier.'},
      {id:'unsaid_attempt_spacing_and_fairness',basis:'source_observed',expected:'Engine.unsaid restores an eligible held chance with a retry no sooner than 30 seconds. Its apart mark remains, so other members still wait their minute and older waiting members go first. The stale skill-format sentence saying the mark is removed contradicts this implementation; no policy is inferred from that wording.'},
      {id:'shared_stop_scope',basis:'source_observed',expected:'Stretch joins the shared wellbeing stop with kind stretch. A stretch break phrase is consumed as stretch, not also ordinary break. Last/all/kind and person off/snooze remain distinct from cancel_reminder for reminders a person set.'},
      {id:'policy_delivery_usefulness_reference',basis:'proposed_reference',expected:'Use installed/enabled/granted state, present variant, person choice, trusted timers and fresh known context to define policy opportunities. Count retries separately from logical opportunities; verify audible delivery, useful help, interruption and final stop independently, without changing earlier build evidence.'}
    ]
  });
  appendReview(wellbeingPolicyReview,['proactivity.eligibility','proactivity.selection','proactivity.quiet','proactivity.usefulness','proactivity.repetition','proactivity.interruption','control.settings','work.cancel','evaluation.opportunities'],['action.wellbeing_nudges','skill.comfort-break','skill.meal-check','skill.posture','skill.quiet-focus','skill.rest-your-eyes','skill.sip-of-water','skill.sit-back','skill.stand-up','skill.stretch-break','skill.wind-down']);
  // Append this source cohort without changing any earlier review or rubric.
  function maintenanceReview(details) {
    return Object.freeze({...sourceWatchReview(details),
      sourceCommit:'822aab9225474d1794b9dd97cc4031f2963d8c12',
      previousSourceCommit:'94eedc6fdb414743c481dd33d3239829ea066e92'});
  }
  const heartbeatProductReview=maintenanceReview({
    id:"heartbeat_product_default_2026_11_28",
    sources:["deploy/product/lamp-cloud.service:176","crates/cloud/src/ping.rs:139"],
    measurementLimit:"The product default adds no health/crash field, running-readiness proof, continuous inventory history or outcome denominator.",
    privacy:"Only fixed engine categories and validated version metadata could enter a separately reviewed projection. No paths, keys, endpoint hosts or raw heartbeat text are collected.",
    cases:[
      {id:"product_default_and_prior_cohort",basis:"source_observed",expected:"The product cloud unit now sets LAMP_BEAT_ENGINES=on. Preserve the preceding off-default review at its own source pin; this source default does not prove that any installed lamp applied it."},
      {id:"fresh_source_or_unknown",basis:"source_observed",expected:"The heartbeat uses fresh readable update/status and omits missing or invalid entries. Absence is unknown, not proof that an engine is uninstalled, unavailable or healthy."},
      {id:"installation_not_readiness",basis:"source_observed",expected:"Reported installed/version values are distinct from selected engine, running process, permitted operation, usable readiness and successful work. Health and crash archives remain a separate contract."},
      {id:"capability_reference",basis:"proposed_reference",expected:"Compare source-reported installation and version with independently observed component capability, preserving effective switch, partial-update and unknown-version cohorts. No request or success count is inferred from heartbeat cadence."}
    ]
  });
  appendReview(heartbeatProductReview,["connections.capabilities","connections.provider","work.routing"],["service.lamp-cloud.service"]);
  const ownGeminiVoiceReview=maintenanceReview({
    id:"own_gemini_voice_route_2026_11_28",
    sources:["crates/cloud/src/settings.rs:502","crates/setup/src/keys.rs:239","crates/setup/src/keys.rs:942","crates/setup/src/keys.rs:1184","crates/setup/src/keys.rs:1347","crates/setup/src/keys.rs:1523","crates/msgs/src/own_voice.rs:97","crates/voice/src/second_config.rs:852","crates/voice/src/second_provider/services.rs:943","crates/voice/src/second_provider/services.rs:1071","crates/voice/src/second_provider/services.rs:1159","crates/voice/src/second_provider/net/tts.rs:248"],
    measurementLimit:"A key check, stored voice choice, restarted service and first software audio are different evidence. Current health/crash reports cannot identify this provider-specific fallback or establish acoustic success.",
    privacy:"Keys, endpoint details, selected voice identifiers, words and audio stay local. A future outcome projection needs fixed provider/fallback categories and its own consent and coverage review.",
    cases:[
      {id:"existing_keys_new_service",basis:"source_observed",expected:"Existing keys.set/get/remove operations now accept gemini_voice separately from the Gemini model service. A voice-only change requires a kept voice key; a key without a voice uses that service's kept voice or refuses."},
      {id:"check_is_not_audible_success",basis:"source_observed",expected:"The setup check asks for one word using the shared speech model. A 2xx response is accepted without reading its audio; an HTTP check cannot prove the chosen voice was heard, intelligible or correct."},
      {id:"one_stored_voice_and_restart",basis:"source_observed",expected:"Successful storage keeps one own-voice service and removes the other. Preserve partial storage/removal failure and restart/application cases; a keys.get in_use value describes stored selection, not attested active provider."},
      {id:"direct_route_and_precedence",basis:"source_observed",expected:"A valid own Gemini voice goes to Google directly and overrides the configured/language voice while retaining the lamp voice for fallback. It is not routed to a near relay. Conflicting legacy own-voice files use source-defined precedence, not inferred operator intent."},
      {id:"reply_refusal_and_two_failures",basis:"source_observed",expected:"Authentication refusal falls back immediately; another failure to start a piece is retried once and then gives way to the lamp voice for the process run. A notice belongs to an answer piece, not a render-ahead request. Fallback is neither silence nor proof that the requested voice worked."},
      {id:"generic_report_limit",basis:"source_observed",expected:"The existing voice-keys warning can name Gemini locally, but lamp-report/1 does not include that part name: it contributes to other_parts. Non-refusal fallback need not set the refusal warning. Generic health levels cannot establish selected-provider success or complete fallback counts."},
      {id:"applied_voice_and_latency_reference",basis:"proposed_reference",expected:"Count accepted settings separately from independently labelled expected-voice utterances. Verify restart, first/repeated reply, cancellation, refusal and transient fallback, measuring first audible output and completion separately from TTS packets. Preserve earlier voice/provider cohorts and unset targets."}
    ]
  });
  appendReview(ownGeminiVoiceReview,["control.settings","control.permissions","connections.provider","expression.sound","conversation.answer_start","conversation.audio_continuity"],["app_operation.keys.set","app_operation.keys.get","app_operation.keys.remove","app_operation.voice.set","service.lamp-setup-keys.template.service","service.lamp-voice.service"]);
  const ownVoiceCacheReview=maintenanceReview({
    id:"own_voice_cache_recovery_2026_11_28",
    sources:["crates/voice/src/say/tts_cache.rs:79","crates/voice/src/say/tts_cache.rs:113","crates/voice/src/say/tts_cache.rs:447","crates/voice/src/say/tts_cache.rs:538","crates/voice/src/say/tts_cache.rs:682","crates/voice/src/say/tts_cache.rs:1118","crates/voice/src/ring_clips.rs:357"],
    measurementLimit:"Cache/render outcomes are not acoustic delivery. Reply speech, exact say, fixed lines and offline reminder clips have different fallback and recovery policies; no current fleet adapter measures them.",
    privacy:"Cached sound, reminder words and IDs, hashes, selected voice identifiers, file names and render errors remain local. Only independently qualified fixed outcome counts could be exported.",
    cases:[
      {id:"say_and_fixed_lines_use_own_voice",basis:"source_observed",expected:"Exact say and fixed lines now use the own Gemini voice when configured. This expands the affected population beyond reply speech; do not relabel earlier cached-line observations as own-voice attempts."},
      {id:"transient_failure_and_cooldown",basis:"source_observed",expected:"A transient cache render failure uses the lamp voice for that line. Two consecutive failures give way for 600 seconds, then retry; a successful own render resets the streak. This differs from reply fallback lasting for the process run."},
      {id:"kept_own_line_can_still_play",basis:"source_observed",expected:"During temporary give-way, an already kept own-voice line can still play. Authentication refusal and empty/too-long renders have different terminal handling; preserve actual output voice and reason rather than counting every fallback as the same outcome."},
      {id:"temporary_warming_not_finished",basis:"source_observed",expected:"Temporary lamp fallback is stored under the lamp cache identity only and leaves the own-voice warming unfinished for a later retry. A rendered fallback does not establish that the requested cache entry is ready."},
      {id:"offline_clip_identity",basis:"source_observed",expected:"A reminder render in the lamp voice in place of the own Gemini voice is not kept under the own-voice identity. The renderer backs off and retries; a missing own clip, generic fallback and later own clip remain distinct."},
      {id:"occurrence_not_render_attempts",basis:"proposed_reference",expected:"Count one logical due reminder or accepted say request across retries, with cancelled, missing and unknown outcomes visible. Confirm that stale or wrong-voice cache entries cannot establish successful requested delivery."},
      {id:"cold_warm_and_fallback_reference",basis:"proposed_reference",expected:"Measure cold, warm, failed-service and recovery paths independently through audible output. The 600-second suppression and renderer backoff are policy intervals, not achieved responsiveness or delivery targets."}
    ]
  });
  appendReview(ownVoiceCacheReview,["expression.sound","routines.delivery","routines.offline","control.settings","reliability.recovery"],["sdk_operation.say","skill.reminders","service.lamp-voice.service"]);
  const afterNewsHandoffReview=maintenanceReview({
    id:"after_news_task_handoff_2026_11_28",
    sources:["deploy/product/lamp-voice.service:425","crates/voice/src/process.rs:3577","crates/voice/src/agent_tasks.rs:192","crates/voice/src/agent_tasks.rs:1662","crates/voice/src/attention.rs:350","crates/voice/src/attention.rs:2921","crates/voice/src/attention.rs:3842","crates/voice/src/second_provider/worker.rs:3404","crates/voice/src/second_provider/worker.rs:6074","crates/voice/src/second_provider/worker.rs:7063","crates/voice/src/second_provider/worker.rs:14309"],
    measurementLimit:"The new marker and forcing policy do not establish accurate intent, task acceptance, successful execution or fulfillment. Existing admission, route, permission and task outcome boundaries still apply.",
    privacy:"Requests, task result words, model context, speaker/computer identities and per-turn times remain local. Any future count needs private correlation, fixed enums and explicit unknown/loss coverage.",
    cases:[
      {id:"product_force_after_admission",basis:"source_observed",expected:"Product LAMP_TASKS_AFTER_NEWS=on can force start_agent_task in the first chat round of a qualified marked new-work line. Stronger existing forces take precedence. It deliberately stays outside the voice group because it chooses a tool after admission."},
      {id:"marker_is_not_force_switch",basis:"source_observed",expected:"The first admitted line after task news can receive the note independently of whether forcing is enabled. Marker/note and reply-slot changes must not be described as all disappearing when LAMP_TASKS_AFTER_NEWS is off."},
      {id:"any_admission_rule_and_slot",basis:"source_observed",expected:"An eligible line admitted by another rule, including Simple Call or a computer-opened turn, can take the news reply slot and receive the note. Preserve the original slot age across another judgement; a later unrelated line cannot reuse it."},
      {id:"noise_and_short_reply",basis:"source_observed",expected:"An empty or one-word nonreply noise does not consume the reply slot; listed short replies, question words and a one-word question do. These lexical policy decisions require independent labels and are not evidence that a sound was truly noise."},
      {id:"new_work_and_exclusions",basis:"source_observed",expected:"The English lexical policy distinguishes substantive new work from a reply about the result, quick lookup, creative line, own action and withdrawal. A word match is not intent ground truth; short and other-language requests need separate reference cohorts."},
      {id:"only_current_first_round",basis:"source_observed",expected:"Forcing requires the current user message and its note since the last assistant/tool message. A prior-line note, later tool round, held line or line outside the applicable reply window must not become a fresh handover opportunity."},
      {id:"selection_start_and_fulfillment",basis:"proposed_reference",expected:"Test independently labelled intended new-work and negative cases, including wrong holds and wrong forcing. START calls are not the full opportunity denominator; selected tool, prepared/confirmed start, delivered result and useful fulfillment remain separate."},
      {id:"cohort_and_latency_reference",basis:"proposed_reference",expected:"Retain pre-change rules and reference populations. Compare after-news admission and route choice with end-to-end launch/result timing under the actual switches and component versions; no new target, success rate or adapter is supplied."}
    ]
  });
  appendReview(afterNewsHandoffReview,["work.routing","work.handover","work.fulfillment","work.clarification","conversation.followup","conversation.admission"],["action.start_agent_task","action.confirm_agent_task","skill.task-news","service.lamp-voice.service"]);
  const gatewayReadinessReview=maintenanceReview({
    id:"gateway_start_readiness_2026_11_28",
    sources:["crates/update/src/hermes_gateway.rs:86","crates/update/src/hermes_gateway.rs:554","crates/update/src/openclaw_install.rs:2134","crates/update/src/openclaw_install.rs:2378","crates/update/src/openclaw_install.rs:2405","crates/update/src/gateway_keeper.rs:48","crates/update/src/gateway_keeper.rs:124","crates/tasks/src/gateway.rs:483","crates/tasks/src/gateway.rs:650"],
    measurementLimit:"Locks, enabled units, startup checks and allow-list receipts describe readiness stages, not completed tasks. New retry/wait policy must not rewrite older launch-latency or uncertain-outcome cohorts.",
    privacy:"Gateway paths, credentials, task/session identities, command text and raw process output remain local. A future summary needs fixed readiness/failure categories and private attempt correlation.",
    cases:[
      {id:"shared_start_lock",basis:"source_observed",expected:"Hermes start and the OpenClaw one-shot restart share a nonwaiting start lock, rechecking the other gateway under it. A held lock defers a start; it is not a failed accepted task or proof that the requested engine is usable."},
      {id:"startup_evidence_can_be_partial",basis:"source_observed",expected:"The keeper defers an owed allow-list add until the gateway listens and 150 seconds have elapsed when both uptime/start samples exist. Missing timing falls back to listening alone; do not describe every admitted add as a fully timed startup check."},
      {id:"owed_add_and_cap",basis:"source_observed",expected:"The keeper retains an owed add and tries at most three eligible looks per gateway start. Success clears it; a definite refusal or exhausted cap leaves work to a later round. Each retry is not a newly accepted user task."},
      {id:"add_deadline_is_separate",basis:"source_observed",expected:"A task launch allow-list add uses the later of the caller deadline and 60 seconds from add start. The preceding 25-second held-launch look therefore is not an end-to-end launch deadline."},
      {id:"requested_selected_and_ready",basis:"proposed_reference",expected:"Verify cross-process engine switches, held locks, startup timing unavailable, cancelled/failed adds and eventual ready/refused/unknown outcomes. Keep wanted/default, enabled, process-started, allow-listed, selected destination and usable execution distinct."},
      {id:"launch_latency_and_recovery_reference",basis:"proposed_reference",expected:"Measure read, add, retry wait and actual launch/result boundaries independently. Preserve accepted-task identity across retries and restart uncertainty; these source bounds make no hardware latency or successful fulfillment claim."}
    ]
  });
  appendReview(gatewayReadinessReview,["work.routing","work.handover","connections.capabilities","reliability.recovery","reliability.update"],["app_operation.engines.default","app_operation.engines.install","action.start_agent_task","task_operation.prepare","service.lamp-update.service","service.lamp-tasks.service"]);
  const heldLookReview=maintenanceReview({
    id:"held_look_rest_glance_2026_11_28",
    sources:["crates/body/src/body.rs:7796","crates/body/src/body.rs:7819","deploy/product/lamp-body.service:77"],
    measurementLimit:"The source change fixes competing rest-glance goals. It does not supply joint-attainment, motion-naturalness or latency observations, and it changes no perception estimator.",
    privacy:"Client/lease identity, pose arrays, requested coordinates and individual motion times stay local. Only qualified fixed outcome and coverage counts could enter fleet evaluation.",
    cases:[
      {id:"held_aim_prevents_glance",basis:"source_observed",expected:"A held look with an aim prevents a new rest glance. The existing product body unit already enables rest-glance; applicability still depends on effective settings, ownership and current body state."},
      {id:"active_glance_origin_cleared",basis:"source_observed",expected:"A held aim also clears an already active glance origin, so that origin no longer keeps the pitch goal at rest while the software answers there."},
      {id:"independent_joint_postcondition",basis:"proposed_reference",expected:"Use accepted held looks during rest, an active glance and ownership/return transitions. Verify original requested goal and measured joint attainment within calibrated tolerance/time; software there alone is not a pass."},
      {id:"no_perception_or_latency_claim",basis:"proposed_reference",expected:"Keep cancelled and unknown outcomes visible and measure request-to-motion/settled feedback separately. No head-direction/gaze truth, new target or measured physical improvement follows from this source fix."}
    ]
  });
  appendReview(heldLookReview,["expression.requested","expression.natural","expression.safety"],["sdk_operation.look","service.lamp-body.service"]);
  const reachShadowReview=maintenanceReview({
    id:"reach_map_shadow_2026_11_28",
    sources:["crates/body/src/bin/lamp-body.rs:164","crates/body/src/reach_map.rs:428","crates/body/src/reach_map.rs:453","crates/body/src/reach_map.rs:458","crates/body/src/reach_map.rs:476","crates/body/src/body.rs:1639","crates/body/src/body.rs:9540"],
    measurementLimit:"The optional reach-map path observes proposed goals and holds no movement. Its transition log is neither an enforced safety guard, every-pose history, physical attainment nor a fleet outcome signal.",
    privacy:"Calibration maps, device identifiers, paths, pose goals and raw journal lines remain local. A future aggregate needs a separately reviewed numeric contract and reporting choice.",
    cases:[
      {id:"explicit_shadow_not_product_default",basis:"source_observed",expected:"Only LAMP_BODY_REACH_MAP=shadow selects the mode; other values leave it off, and the product body unit does not set it. Enabled configuration and actual usable map are separate applicability conditions."},
      {id:"trusted_own_map_or_inactive",basis:"source_observed",expected:"The body reads the trusted map once at startup. Missing stand, unreadable/invalid map, wrong lamp or unsafe stand pose leaves it inactive; none of those states is proof that movement is safe."},
      {id:"proposed_pose_and_margin",basis:"source_observed",expected:"At full height when the step is not letting go, the shadow checks proposed shoulder/elbow/pitch goals with a 48-count map margin before joint writes. Folding, rising, letting go, actual feedback and other joints are not this observation population."},
      {id:"transitions_are_not_duration",basis:"source_observed",expected:"It logs only inside/outside changes, never every pose, and inhibits nothing. No transition log cannot prove that every operation stayed safe; counts cannot be treated as unsafe duration or safety success."},
      {id:"calibration_and_motion_reference",basis:"proposed_reference",expected:"Independently check map selection/calibration and proposed-versus-actual motion under valid, invalid, disabled and boundary cases. Preserve existing enforced safety limits and their own denominators."},
      {id:"bounded_source_not_measured_latency",basis:"proposed_reference",expected:"Startup file access and loop geometry need separate first/repeated/slow-dependency timing if this diagnostic is qualified. No hardware timing or new safety score is supplied by registration or source tests."}
    ]
  });
  appendReview(reachShadowReview,["expression.safety","expression.requested","control.settings"],["service.lamp-body.service"]);
  const temporalPresenceReview=Object.freeze({
    id:'temporal_presence_evidence_2026_11_29',contractState:'draft',
    sourceCommit:'55ccf8cf3efa356b452033b06a3428c30ebd84f8',
    applicability:'Source audit and offline feasibility only (#8971, draft #8987). Keep camera configuration, evaluator version, capture coverage and independent labels separate; no installed behavior, historical score or existing qualification bar is changed.',
    sources:Object.freeze(['crates/body/src/bin/lamp-body.rs:2645','crates/eyes/src/main.rs:756','crates/eyes/src/main.rs:3460','crates/eyes/src/who.rs:2018','crates/eyes/src/blendshapes.rs:52','crates/eyes/src/seems.rs:37','crates/eyes/src/speaking.rs:159']),
    measurementLimit:'The numeric export has no verified person/print/screen labels, blink traces, capture epoch or body-to-eyes frame join. Logged geometry is not human micro-motion accuracy. Temporal signals and the inactive quality/history APIs do not qualify physical presence; real blink shares by 5/10/20 seconds remain unavailable.',
    privacy:'Retain unrounded per-capture geometry and transient track references only within the consented local evaluation. Fleet rollups contain reviewed counts, histograms and enums, never frames, landmarks, face prints, names, words or individual event timestamps.',
    cases:Object.freeze([
      {id:'diagnostic_cadence_is_not_frame_rate',basis:'source_observed',expected:'Body centre diagnostics are emitted at most every 250 steps and rounded to two decimals; eyes recognition geometry omits vertical position. A sparse or missing diagnostic is not evidence of stillness, absence or a continuous camera interval.'},
      {id:'ground_truth_and_coverage',basis:'proposed_reference',expected:'Independently label person, mounted/held/curved print, static display and blinking replay episodes. Keep unknown labels, detector misses, interrupted coverage and timeouts in their own counts; report full-pipeline and detector-conditional denominators separately.'},
      {id:'motion_is_not_person_confirmation',basis:'proposed_reference',expected:'Measure capture-bound box and landmark residuals at 5/10/20 seconds with camera-motion and track-association uncertainty. A still print can have noisy estimates, a held print can move, and a real sitter can remain still. No movement-only success is inferred.'},
      {id:'blink_cadence_and_complete_sequence',basis:'source_observed',expected:'Blendshape slots 9/10 are available, but the existing expression/gaze path reads at most every 2 seconds. This is not a validated blink sampler. A missing or interrupted open-closed-open sequence is unknown, not proof that nobody is present.'},
      {id:'replay_and_planar_confounders',basis:'proposed_reference',expected:'A replay can blink and move; a print or screen in front of a wall can show foreground/background parallax. Evaluate those negatives at the same distance and face size as the real-person cases. Do not turn an OR of the signals into a qualified presence verdict.'},
      {id:'calibrated_translation_only',basis:'proposed_reference',expected:'Parallax requires measured camera translation, intrinsics, distortion, optical-to-joint geometry and within-face residual uncertainty. Pure rotation or inferred mesh depth is insufficient. No adequate natural glance by the deadline remains unavailable; never enlarge the glance or sweep to obtain a score.'},
      {id:'separate_delay_and_processing_cost',basis:'proposed_reference',expected:'Report physical-arrival-to-result and first-candidate-to-result separately, with cumulative coverage at 5/10/20 seconds. Voice admission adds no synchronous vision wait. Measure first/repeated ARM64 processing and voice load before any integration; observation deadlines are not voice response targets.'},
      {id:'privacy_epoch_and_aggregate_accounting',basis:'proposed_reference',expected:'Close or changed camera/privacy authority, stale captures, clock discontinuities, tracking swaps and missing joint data invalidate pending evidence. Preserve evaluator/build/label cohorts in configurable hourly or daily aggregate rates; no new data loader or score adapter is supplied by this review.'}
    ].map(Object.freeze))
  });
  appendReview(temporalPresenceReview,['perception.person','perception.face','perception.eyes','perception.identity','perception.false_positive','evaluation.opportunities','evaluation.clock','evaluation.judge','evaluation.privacy','evaluation.cost','control.privacy'],['service.lamp-eyes.service']);
  const runningBuildReview=Object.freeze({
    id:'running_build_attribution_2026_11_29',contractState:'draft',
    sourceCommit:'6011300c473d1afbef4a21ad6dc410b8798dcfe1',
    previousSourceCommit:'55ccf8cf3efa356b452033b06a3428c30ebd84f8',
    applicability:'Source review of #8874 and #8884 only. Preserve older report/build cohorts; this change supplies no installed-build observation, completed update or new metric adapter.',
    sources:Object.freeze(['crates/cloud/src/lamp.rs:350','crates/cloud/src/lamp.rs:390','crates/cloud/src/lamp.rs:720','crates/cloud/src/main.rs:33','crates/cloud/src/main.rs:199','crates/cloud/src/reports.rs:478','crates/cloud/src/reports.rs:1784','crates/cloud/src/reports.rs:2088','crates/cloud/src/reports.rs:2283','crates/cloud/src/beat.rs:599','crates/cloud/src/beat.rs:678','crates/cloud/src/reports.rs:2651']),
    measurementLimit:'The report driver samples the running build when collecting a report. That identifies neither every component executable nor the build at an earlier exit or throughout an aggregate window. Current-build metadata, verified rollout completion and outcome attribution remain separate.',
    privacy:'No raw status, exit note, path, device identifier, credential or individual event time is imported by this review. Preserve reviewed build/evaluator cohorts and unknown counts in future numeric rollups without reconstructing private event history.',
    cases:Object.freeze([
      {id:'current_build_without_cloud_restart',basis:'source_observed',expected:'Running reads update/status and is shared by identity, About and report sources. A later running build can replace the startup value without restarting lamp-cloud; compare each surface with an independently verified build instead of treating the source test as a fleet observation.'},
      {id:'quiet_status_and_fallback',basis:'source_observed',expected:'An otherwise accepted status older than 180 seconds still supplies its build. An unreadable current value retains the last accepted build, or the startup string before any acceptance. A retained version is not proof that lamp-update is responsive or that no later update occurred.'},
      {id:'boot_and_source_validation',basis:'source_observed',expected:'running_build rejects an OtherBoot stamp, an unreadable status, an invalid phase, a missing running value or an empty commit. Validate provenance and version separately; missing or rejected attribution never becomes a successful update or a healthy-service result.'},
      {id:'collection_time_is_not_event_time',basis:'source_observed',knownGap:true,expected:'ExitNote has a stop time and boot but no build. The report step reads the current build before consuming unreported notes; it does not join that build to the stop time. An unread pre-switch exit or a mixed-build aggregate needs a reference case and explicit uncertainty, not automatic attribution to the later report build.'},
      {id:'delivery_and_historical_cohorts',basis:'proposed_reference',expected:'Test queued reports, reconnects, duplicate delivery, rollback and delayed notes across an update. Keep original source-period/build evidence and incompatible cohorts separate; receipt time and the newest displayed version must not rewrite historical results or create another outcome opportunity.'},
      {id:'readiness_and_latency_reference',basis:'proposed_reference',expected:'The 15-second identity refresh is a source timer, not a measured end-to-end guarantee. Measure status-change to identity/About/report creation and backend receipt separately, including first/repeated/slow paths. A build name alone proves neither every unit restarted nor successful readiness or improved user experience.'}
    ].map(Object.freeze))
  });
  appendReview(runningBuildReview,['reliability.update','evaluation.clock','evaluation.delivery','evaluation.daily_loop'],['app_operation.system.info','app_operation.system.version','service.lamp-cloud.service','service.lamp-update.service']);
  // Trial source adds evaluation cases, never installed behavior or a score.
  function setupTrialReview(details) {
    return Object.freeze({...details,contractState:'draft',
      sourceCommit:'2c1447d3ad368692498674722544259eb8d69233',
      applicability:'Default-off setup source in #9013 only. Establish installed component versions and effective LAMP_ONBOARDING_WALK_V2 before applying these cases. Preserve legacy setup, earlier trial settings and historical evaluator cohorts separately.',
      sources:Object.freeze(details.sources),cases:Object.freeze(details.cases.map(Object.freeze))});
  }
  const setupWalkReview=setupTrialReview({
    id:'setup_walk_outcomes_2026_11_29',
    sources:['crates/voice/src/onboarding/walk_v2.rs:33','crates/voice/src/onboarding/walk_v2.rs:85','crates/voice/src/onboarding/walk_v2.rs:1159','crates/voice/src/onboarding/walk_v2.rs:1337','crates/voice/src/onboarding/walk_v2.rs:1513','crates/voice/src/onboarding/walk_v2.rs:1678','crates/voice/src/onboarding.rs:5855','crates/voice/src/onboarding/required_face_flow.rs:585','crates/msgs/src/onboarding.rs:38'],
    measurementLimit:'Public step outcomes and done timestamps are software state, not an independently verified ready-for-use setup or physical output. This review adds no importer, outcome adapter or measured setup duration; the eight-outcome setup target stays 100% within five minutes.',
    privacy:'Names, words, skill descriptions, stable person IDs, walk IDs and individual event times remain local. A future reporting projection must allowlist fixed step/outcome enums and bounded aggregate counts, including incomplete and unknown attempts.',
    cases:[
      {id:'six_steps_and_legacy_cohorts',basis:'source_observed',expected:'The enabled walk fixes where_you_sit, who_you_are, touch, how_you_sound, try_skill and make_skill in that order. Update is a prelude and face collection belongs to who_you_are. Switch-off and older builds keep separate contracts; a source branch does not establish fleet activation.'},
      {id:'optional_name_and_current_control',basis:'source_observed',expected:'An explicit name decline can advance the name phase without saving a name. A bare no remains a readback correction. The runner accepts the decline only for the current walk and evidence generation, while the name step is active and not paused; it does not complete required face collection.'},
      {id:'face_receipt_and_whole_success',basis:'source_observed',expected:'The face phase requires the matching retained receipt and whole success playback before who_you_are is finished. Cut, gapped or unsaid playback cannot become done; reoffering success must not create another identity or enrollment attempt.'},
      {id:'physical_lessons_need_reference',basis:'proposed_reference',expected:'Independently observe the requested seat, actual head touch and strict Hey Lamp call, including missed calls, overlapping speech, skipped or unavailable lessons. A bus event, software acceptance or final walk line alone does not establish correct sensing or audible feedback.'},
      {id:'skill_execution_and_generation',basis:'source_observed',expected:'Skill evidence must match the active persisted walk, step and evidence generation. MakeEvidence also binds the original request and matched approvals, enabled package, dependency readiness and task readiness; refused, unlinked, waiting, cancelled or stale results cannot supply ready evidence. Its software receipt is not proof of the physical light or future reminder effect.'},
      {id:'recovery_and_delayed_effects',basis:'proposed_reference',expected:'Freeze cases for pause, restart, redo, privacy, worker loss and delayed make completion. Verify no old walk can finish a new one, no once-only cue or identity is duplicated, and the requested blue is visible or the made skill actually runs before claiming its intended effect.'},
      {id:'all_started_walks_and_stage_results',basis:'proposed_reference',expected:'Count each started eligible walk once, retain the six stage outcomes and include stopped, failed, unavailable, incomplete and unknown runs. Named and anonymous cases, first and repeated use, and interrupted attempts remain visible; the final done timestamp does not turn skipped stages into verified setup success.'},
      {id:'elapsed_time_and_readiness',basis:'proposed_reference',expected:'Measure total setup time against the approved five-minute outcome plus stage boundaries: whole cue end to fresh capture, verification capture to durable receipt, receipt to success sound and public completion. Keep first/repeated/slow paths and update-prelude time explicit. RPC deadlines and stall timers are fault bounds, not measured response latency or permission to succeed.'}
    ]
  });
  appendReview(setupWalkReview,['connections.setup','connections.capabilities','perception.touch','conversation.call','answers.claims','work.custom_skill','work.cancel','expression.light','expression.sound','control.permissions','control.reset','reliability.recovery','evaluation.opportunities','evaluation.clock','evaluation.cost'],['action.setup_step','action.redo_setup','skill.onboarding']);
  const setupFaceReview=setupTrialReview({
    id:'setup_face_evidence_2026_11_29',
    sources:['crates/eyes/src/required_face/trial.rs:25','crates/eyes/src/required_face/trial.rs:59','crates/eyes/src/required_face/trial.rs:172','crates/eyes/src/required_face/runtime.rs:16','crates/eyes/src/required_face/runtime.rs:350','crates/eyes/src/required_face/runtime.rs:882','crates/eyes/src/required_face/runtime.rs:919','crates/msgs/src/required_face.rs:15','crates/msgs/src/required_face.rs:238','crates/msgs/src/required_face.rs:263','crates/msgs/src/required_face.rs:298','crates/voice/src/onboarding/required_face/driver.rs:1'],
    measurementLimit:'Trial geometry and ordered cues describe enrollment eligibility and challenge response. They do not qualify liveness, spoof resistance, ambient person detection, day-1/day-7 recognition or physical head angle. No raw proof, geometry acceptance, source test or software receipt becomes a fleet success rate.',
    privacy:'Frames, landmarks, face templates, names, stable identities, individual similarity scores and capture timestamps stay in the consented local evaluation. Only separately reviewed numeric aggregates and fixed enums may feed a later fleet contract; no new collection or upload is enabled here.',
    cases:[
      {id:'native_single_face_geometry',basis:'source_observed',expected:'Require one valid unclipped YuNet face at score at least 0.85 and at least 48 native eye pixels. Front includes +/-15 degrees and side bins extend to +/-40 in the uncalibrated five-mark estimate. The closer observation is front-only and at least 1.4 times the frozen seated eye distance; enlargement of a crop cannot provide native evidence.'},
      {id:'ordered_anchors_and_verification',basis:'source_observed',expected:'The proof binds the current attempt, keeps 8-10 anchors separated by at least 500 ms, covers front/left/right and seat/closer, then requires look-away, look-back and three later verification observations. Pose and distance coverage are marginal, not a six-cell cross-product. Every verification needs similarity at least 0.50 and margin at least 0.15 when another known identity exists; unavailable competitor evidence fails.'},
      {id:'fresh_capture_after_whole_cue',basis:'source_observed',expected:'Accepted observations must follow the relevant whole cue, use increasing capture sequence/time, stay within 1,200 ms acquisition age and match the current camera and candidate. Captures before the permission epoch, future/stale frames and slow inference cannot become fresh by using processing time or a late acknowledgement.'},
      {id:'recognition_and_enrollment_bars_separate',basis:'source_observed',expected:'The pinned v2 gallery recognition bar is 0.395; enrollment verification remains 0.50 plus the competitor margin. Keep both policies, model/gallery version and independently labelled known/unknown populations distinct. A stored template or successful setup does not establish recognition accuracy across days.'},
      {id:'durability_and_worker_recovery',basis:'source_observed',expected:'The driver serializes bounded checkpoint and Eyes work off the interaction loop and reconciles retained state after executor loss. A timeout neither proves the writer stopped nor starts another writer. A durable face receipt alone is not whole success playback or completed parent progress.'},
      {id:'privacy_forget_and_identity_reference',basis:'proposed_reference',expected:'Exercise close/regrant, reset, anonymous forget, two people, track changes, unreadable storage and delayed receipts. Independently verify that stale authority cannot publish or commit, every required copy is removed on an authorized forget, and a delayed old-person notification cannot reset another walk. Keep incomplete deletion distinct from success.'},
      {id:'physical_presence_requires_held_out_cases',basis:'proposed_reference',expected:'Freeze adequate close real-person positives and held/curved prints, screens and replay negatives with comparable native size and distance. Report detector-conditional and full-pipeline denominators, unknowns and complete cue-sequence coverage. A moved print can follow cues; zero accepted fixtures with no eligible positive faces does not qualify presence or retention.'},
      {id:'software_bounds_and_device_cost',basis:'proposed_reference',expected:'Measure acquisition, inference, storage and speech readiness on the authorized board during first/repeated/slow paths, including voice load. The 500 ms RPC deadline, 1,200 ms freshness ceiling and three-minute collection stall are different boundaries. None demonstrates acoustic latency, an evaluation resource budget or a successful five-minute setup.'}
    ]
  });
  appendReview(setupFaceReview,['connections.setup','perception.person','perception.face','perception.identity','perception.false_positive','memory.forget','control.privacy','control.permissions','control.reset','evaluation.opportunities','evaluation.clock','evaluation.judge','evaluation.privacy','evaluation.cost'],['skill.onboarding','service.lamp-eyes.service']);
  // Wire versions, app projections and fleet evaluation versions are separate.
  // These source reviews describe cases; no producer is enabled or consumed.
  function turnWireReview(details) {
    return Object.freeze({...details,contractState:'draft',
      sourceCommit:'fb20984dbdf39c09da929e8504a102028ddff125',
      producerCommit:'7b0e689d1649ebc0f2285860baa9b9e832af77a2',
      applicability:'TurnRecord v2 and TurnAccounting v1 from #8988 only. LAMP_DOCTOR_TURNS and LAMP_DOCTOR_REPORT remain absent from product units; establish installed versions and effective switches separately. Preserve earlier producer, app and evaluator cohorts.',
      sources:Object.freeze(details.sources),cases:Object.freeze(details.cases.map(Object.freeze))});
  }
  const turnRecordReview=turnWireReview({
    id:'turn_record_v2_2026_11_29',
    sources:['crates/msgs/src/doctor.rs:34','crates/msgs/src/doctor.rs:202','crates/msgs/src/doctor.rs:292','crates/voice/src/turn_ledger.rs:26','crates/voice/src/turn_ledger.rs:333','crates/voice/src/turn_ledger.rs:598','crates/voice/src/turn_ledger.rs:654','crates/voice/src/turn_ledger.rs:803','crates/voice/src/turn_ledger.rs:981'],
    measurementLimit:'Software delivery and typed local identity do not establish semantic correctness, acoustic onset, complete intended-interaction coverage or an installed recorder. This review adds no record adapter or measured result; unmeasured hearing, name and repeat signals remain unknown.',
    privacy:'Correlate epoch, sequence, turn and request identities locally only. Words, tool arguments, proof identities and individual event minutes are not fleet evidence. A future numeric projection requires separate permission and privacy validation.',
    cases:[
      {id:'wire_identity_and_old_shapes',basis:'source_observed',expected:'A native v2 record has a nonzero epoch and sequence. A v1 JSON shape defaults to identity 0/0 and unknown new evidence; it cannot gain deduplication or coverage by arrival order. JSON defaults do not establish cross-version bus compatibility or deployed consumer readiness.'},
      {id:'software_completion_truth',basis:'source_observed',expected:'Completed requires an accepted provider speaker write, settled output, provider completion and known zero playback gaps. Positive gaps produce completed_with_gaps; unknown gaps or unsettled evidence remain unknown. Provider PCM arrival and a legacy answered label alone are insufficient.'},
      {id:'local_and_failed_output',basis:'source_observed',expected:'A settled local-only write can be completed_local and must remain separate from provider completion. A provider_failed terminal remains failed even when a local failure clip speaks. No provider or local write yields no_audio for a delivery completion; this is still software evidence, not an acoustic observation.'},
      {id:'origin_admission_and_cancellation',basis:'proposed_reference',expected:'Independently label person, task, app, system, other and unknown origins, admitted and unadmitted terminals, intended stops/privacy cancellations and unexpected failures. Preserve these populations; no received-terminal count alone is all spoken prompts or all intended interactions.'},
      {id:'software_timing_boundary',basis:'source_observed',expected:'heard_to_first_sound_ms uses local_endpoint to the first speaker_first_write, with a missing or reversed boundary left unknown. It excludes the preceding silence decision wait and the remaining audio path; it cannot fill the speech-end-to-observed-sound headline or prove the person heard an answer.'},
      {id:'heuristic_fields_unmeasured',basis:'source_observed',expected:'The producer sets signals_measured=false. Its false heard_wrongly, name_missed and held_then_repeated placeholders are not measured negatives; they cannot establish hearing accuracy, first-try wake success or continued-conversation success.'},
      {id:'build_clock_and_truncation',basis:'source_observed',expected:'Per-record clock trust and optional 12-hex build ID remain explicit; the publisher reads build state once. Failed cases and proofs are each bounded to 16 with truncation counts. Unknown source time/build and truncated evidence cannot be repaired from dashboard import time or the current lamp snapshot.'},
      {id:'future_recorder_mapping',basis:'proposed_reference',expected:'Before any consumer is enabled, test exact mappings for completed_local, gapped completion, every cancellation and unknown Evidence, plus duplicate identities and restarts. An internal rubric version is not a wire version. Prove bounded cost, consent, deletion, coverage and upload independently; source availability supplies none of those measurements.'}
    ]
  });
  appendReview(turnRecordReview,[],['evaluation_signal.voice.turn_record']);
  const turnAccountingReview=turnWireReview({
    id:'turn_accounting_v1_2026_11_29',
    sources:['crates/msgs/src/doctor.rs:360','crates/msgs/src/doctor.rs:419','crates/voice/src/turn_ledger.rs:714','crates/voice/src/turn_ledger.rs:868','crates/voice/src/turn_ledger.rs:901','crates/voice/src/turn_ledger.rs:914','crates/voice/src/turn_ledger.rs:945','crates/voice/src/turn_ledger.rs:981','crates/voice/src/turn_ledger.rs:1047'],
    measurementLimit:'Latest cumulative accounting can expose missing coverage only when a qualified consumer keeps the necessary observations. It supplies no retained 24-hour history, hourly distribution, user-success denominator or complete delivery proof. No accounting adapter or recorder is added.',
    privacy:'Keep epoch, snapshot sequence, record watermark, event minutes and local correlation on the lamp. Export only a separately reviewed bounded numeric aggregate with fixed coverage reasons and reporting consent; never raw records, words, names, paths or identities.',
    cases:[
      {id:'latest_schedule_and_start',basis:'source_observed',expected:'The topic is version 1, Kind::Latest. The publishing loop schedules every 600 seconds from start and checks its deadline even with a backlog; an ordered stop requests another snapshot. This is not a bus delivery-period guarantee, active self-test, nightly evaluation or durable history.'},
      {id:'admission_conservation',basis:'source_observed',expected:'While unsaturated, admitted equals finalized plus evicted plus unfinished. finalized counts admitted finishes; finalized_unadmitted is separate. unfinished is a gauge, and late_finish counts a remembered evicted finish without making it a successful finalized turn.'},
      {id:'publication_conservation',basis:'source_observed',expected:'While unsaturated, last_seq equals finalized plus finalized_unadmitted and also published plus refused plus bus_failed plus lost_queue plus pending. pending is a gauge; validation refusal, failed bus writes and full or absent queue losses remain separate. Published means the bus accepted the write, not recorder receipt or upload.'},
      {id:'sequence_epoch_and_saturation',basis:'proposed_reference',expected:'Test duplicate and missed snapshots, prev_seq gaps, a new epoch, counter saturation and consumer restart. Cumulative snapshots cannot be added. Saturated counts are lower bounds, and missing intervals or unresolved gauges cannot be scored as zero losses or a complete day.'},
      {id:'clock_and_bucket_attribution',basis:'source_observed',expected:'A backwards wall clock or a wall-versus-monotonic shift over 120 seconds sets clock_jump. Such deltas belong to no single time bucket. Missing clock trust, build identity or observation continuity cannot be repaired by server receipt time, and ten-minute cumulative values do not reveal individual event times.'},
      {id:'ordered_stop_and_unknown_tail',basis:'source_observed',expected:'A clean stop is an ordered stop snapshot, not a claim that unfinished or pending are zero. STOP_WAIT bounds the caller to one second, not the publisher drain. A queued final snapshot may arrive later if the process survives; a missing or late final snapshot remains unknown and alone proves neither a crash nor successful shutdown delivery.'},
      {id:'bounded_work_and_slow_dependencies',basis:'proposed_reference',expected:'Measure first use, repeated turns, a busy or absent bus, full queue and slow shutdown on authorized hardware. Record the interaction-thread overhead and producer/consumer resource bounds separately. A nonblocking try_send and passing source tests alone do not establish device or acoustic latency.'},
      {id:'coverage_requires_independent_reference',basis:'proposed_reference',expected:'Freeze an independently counted admitted/unadmitted/finalized/unfinished/lost population and verify any future recorder against it. Keep producer coverage, consumer coverage, retention and backend acknowledgement separate. No active producer, permission, empty-day success or customer upload follows from this catalog.'}
    ]
  });
  appendReview(turnAccountingReview,[],['evaluation_signal.voice.turn_accounting']);
  const appTurnProjectionReview=turnWireReview({
    id:'app_turn_projection_v1_2026_11_29',
    sources:['crates/msgs/src/doctor.rs:298','crates/control/src/app_turns.rs:14','crates/control/src/app_turns.rs:27','sdk/apps/lamp-doctor/app.json:6','sdk/apps/lamp-doctor/src/lamp_doctor/app.py:60'],
    measurementLimit:'The app receives the fixed v1 projection, not TurnRecord v2 or TurnAccounting. An app receipt, optional watcher or separately named v2 scorer cannot establish the new identity, delivery or coverage evidence. No app installation or fleet report is enabled.',
    privacy:'The turns grant is an installed-app permission, not paired-computer authority or health-report consent. The v1 projection still carries local IDs/minutes; do not copy it into fleet uploads. Test rejected content with a canary before any new projection.',
    cases:[
      {id:'closed_v1_projection',basis:'source_observed',expected:'Control parses and checks a record, retains the 17 legacy data fields allowed by APP_FIELDS and sets ev=turns.finished (18 total fields, including ev). Epoch, sequence, v2 delivery/accounting fields and the separate voice/turn_accounting topic are not forwarded to apps.'},
      {id:'app_permission_and_loss',basis:'proposed_reference',expected:'Verify enabled producer, installed app, effective turns grant, privacy and delivery filtering independently. Missing or filtered app events are unknown; app receipt supplies neither replay, durable acknowledgement nor a complete interaction denominator.'},
      {id:'watcher_version_is_not_wire_version',basis:'source_observed',expected:'The optional Doctor manifest still selects the v1 watcher. Its separately named v2 scorer is an evaluator contract, not a new wire consumer or an activated recorder. Preserve the older pinned app case reviews instead of rewriting their history.'},
      {id:'mixed_builds_and_canary',basis:'proposed_reference',expected:'Test old/new producer and control combinations, closed-field refusals, grant revocation and content canaries before any deployment. Passing JSON defaults or source projection tests does not prove bus negotiation, device delivery, permission to upload or a measured fleet result.'}
    ]
  });
  appendReview(appTurnProjectionReview,[],['evaluation_signal.turns.finished']);
  const byId=Object.freeze(Object.fromEntries(krs.map(kr=>[kr.id,kr])));
  if(Object.keys(byId).length!==krs.length)throw new Error('Duplicate OKR definitions.');
  const count=value=>Number.isSafeInteger(value)&&value>=0;
  const finite=value=>typeof value==='number'&&Number.isFinite(value);
  const empty=()=>({passed:0,failed:0,interrupted:0,unknown:0,unheard:0,opportunities:0,eligible:0,builds:new Set(),observed:false,partial:false});
  function countsValid(row) {
    return row && ['passed','failed','interrupted','unknown','opportunities'].every(key=>count(row[key])) &&
      Number.isSafeInteger(row.passed+row.failed+row.interrupted+row.unknown) &&
      row.opportunities===row.passed+row.failed+row.interrupted+row.unknown;
  }
  function sum(into,row) {
    for(const key of ['passed','failed','interrupted','unknown','unheard','opportunities']) {
      const value=key==='unheard'?(row[key]??0):row[key];
      if(!Number.isSafeInteger(into[key]+value))throw new Error('Evaluation counts exceed the safe aggregation bound.');
      into[key]+=value;
    }
    into.eligible=into.passed+into.failed;
    into.observed=true;
  }
  function selectedReference(lamp,start,end) {
    // One latest completed primary suite per lamp. Different suites and older
    // runs are retained in the detailed view, never silently pooled here.
    const candidates=(lamp.controlledEvaluations||[]).filter(row=>row.run==='rule_scenes'&&row.group==='rule_scenes'&&
      row.verification==='local_completed_results'&&row.rubric==='expected_A_Q_S'&&
      Date.parse(row.reportedAt)>=start&&Date.parse(row.reportedAt)<end);
    candidates.sort((a,b)=>Date.parse(b.reportedAt)-Date.parse(a.reportedAt));
    if(!candidates.length)return null;
    const row=candidates[0];
    // Equal-time conflicting runs have no deterministic latest truth.
    if(candidates.some(other=>other.reportedAt===row.reportedAt&&JSON.stringify(other)!==JSON.stringify(row)))return null;
    return row;
  }
  function referenceContext(lamp,options) {
    const row=selectedReference(lamp,options.start,options.end);
    if(!row)return null;
    return {lampId:lamp.id,build:row.build,reportedAt:row.reportedAt,
      source:typeof row.source==='string'&&/^https:\/\/github\.com\/autonomous-ai\/lampOS\/issues\/[1-9]\d*#issuecomment-[1-9]\d*$/.test(row.source)?row.source:null,
      played:count(row.played)?row.played:null,scored:count(row.scored)?row.scored:null,
      unscored:count(row.expectations?.unscored)?row.expectations.unscored:null,
      unheard:row.formatVersion==='voiceset/2'&&count(row.unheard)?row.unheard:null,
      formatVersion:['voiceset/1','voiceset/2'].includes(row.formatVersion)?row.formatVersion:null,
      scoringMode:['default','hey_only'].includes(row.scoringMode)?row.scoringMode:null,
      caseSetRevision:typeof row.caseSetRevision==='string'&&/^[a-f0-9]{40}$/.test(row.caseSetRevision)?row.caseSetRevision:null,
      unanswered:count(row.expectations?.A?.scored)&&count(row.expectations?.A?.passed)?row.expectations.A.scored-row.expectations.A.passed:null,
      emptyTranscriptScored:count(row.emptyTranscriptScored)?row.emptyTranscriptScored:null};
  }
  function reference(lamp,kr,start,end) {
    const result=empty();
    if(!kr.expected)return result;
    const row=selectedReference(lamp,start,end);
    if(!row)return result;
    const part=row.expectations?.[kr.expected];
    if(!part||!count(part.passed)||!count(part.scored)||part.passed>part.scored)return result;
    const unheard=row.formatVersion==='voiceset/2'&&count(part.unheard)?part.unheard:0;
    sum(result,{passed:part.passed,failed:part.scored-part.passed,interrupted:0,unknown:0,unheard,opportunities:part.scored+unheard});
    result.builds.add(row.build);
    result.caseSetRevision=typeof row.caseSetRevision==='string'&&/^[a-f0-9]{40}$/.test(row.caseSetRevision)?row.caseSetRevision:null;
    result.scoringMode=['default','hey_only'].includes(row.scoringMode)?row.scoringMode:null;
    result.formatVersion=['voiceset/1','voiceset/2'].includes(row.formatVersion)?row.formatVersion:null;
    return result;
  }
  function everyday(lamp,kr,start,end) {
    const result=empty();
    // The current import can support exactly these software proxy KRs. A
    // categorical diagnostic, general percentage, or undated total is not a KR.
    if(kr.contractState!=='observed_proxy')return result;
    const metric=lamp.metrics?.[kr.sourceMetric];
    if(metric?.source!=='voice_session_numeric_projection')return result;
    const bucketSeconds=lamp.bucketSeconds || 3600;
    if(![3600,86400].includes(bucketSeconds))return result;
    const starts=new Set();
    for(const row of metric.hourly||[]) {
      const at=Date.parse(row.at);
      if(!finite(at)||at % (bucketSeconds*1000)!==0||starts.has(at))return result;
      starts.add(at);
    }
    for(const row of metric.hourly||[]) {
      const at=Date.parse(row.at);
      if(!finite(at)||at<start||at+bucketSeconds*1000>end)continue;
      const source=row.counts;
      const normalized=source&&{passed:source.successes,failed:source.failures,interrupted:source.interruptions,unknown:source.unknown,opportunities:source.opportunities};
      if(!countsValid(normalized))continue;
      sum(result,normalized);
      result.partial=true; // Bounded session scans do not establish full coverage.
    }
    // Snapshot build is not necessarily the build that produced a history row.
    if(result.observed)result.builds.add('historical_build_unrecorded');
    return result;
  }
  function evaluate(lamps,options={}) {
    const start=options.start,end=options.end;
    if(!Array.isArray(lamps)||!finite(start)||!finite(end)||start>=end||!['everyday','controlled'].includes(options.mode))throw new Error('An explicit evaluation scope, time window and evidence mode are required.');
    const unique=new Set();
    for(const lamp of lamps) {
      if(!lamp||typeof lamp.id!=='string'||unique.has(lamp.id))throw new Error('Evaluation lamps must be unique.');
      unique.add(lamp.id);
    }
    let measuredCells=0;
    const output=objectives.map(objective=>{
      const results=krs.filter(kr=>kr.objective===objective.id).map(kr=>{
        const total=empty();
        let reportingLamps=0,observedLamps=0;
        const observations=lamps.map(lamp=>options.mode==='controlled'?reference(lamp,kr,start,end):everyday(lamp,kr,start,end)).filter(row=>row.observed);
        const contributing=observations.filter(row=>row.opportunities>0);
        const incompatible=options.mode==='controlled'&&contributing.length>1&&
          (contributing.some(row=>!row.caseSetRevision||!row.scoringMode||!row.formatVersion)||
            new Set(contributing.map(row=>JSON.stringify([row.caseSetRevision,row.scoringMode,row.formatVersion]))).size!==1);
        for(const row of observations) {
          observedLamps++;
          row.builds.forEach(build=>total.builds.add(build));
          if(incompatible)continue;
          sum(total,row);
          total.partial ||= row.partial;
          if(row.eligible>0)reportingLamps++;
        }
        measuredCells+=reportingLamps;
        const eligible=total.passed+total.failed;
        const denominator=eligible+total.unknown;
        const partial=reportingLamps<lamps.length||total.partial||total.unknown>0||total.unheard>0;
        const value=eligible?total.passed/eligible*100:null;
        let reason='Not instrumented; the source lifecycle and detailed evaluation contract need review.';
        if(kr.contractState==='reference')reason=options.mode==='controlled'?'Latest verified primary rule suite per lamp in this window; earlier runs and other suites remain separate.':'Imported reference scores are excluded from recorded-interaction counts.';
        if(kr.contractState==='observed_proxy')reason='Only dated, valid numeric session outcomes qualify. Full observation coverage, user/test origin, answer intent and historical builds are not established.';
        if(!eligible&&observedLamps)reason='Observed records have no scorable outcomes; unheard, missing or interrupted outcomes are not success.';
        if(total.unheard>0)reason='Unheard quiet lines had no observed input. They remain outside passed, failed and scored totals; the rate covers scored lines only.';
        if(incompatible)reason='Controlled case sets, scoring modes or format versions are unknown or differ across lamps. Counts and rates are not pooled; select one lamp to inspect its latest run.';
        return {...kr,value,status:eligible?(partial?'partial':'measured'):'no_data',
          passed:total.passed,failed:total.failed,interrupted:total.interrupted,unknown:total.unknown,unheard:total.unheard,
          eligible,opportunities:total.opportunities,reportingLamps,expectedLamps:lamps.length,comparable:!incompatible,
          // Fixed test cases and bounded, correlated everyday scans do not
          // justify a population confidence interval. Unknown-outcome bounds
          // below are arithmetic bounds, not a statistical confidence claim.
          builds:[...total.builds].sort(),reason,confidence:null,
          outcomeCoverage:denominator+total.unheard?eligible/(denominator+total.unheard)*100:null,
          rateBounds:denominator?{low:total.passed/denominator*100,high:(total.passed+total.unknown)/denominator*100}:null};
      });
      const measured=results.filter(row=>row.value!==null);
      const measuredCount=results.reduce((sum,row)=>sum+row.reportingLamps,0);
      return {...objective,krs:results,totalKrs:results.length,measuredKrs:measured.length,
        score:measured.length?measured.reduce((sum,row)=>sum+row.value,0)/measured.length:null,
        coverage:lamps.length?measuredCount/(lamps.length*results.length)*100:0};
    });
    const measured=output.filter(objective=>objective.score!==null);
    return {schema:'lamp-okr/1',catalogVersion:VERSION,mode:options.mode,lampCount:lamps.length,
      coverageBasis:'catalog_cells',applicabilityVerified:false,
      totalKrs:krs.length,measuredKrs:output.reduce((sum,objective)=>sum+objective.measuredKrs,0),
      coverage:lamps.length?measuredCells/(lamps.length*krs.length)*100:0,
      score:measured.length?measured.reduce((sum,objective)=>sum+objective.score,0)/measured.length:null,
      objectives:output};
  }
  window.LampOKR=Object.freeze({version:VERSION,objectives:Object.freeze(objectives),krs:Object.freeze(krs),byId,evaluate,referenceContext});
}());
