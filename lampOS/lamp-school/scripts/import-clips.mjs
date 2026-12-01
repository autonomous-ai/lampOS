// The lamp's own moves, brought in from the lamp's body: the clips it plays as gestures (crates/body/src/clips/data.rs,
// generated there from the old runtime's recordings, made smaller and slower for this body). Each is frames of offsets
// in encoder counts from the pose a standing lamp is in, for head pitch, head roll, base yaw, shoulder and elbow, a
// fixed time apart, beginning and ending at nothing. They are packed as they are into src/lamp/clips.json for the page
// and the agent. Run again when the body's clips change:
//   node scripts/import-clips.mjs [path/to/crates/body/src/clips/data.rs]
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const from = resolve(process.argv[2] || join(root, '..', 'crates', 'body', 'src', 'clips', 'data.rs'));
const text = readFileSync(from, 'utf8');

// (the clips the body plays by name: `ALL`. A clip's `_WHOLE`, all of its recording for the liveliest setting, is not one.)
const listed = /pub const ALL: \[&Clip; (\d+)\] = \[([^\]]+)\];/.exec(text);
if (!listed) throw new Error(`${from}: no list of the body's clips (ALL)`);
const names = listed[2].split(',').map((one) => one.trim().replace(/^&/, '')).filter(Boolean);
if (names.length !== Number(listed[1])) throw new Error(`${from}: ALL says ${listed[1]} clips and lists ${names.length}`);

const out = {};
for (const constant of names) {
  const block = new RegExp(`pub const ${constant}: Clip = Clip \\{\\s*name: "([a-z0-9_-]+)",\\s*step_ms: (\\d+),\\s*frames: &\\[([\\s\\S]*?)\\n    \\],\\n\\};`).exec(text);
  if (!block) throw new Error(`${from}: no clip ${constant}`);
  const frames = [...block[3].matchAll(/\[\s*(-?\d+),\s*(-?\d+),\s*(-?\d+),\s*(-?\d+),\s*(-?\d+)\s*\]/g)].map((frame) => frame.slice(1, 6).map(Number));
  const nothing = (frame) => frame.every((value) => value === 0);
  if (frames.length < 2 || !nothing(frames[0]) || !nothing(frames[frames.length - 1])) throw new Error(`${block[1]}: a clip begins and ends at nothing`);
  out[block[1]] = { step_ms: Number(block[2]), frames };
}

// (a clip a line, so that a change in the body's clips reads as one)
const lines = Object.entries(out).map(([name, clip]) => `  ${JSON.stringify(name)}: ${JSON.stringify(clip)}`);
writeFileSync(join(root, 'src', 'lamp', 'clips.json'), `{\n${lines.join(',\n')}\n}\n`);
const frames = Object.values(out).reduce((sum, one) => sum + one.frames.length, 0);
console.log(`${Object.keys(out).length} clips, ${frames} frames, from ${from}`);
for (const [name, clip] of Object.entries(out)) {
  const far = [0, 1, 2, 3, 4].map((i) => Math.max(...clip.frames.map((frame) => Math.abs(frame[i]))));
  console.log(`  ${name.padEnd(13)} ${String(clip.frames.length).padStart(3)} frames ${String(clip.step_ms).padStart(2)} ms apart, ${(((clip.frames.length - 1) * clip.step_ms) / 1000).toFixed(1).padStart(4)} s; farthest ${far.join(', ')}`);
}
