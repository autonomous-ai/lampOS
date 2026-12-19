// A real chat with the lamp from the command line, against a backend that is running: each argument is one thing said,
// in order, in one chat. Every event is printed with its time since that turn began; a try is one line (what it is), not
// its poses. At the end, each turn's seconds to the lamp's first word, to its try, and to the end.
//   node scripts/try-agent.mjs "a sneaky peek round the corner" "slower at the start, then pop out" "good lamp"
//   PAI_SCHOOL_PORT=8811 node scripts/try-agent.mjs --reads "nod like you really mean it"
//   node scripts/try-agent.mjs --ai=deepseek "a sneaky peek"       (which AI answers: an id GET /api/health lists)
// --reads prints what each try is, joint by joint. --json prints each event as it came (poses left out).
import { setting } from '../server/setting.ts';

const flags = new Set(process.argv.slice(2).filter((one) => one.startsWith('--')));
const turns = process.argv.slice(2).filter((one) => !one.startsWith('--'));
const at = `http://127.0.0.1:${setting('PORT') || 8810}`;
const ai = [...flags].find((one) => one.startsWith('--ai='))?.slice(5);
if (!turns.length) {
  console.error('Say something: node scripts/try-agent.mjs "a sneaky peek round the corner" "slower" "good lamp"');
  process.exit(2);
}
const post = (path, body) => fetch(at + path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });

const health = await fetch(`${at}/api/health`).then((r) => r.json()).catch(() => null);
if (!health) { console.error(`No backend on ${at}. Start one: node server/index.ts`); process.exit(1); }
console.log(`backend ${at}: model ${health.model}, effort ${health.effort}, ${health.ready ? 'ready' : `not ready (${health.why})`}`);
console.log(`AIs offered: ${(health.ais || []).map((one) => `${one.id}${one.ready ? '' : ' (not ready)'}`).join(', ')}; answering: ${ai || health.ai}`);
const chat = await post('/api/chats', {}).then((r) => r.json());
console.log(`chat ${chat.id}\n`);

const table = [];
for (const [n, text] of turns.entries()) {
  console.log(`you: ${text}`);
  const began = performance.now();
  const since = () => `${((performance.now() - began) / 1000).toFixed(2).padStart(6)}s`;
  const marks = { word: null, attempt: null, kept: null, done: null, tries: 0, refused: 0 };
  const response = await post(`/api/chats/${chat.id}/say`, ai ? { text, ai } : { text });
  if (!response.ok || !response.body) { console.log(`  ${since()}  HTTP ${response.status}: ${await response.text()}`); continue; }
  let rest = '', typed = '';
  const reader = response.body.getReader(), decoder = new TextDecoder();
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    rest += decoder.decode(value, { stream: true });
    const blocks = rest.split('\n\n');
    rest = blocks.pop() ?? '';
    for (const block of blocks) {
      const line = block.split('\n').find((one) => one.startsWith('data: '));
      if (!line) continue;
      const event = JSON.parse(line.slice(6));
      const seconds = (performance.now() - began) / 1000;
      if (flags.has('--json')) { console.log(`  ${since()}  ${JSON.stringify(event.type === 'attempt' ? { ...event, motion: { ...event.motion, frames: `<${event.motion.frames.length} poses>` } } : event)}`); }
      if (event.type === 'delta') {
        if (marks.word === null) marks.word = seconds;
        typed += event.text;
      } else if (event.type === 'text') {
        if (marks.word === null) marks.word = seconds;
        typed = '';
        console.log(`  ${since()}  lamp: ${event.text.replace(/\n+/g, ' / ')}`);
      } else if (event.type === 'doing') console.log(`  ${since()}  (${event.what})`);
      else if (event.type === 'attempt') {
        if (marks.attempt === null) marks.attempt = seconds;
        marks.tries += 1;
        const { motion, report } = event;
        const light = motion.light.map((key) => `${key.effect} ${key.color}`).join(', ');
        const sounds = motion.sounds.map((cue) => `${cue.sound}@${cue.t}`).join(', ');
        console.log(`  ${since()}  TRY ${event.n}: ${report.seconds} s, ${motion.frames.length} poses, leans ${report.lean} mm, asked ${report.asked} deg/s | light: ${light}${sounds ? ` | sounds: ${sounds}` : ''}`);
        for (const note of report.notes) console.log(`            note: ${note}`);
        if (flags.has('--reads')) for (const read of report.reads) console.log(`            ${read}`);
      } else if (event.type === 'refused') {
        marks.refused += 1;
        console.log(`  ${since()}  REFUSED: ${event.problems.join(' ')}`);
      } else if (event.type === 'kept') {
        marks.kept = seconds;
        console.log(`  ${since()}  KEPT try ${event.n} as "${event.label}" (${event.name}; ${event.mark}): ${event.title}`);
      } else if (event.type === 'error') console.log(`  ${since()}  ERROR: ${event.message}`);
      else if (event.type === 'done') {
        marks.done = seconds;
        if (typed.trim()) console.log(`  ${since()}  lamp (unfinished): ${typed}`);
        console.log(`  ${since()}  done`);
      }
    }
  }
  table.push({ n: n + 1, text, ...marks });
  console.log('');
}
const s = (value) => (value === null ? '   -  ' : `${value.toFixed(1).padStart(5)}s`);
console.log('turn  first word   try      kept     done     tries refused  said');
for (const row of table) console.log(`${String(row.n).padStart(3)}   ${s(row.word)}     ${s(row.attempt)}   ${s(row.kept)}   ${s(row.done)}   ${String(row.tries).padStart(3)}   ${String(row.refused).padStart(3)}     ${row.text.slice(0, 60)}`);
