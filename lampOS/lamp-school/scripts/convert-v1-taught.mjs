// The fifteen moves taught at the school on 1 December 2026 were written for the first lamp software's body: its joint
// names, its units (a share of each servo's calibrated range, -100 to 100, not degrees) and no bound on a move's size
// but the servos'. This brings them over to the body the lamp has now, once, and is kept as the record of how it was
// done. data/taught-v1.json is the file as it was.
//   node scripts/convert-v1-taught.mjs [data/taught-v1.json] [--out src/lamp/taught.json]
//
// - A joint keeps its servo and takes the body's name for it (crates/body/src/lib.rs, the servos' IDs 1 to 5).
// - A key's value becomes its distance from where the first software's lamp sat between moves, which is where a lamp
//   stands now: the body's own clips were brought over from that software's recordings the same way
//   (crates/body/tools/generate_clips.py: offsets from a recording's first frame, laid over the standing pose).
// - Its units become counts as that generator makes them (RANGE there: each servo's calibrated range, the same numbers
//   as the first software's hal/calibration/robots/hal_follower/hal.json), and counts degrees (4,096 a turn). The
//   head's pitch changes sign: up is fewer counts, and a pose here counts up as positive (src/lamp/body.ts).
// - A piece of one of the lamp's recordings becomes the same piece of the body's clip of it, which the generator made
//   smaller and a little slower (data.rs says by how much above each clip): its times and its size are carried over.
// - Then the whole move is made smaller by one factor, the largest (1 at most) at which the body's checks pass it
//   untouched at the wide reach (body.ts WIDE): no joint past its reach, the body never leaning past its tip-over
//   bound, and the move, slowed to each joint's own top speed, still 10 s or less. Its light, its sounds, its name and
//   its words stay as they were. A move that ended held now ends standing, as every move on this body does.
import { readFileSync, writeFileSync } from 'node:fs';
import { DEG, TODAY } from '../src/lamp/body.ts';
import { fitted, made } from '../src/lamp/motion.ts';

const args = process.argv.slice(2);
const flag = (name) => { const at = args.indexOf(name); return at >= 0 ? args.splice(at, 2)[1] : undefined; };
const out = flag('--out') || 'src/lamp/taught.json';
const from = args[0] || 'data/taught-v1.json';

const RANGE = { base_yaw: [847, 3275], base_pitch: [0, 4095], elbow_pitch: [0, 4095], wrist_roll: [621, 3254], wrist_pitch: [1464, 3071] };
const SAT = { base_yaw: -2.4, base_pitch: 29.8, elbow_pitch: 27.1, wrist_pitch: -26.3, wrist_roll: 8.2 };      // where the first software's lamp sat (its page's HOME)
const NOW = { wrist_pitch: 'pitch', wrist_roll: 'roll', base_yaw: 'yaw', base_pitch: 'shoulder', elbow_pitch: 'elbow' };
// (the body's clip of each recording these drafts build on: how much of the recording's size, and its frame time
// against the recording's 50 ms; crates/body/src/clips/data.rs, the line above each clip)
const CLIP = { nod: { now: 'nod', size: 0.40, ms: 52 }, headshake: { now: 'headshake', size: 0.35, ms: 51 } };
const tenth = (value) => { const rounded = Math.round(value * 10) / 10; return rounded === 0 ? 0 : rounded; };
const hundredth = (value) => Math.round(value * 100) / 100;

const degrees = (joint, value, factor) => {
  const [low, high] = RANGE[joint];
  const counts = ((value - SAT[joint]) * (high - low)) / 200;
  return tenth(counts * DEG * (joint === 'wrist_pitch' ? -1 : 1) * factor);
};
function brought(draft, factor) {
  const parts = draft.parts.map((part) => {
    if (part.keys) {
      return { keys: part.keys.map((key) => {
        const now = { at: key.at };
        for (const joint of Object.keys(NOW)) if (typeof key[joint] === 'number') now[NOW[joint]] = degrees(joint, key[joint], factor);
        if (key.ease) now.ease = key.ease;
        return now;
      }) };
    }
    if (part.clip) {
      const clip = CLIP[part.clip];
      if (!clip) throw new Error(`no clip of the body's is known for the recording "${part.clip}"`);
      const pace = clip.ms / 50;
      return { clip: clip.now,
        ...(part.from !== undefined ? { from: hundredth(part.from * pace) } : {}), ...(part.to !== undefined ? { to: hundredth(part.to * pace) } : {}),
        ...(part.speed !== undefined ? { speed: hundredth(part.speed * pace) } : {}),
        size: hundredth(((part.size ?? 1) * factor) / clip.size),
        ...(part.mirror ? { mirror: true } : {}), ...(part.repeat !== undefined ? { repeat: part.repeat } : {}) };
    }
    return { hold: part.hold };
  });
  return { parts, ...(draft.light ? { light: draft.light } : {}), ...(draft.sounds ? { sounds: draft.sounds } : {}) };
}

const moves = JSON.parse(readFileSync(from, 'utf8'));
const done = [];
console.log('move          factor  lasts   leans    as any lamp takes it today');
for (const move of moves) {
  let kept = null;
  for (let hundredths = 100; hundredths >= 5 && !kept; hundredths -= 1) {
    const factor = hundredths / 100;
    const draft = brought(move.draft, factor);
    const { motion, report } = made(draft);
    if (motion && report.ok && !report.notes.some((note) => /past what it may reach/.test(note))) kept = { factor, draft, motion, report };
  }
  if (!kept) throw new Error(`"${move.label}" passes the body's checks at no size`);
  const today = fitted(kept.motion, TODAY).factor;
  console.log(`${move.label.padEnd(12)}  ${kept.factor.toFixed(2)}   ${String(kept.report.seconds).padStart(5)} s ${String(kept.report.lean).padStart(5)} mm   ${today.toFixed(2)} of that`);
  done.push({ name: move.name, label: move.label, title: move.title, mark: move.mark, draft: kept.draft });
}
writeFileSync(out, `${JSON.stringify(done, null, 1)}\n`);
console.log(`${done.length} move(s) written to ${out}`);
