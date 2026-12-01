// The skills taught at the school itself, out of a backend's log and into the page: src/lamp/taught.json.
// A backend run with LAMP_SCHOOL_LOG=1 prints every tool call of every chat (server/mcp.ts): the draft of each try, and
// what was kept under which name. This reads such a log and writes, for each skill kept, its name and the draft of the
// try that was kept: the move itself is made from the draft when the page loads (src/lamp/skills.ts), so it is checked
// against the lamp's limits every time, like any other.
//   node scripts/export-taught.mjs <log> [--only "Big sneeze,Peekaboo"] [--not "Cobra"] [--out src/lamp/taught.json]
import { readFileSync, writeFileSync } from 'node:fs';
import { CLIPS, made } from '../src/lamp/moves.ts';
import { MARKS, wordOf } from '../src/lamp/skills.ts';

const args = process.argv.slice(2);
const flag = (name) => { const at = args.indexOf(name); return at >= 0 ? args.splice(at, 2)[1] : undefined; };
const list = (text) => new Set((text || '').split(',').map((one) => one.trim().toLowerCase()).filter(Boolean));
const only = list(flag('--only')), not = list(flag('--not')), out = flag('--out') || 'src/lamp/taught.json';
if (!args[0]) { console.error('node scripts/export-taught.mjs <log> [--only a,b] [--not c] [--out file]'); process.exit(2); }

const lines = readFileSync(args[0], 'utf8').split('\n');
const chats = new Map();          // chat -> { tries: Map<n, draft>, kept: {n, label, title, mark} | null, at }
const order = [];
for (let i = 0; i < lines.length; i += 1) {
  const call = /^\[tool\] (\S+) (try_move|keep_skill) (\{.*\})$/.exec(lines[i]);
  if (!call) continue;
  const said = /^\[tool\]\s+(answered|refused): (.*)$/.exec(lines[i + 1] || '');
  if (!said || said[1] !== 'answered') continue;
  const [, id, tool, raw] = call;
  const chat = chats.get(id) || { tries: new Map(), kept: null };
  chats.set(id, chat);
  const given = JSON.parse(raw);
  if (tool === 'try_move') {
    const n = /^Try (\d+) is playing/.exec(said[2]);
    if (n) chat.tries.set(Number(n[1]), given);
  } else {
    const n = /^Kept try (\d+) as "(.*)"\./.exec(said[2]);
    if (n) { chat.kept = { n: Number(n[1]), label: n[2], title: String(given.title || n[2]), mark: MARKS.includes(given.mark) ? given.mark : 'spark' }; order.push(id); }
  }
}
const skills = new Map();          // by name: a name kept again is the later one
for (const id of order) {
  const chat = chats.get(id);
  const draft = chat.tries.get(chat.kept.n);
  const key = chat.kept.label.toLowerCase();
  if (!draft || (only.size && !only.has(key)) || not.has(key)) continue;
  const name = wordOf(chat.kept.label);
  if (CLIPS[name]) { console.error(`"${chat.kept.label}" would be called ${name}, which is one of the lamp's own recordings: left out`); continue; }
  const { move, report } = made(draft);
  if (!move || !report.ok) { console.error(`"${chat.kept.label}" no longer passes the lamp's checks: ${report.problems.join(' ')}`); continue; }
  skills.delete(name);
  skills.set(name, { name, label: chat.kept.label, title: chat.kept.title, mark: chat.kept.mark, draft });
  console.log(`${chat.kept.label.padEnd(12)} ${String(report.seconds).padStart(5)} s  leans ${String(report.lean).padStart(5)} mm  ${chat.kept.title}`);
}
writeFileSync(out, `${JSON.stringify([...skills.values()], null, 1)}\n`);
console.log(`${skills.size} skill(s) written to ${out}`);
