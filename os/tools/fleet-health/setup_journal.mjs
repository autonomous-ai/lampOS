// Journal grammar pinned to PR #9013 source 0bc0d7355a9f9e8d8b8a8ba457119c9d81c2430d.
// These are diagnostic line counts, never setup attempts or verified successes.
// The caller supplies only entries inside its declared observation window.
// A moved lamp's parts log as pai-*; a lamp not yet moved to the new OS logs the
// same lines as lamp-*. Both are read, from either unit name.
const VOICE='(?:pai|lamp)-voice', EYES='(?:pai|lamp)-eyes', CLOUD='(?:pai|lamp)-cloud';

// crates/voice/src/onboarding.rs:210-265, 405-422, 7473-7480. Tool arguments
// can contain arbitrary words: accept only these mechanism IDs and outcomes.
const STEP='(?:where_you_sit|who_you_are|how_you_sound|touch|privacy|giving_way|room_sounds|face_expressions|preferences|try_skill|make_skill)';
const OUTCOME='(?:done|skipped|failed|not_available|later)';
const TOOL_OUTCOME='(?:done|skipped|failed|not_available|later|none)';
const UINT='(?:0|[1-9][0-9]{0,19})';
// Dynamic error text is neither captured nor retained. The surrounding syntax,
// step and outcome are still required, and entry() rejects controls/large lines.
const REFUSED='refused \\([^\\r\\n]{1,2048}\\)';
const toolStep=`(?:${STEP}|none)?`;
const redoStep=`(?:${STEP}|all|none)?`;
const voicePatterns=[
  ['toolNoted',new RegExp(`^${VOICE}: onboarding: setup_step step ${toolStep} outcome ${TOOL_OUTCOME}: noted$`)],
  ['toolRefused',new RegExp(`^${VOICE}: onboarding: setup_step step ${toolStep} outcome ${TOOL_OUTCOME}: ${REFUSED}$`)],
  ['redoToolNoted',new RegExp(`^${VOICE}: onboarding: redo_setup step ${redoStep} outcome ${TOOL_OUTCOME}: noted$`)],
  ['redoToolRefused',new RegExp(`^${VOICE}: onboarding: redo_setup step ${redoStep} outcome ${TOOL_OUTCOME}: ${REFUSED}$`)],
  // crates/voice/src/onboarding.rs:4491, 5354, 5907, 5919.
  ['reasked',new RegExp(`^${VOICE}: onboarding: ${STEP} not done \\(${OUTCOME}\\): asked again, coached, time ${UINT}: every walk step is needed$`)],
  ['reasked',new RegExp(`^${VOICE}: onboarding: ${STEP}: nothing said in ${UINT} s: asked again, coached, time ${UINT}$`)],
  ['paused',new RegExp(`^${VOICE}: onboarding: paused by voice: nothing asked until they carry on$`)],
  ['resumed',new RegExp(`^${VOICE}: onboarding: carried on by voice$`)]
];

// crates/eyes/src/required_face/runtime.rs:41-61, 1073, 1358 and
// crates/eyes/src/required_face/trial.rs:34-43. A face admission is not a setup
// start; these messages have no setup identity or successful setup terminal.
const GEOMETRY='(?:NoFace|MultipleFaces|Invalid|NativeUnavailable|LowScore|Small|Clipped|Turned)';
const STALL=`(?:Notice|CuePlayback|Camera|Geometry\\(${GEOMETRY}\\)|Pose|Distance|Print|Gallery|Capture|Storage)`;
const eyesPatterns=[
  ['faceAdmitted',new RegExp(`^${EYES}: required-face Admitted \\{ at_us: ${UINT} \\}$`)],
  ['faceStalled',new RegExp(`^${EYES}: required-face Stalled \\{ reason: ${STALL} \\}$`)],
  ['faceFailed',new RegExp(`^${EYES}: required-face Failed \\{ reason: ${STALL} \\}$`)]
];

// crates/cloud/src/onboarding_step.rs:175-190, onboarding_done.rs:127-137,
// online.rs:919 and main.rs:35. Step logs omit outcome and event time. A done
// date survives whole-walk redo; delivery may repeat after a restart. Neither
// journal timestamps nor the logged walk/date values repair those ambiguities.
const stepWriteFailure='(?:, not kept \\([^\\r\\n]{1,2048}\\): tried again after a restart)?';
const doneKept='(?:kept|not kept \\([^\\r\\n]{1,2048}\\): said again after a restart)';
const cloudPatterns=[
  ['cloudStepHanded',new RegExp(`^${CLOUD}: onboarding\\.step: ${STEP} handed to the client, walk ${UINT}${stepWriteFailure}$`)],
  ['cloudStepNotHanded',new RegExp(`^${CLOUD}: onboarding\\.step: ${STEP} not handed to the client, not tried again, walk ${UINT}${stepWriteFailure}$`)],
  ['cloudDoneHanded',new RegExp(`^${CLOUD}: onboarding\\.done: handed to the client, at ${UINT}$`)],
  ['cloudDoneAcked',new RegExp(`^${CLOUD}: onboarding\\.done: acked by the broker, at ${UINT} ${doneKept}$`)]
];

const COUNT_KEYS=Object.freeze([
  'toolNoted','toolRefused','redoToolNoted','redoToolRefused','paused','resumed','reasked',
  'faceAdmitted','faceStalled','faceFailed',
  'cloudStepHanded','cloudStepNotHanded','cloudDoneHanded','cloudDoneAcked'
]);
const MAX_COUNT=1_000_000_000;
const PATTERNS=new Map([['pai-voice',voicePatterns],['lamp-voice',voicePatterns],['pai-eyes',eyesPatterns],
  ['lamp-eyes',eyesPatterns],['pai-cloud',cloudPatterns],['lamp-cloud',cloudPatterns]]);

export function createSetupReducer() {
  const counts=Object.fromEntries(COUNT_KEYS.map(key=>[key,0]));
  let countLimit='not_reached';
  return {
    entry(input) {
      if(!input || typeof input!=='object')return;
      // No input entry, timestamp, PID, walk ID, face timing or message is kept.
      const {unit,message}=input;
      if(typeof message!=='string' || message.length>4096 || /[\u0000-\u001f\u007f-\u009f]/.test(message))return;
      const patterns=PATTERNS.get(unit);
      if(!patterns)return;
      for(const [key,pattern] of patterns) {
        if(!pattern.test(message))continue;
        if(counts[key]<MAX_COUNT)counts[key]++;
        else countLimit='reached';
        break;
      }
    },
    finish() {
      return {
        diagnostics:{
          ...counts,
          counting:'matching_journal_lines',
          attemptBoundary:'unavailable',
          replayOrRedo:'not_distinguishable',
          countLimit
        },
        // tools/fleet-health/experience.js:14 requires every started setup and
        // verified completion <=5 minutes without silent failure. These logs
        // establish none of those counts. Zero here is an absent denominator,
        // not a measured zero, and always remains incomplete and unqualified.
        fields:{method:'journal_setup_diagnostics_v1',passed:0,opportunities:0,unknown:0,complete:false}
      };
    }
  };
}
