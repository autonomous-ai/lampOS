// The lamp's own moves, brought in from the V1 lamp: the 29 recordings its HAL plays (hal/recordings/*.csv at this
// repository's root, captured from a person steering a lamp), packed into src/lamp/recordings.json for the page and the
// agent.
// The recordings themselves are not kept a second time in this folder. Run again when they change:
//   node scripts/import-recordings.mjs [path/to/hal/recordings]
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const from = resolve(process.argv[2] || join(root, '..', '..', 'hal', 'recordings'));
const COLUMNS = ['base_yaw.pos', 'base_pitch.pos', 'elbow_pitch.pos', 'wrist_pitch.pos', 'wrist_roll.pos'];

const out = {};
for (const file of readdirSync(from).filter((name) => name.endsWith('.csv')).sort()) {
  const text = readFileSync(join(from, file), 'utf8');
  const [head, ...lines] = text.trim().split(/\r?\n/);
  const names = head.split(',');
  if (names[0] !== 'timestamp' || COLUMNS.some((column) => !names.includes(column))) throw new Error(`${file}: not a HAL recording (${head})`);
  const at = COLUMNS.map((column) => names.indexOf(column));
  const rows = lines.map((line) => line.split(',').map(Number));
  const times = rows.map((row) => row[0]);
  // (HAL records at 20 a second: a file that is not evenly timed keeps its own times)
  const step = (times[times.length - 1] - times[0]) / (times.length - 1);
  const even = times.every((t, i) => Math.abs(t - (times[0] + i * step)) < 0.004);
  out[file.slice(0, -4)] = {
    hz: even ? Math.round((1 / step) * 100) / 100 : null,
    ...(even ? {} : { times: times.map((t) => Math.round((t - times[0]) * 1000) / 1000) }),
    frames: rows.map((row) => at.map((i) => Math.round(row[i] * 100) / 100)),
  };
}
writeFileSync(join(root, 'src', 'lamp', 'recordings.json'), JSON.stringify(out));
const frames = Object.values(out).reduce((sum, one) => sum + one.frames.length, 0);
console.log(`${Object.keys(out).length} recordings, ${frames} frames, from ${from}`);
console.log(Object.entries(out).filter(([, one]) => one.hz !== 20).map(([name, one]) => `${name}: ${one.hz ?? 'uneven'} Hz`).join('\n') || 'all at 20 Hz');
