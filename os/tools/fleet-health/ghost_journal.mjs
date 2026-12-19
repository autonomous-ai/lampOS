// Read-only journal reduction; no files, network, device access or retained text.
// Grammar reviewed at 8ef02c6d987b26c42906b5009f4077526a727d4d:
// crates/eyes/src/bus_out.rs:764-778 clamps face heights to the picture;
// bus_out.rs:896-902 logs only a rise, before an unchecked bus publication.
// crates/eyes/src/away.rs:229-239 formats face/voice/nothing as below.
// A blind gap does not reset bus_out's said_someone. Neither interval ends,
// continuous camera coverage nor real-world empty labels exist in these lines.
// tools/fleet-health/experience.js:15 names a different, labelled-episode method.

const PREFIX='pai-eyes: someone at the lamp';
const FACE_PREFIX=`${PREFIX} (face, `;
const FACE_SUFFIX=' of the picture tall)';
const MERGE_US=60_000_000;
const MAX_COUNT=1_000_000_000;
const VOICE=101, NOTHING=102;

// A moved lamp's eyes are pai-eyes. A lamp not yet moved to the new OS logs the
// same lines as lamp-eyes: they are read as pai-eyes' own.
export const isEyes=unit=>unit==='pai-eyes'||unit==='lamp-eyes';
// An eyes line in pai-eyes' words, or null for any other unit or a non-string.
export function eyesLine(unit,message) {
  if(!isEyes(unit)||typeof message!=='string')return null;
  return message.startsWith('lamp-eyes: ')?`pai-eyes${message.slice('lamp-eyes'.length)}`:message;
}

// Only a bounded numeric key leaves this parser: 101 two-decimal heights and
// two causes. Height zero is possible after rounding a small clamped face.
function markerKey(message) {
  if(message===`${PREFIX} (voice)`)return VOICE;
  if(message===`${PREFIX} (nothing)`)return NOTHING;
  if(message.length!==FACE_PREFIX.length+4+FACE_SUFFIX.length ||
      !message.startsWith(FACE_PREFIX) || !message.endsWith(FACE_SUFFIX))return -1;
  const height=message.slice(FACE_PREFIX.length,FACE_PREFIX.length+4);
  if(!/^(?:0\.[0-9]{2}|1\.00)$/.test(height))return -1;
  return Math.round(Number(height)*100);
}

export function createGhostReducer() {
  const counts={markers:0,clusters:0,faceMarkers:0,voiceMarkers:0,unknownCauseMarkers:0,
    duplicates:0,malformedMarkers:0,timestampReversals:0,invalidTimestamps:0,ignoredEntries:0};
  let counterState='exact',previousAt=null;
  // Deduplication is only for the current marker timestamp, regardless of
  // intervening unrelated lines. It never retains a timestamp history or PID.
  const keysAtPreviousTime=new Uint8Array(NOTHING+1);
  function increment(key) {
    if(counts[key]<MAX_COUNT)counts[key]++;
    else counterState='saturated';
  }
  function entry({atUs,unit,message}={}) {
    const said=eyesLine(unit,message);
    if(said===null) {
      increment('ignoredEntries');return;
    }
    const key=markerKey(said);
    if(key<0) {
      increment(said.startsWith(PREFIX)?'malformedMarkers':'ignoredEntries');return;
    }
    if(!Number.isSafeInteger(atUs) || atUs<0) {
      increment('invalidTimestamps');return;
    }
    if(atUs===previousAt && keysAtPreviousTime[key]) {
      increment('duplicates');return;
    }
    // This is a streaming, arrival-order point-cluster count, never occupied
    // intervals. A reversal starts another segment rather than inventing an
    // ordering or joining across an uncertain clock boundary. After a later
    // timestamp, an older repeated line cannot be deduplicated with bounded
    // one-timestamp state; it is another observation and a reversal.
    if(previousAt!==null && atUs<previousAt)increment('timestampReversals');
    if(previousAt===null || atUs<previousAt || atUs-previousAt>MERGE_US)increment('clusters');
    if(atUs!==previousAt)keysAtPreviousTime.fill(0);
    keysAtPreviousTime[key]=1;
    previousAt=atUs;
    increment('markers');
    increment(key===VOICE?'voiceMarkers':key===NOTHING?'unknownCauseMarkers':'faceMarkers');
  }
  function finish() {
    return {
      diagnostics:{...counts,counting:'consecutive_rising_markers_60s',counterState},
      fields:{method:'journal_presence_markers_v1',events:counts.clusters,
        durationSeconds:null,unknown:1,complete:false}
    };
  }
  return {entry,finish};
}
