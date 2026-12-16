// The virtual lamp with no relay key has no chat model and no agent: this stands in for both, so a program that asks runs as on a lamp.
//
// - think fast: lamp-tasks' think socket (one JSON line in, one out) answers one fixed line, after 0.8 s as a model takes. The request and reply shapes and the refusals of a bad
//   line are lamp-tasks' (crates/tasks/src/think.rs).
// - think slow: the two task sockets the kit's bridge asks (request.sock and voice.sock: status, prepare, confirm, get_task, get_observation, as
//   dev/bridge/src/slow.rs reads them) keep a task that is queued, starting, working and, after 3 s, answered with one fixed plan, so the REAL
//   bridge publishes its own think/slow/events. Nothing is run and nothing is said, `say` included.
//
//     node think-standin.mjs THINK_SOCKET TASKS_DIR        (the entrypoint runs it, on a lamp with no relay key only)
import { randomBytes } from 'node:crypto';
import { chmodSync, rmSync } from 'node:fs';
import net from 'node:net';
import { join } from 'node:path';

const TEXT = 'Time for a short walk.'; // what `lm sim` answers too
// and its think slow: as long as a lamp's plan, so what a program does with it (say it, wait) takes as long
const ANSWER = 'Here is a stand-in plan, as no agent runs here. Tomorrow looks sunny, 24 C. This evening, first take a short walk '
  + 'while it is still light. Then cook something simple and eat it away from your desk. Last, read for twenty minutes '
  + 'with the lamp dimmed warm, and go to bed early.';
const FAST_MS = 800; // a lamp's think fast, as recorded; a refusal is at once
const [path, tasksDir] = process.argv.slice(2);
if (!path || !tasksDir) { console.error('usage: think-standin.mjs THINK_SOCKET TASKS_DIR'); process.exit(2); }

const answerTo = (line) => {
  let ask;
  try { ask = JSON.parse(line); } catch { return { error: 'invalid_request' }; }
  const text = (value, most) => typeof value === 'string' && Buffer.byteLength(value) <= most;
  const ok = ask && typeof ask === 'object' && !Array.isArray(ask)
    && Object.keys(ask).every((key) => ['prompt', 'system', 'persona'].includes(key))
    && text(ask.prompt, 8192) && ask.prompt.trim() !== ''
    && (ask.system == null || text(ask.system, 4096))
    && (ask.persona === undefined || typeof ask.persona === 'boolean');
  return ok ? { text: TEXT } : { error: 'invalid_request' };
};

const store = randomBytes(16).toString('hex');
const tasks = new Map(); // id -> when it was confirmed (null: only prepared); the newest 64
let revision = 0;
let last = 0;

// A task by its age: queued, then starting, then working, then idle with its answer.
const detail = (id) => {
  const confirmed = tasks.get(id);
  const age = confirmed === null ? -1 : Date.now() - confirmed;
  const state = age < 0 ? 'prepared' : age < 500 ? 'queued' : age < 1500 ? 'pending' : 'accepted';
  const observations = age < 1500 ? [] : age < 3000 ? [{ id: 1, digest: 'working', state: 'working' }] : [{ id: 2, digest: 'answered', state: 'idle' }];
  return { task: { id, dispatch: { state } }, observations };
};

const taskAnswerTo = (line) => {
  let ask;
  try { ask = JSON.parse(line); } catch { return { ok: false, error: 'bad_request' }; }
  const ok = (more) => ({ ok: true, store_id: store, revision, ...more });
  const known = tasks.has(ask?.id);
  switch (ask?.op) {
    case 'status': return ok({ summary: { session_id: 'stand-in' } });
    case 'targets': return ok({ targets: [{ alias: 'lamp', engine: 'stand-in' }] });
    case 'list': case 'work_list': return ok({ tasks: [] });
    case 'prepare':
      revision += 1;
      tasks.set(++last, null);
      tasks.delete(last - 64);
      return ok({ id: last, prepared_digest: `stand-in-${last}` });
    case 'confirm':
      if (!known || ask.prepared_digest !== `stand-in-${ask.id}`) return { ok: false, error: 'bad_request' };
      revision += 1;
      tasks.set(ask.id, tasks.get(ask.id) ?? Date.now());
      return ok({ id: ask.id, queued: true });
    case 'get_task': return known ? ok(detail(ask.id)) : { ok: false, error: 'not_found' };
    case 'get_observation':
      return known && detail(ask.id).observations[0]?.id === ask.observation_id
        ? ok({ id: ask.id, observation: { id: 2, digest: 'answered' }, data: { state: 'idle', answer: ANSWER } })
        : { ok: false, error: 'not_found' };
    default: return { ok: false, error: 'bad_request', message: 'the virtual lamp has no agent: only a think slow task is stood in for' };
  }
};

// One JSON line in, one out, on a private socket at `socket`; a line of `most` bytes or more is refused.
const serve = (socket, most, answer, tooLarge) => {
  rmSync(socket, { force: true });
  net.createServer((client) => {
    let heard = Buffer.alloc(0);
    client.setTimeout(5000, () => client.destroy());
    client.on('error', () => client.destroy());
    client.on('data', (chunk) => {
      heard = Buffer.concat([heard, chunk]);
      const end = heard.indexOf(10);
      const reply = end >= 0 && end < most ? answer(heard.subarray(0, end).toString()) : heard.length > most ? tooLarge : null;
      if (!reply) return;
      client.removeAllListeners('data'); // one line, one reply
      setTimeout(() => client.end(`${JSON.stringify(reply)}\n`), reply.text ? FAST_MS : 0);
    });
  }).listen(socket, () => chmodSync(socket, 0o600));
};

serve(path, 16384, answerTo, { error: 'request_too_large' });
for (const name of ['request.sock', 'voice.sock']) serve(join(tasksDir, name), 65536, taskAnswerTo, { ok: false, error: 'bad_request' });
