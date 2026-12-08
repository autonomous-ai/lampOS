// The virtual lamp with no relay key has no chat model: this answers lamp-tasks' think socket (`think/fast`: one JSON line in, one out) with one
// fixed line, so a program that asks runs as on a lamp. The request and reply shapes and the refusals of a bad line are lamp-tasks' (crates/tasks/src/think.rs).
//
//     node think-standin.mjs SOCKET        (the entrypoint runs it, on a lamp with no relay key only)
import { chmodSync, rmSync } from 'node:fs';
import net from 'node:net';

const TEXT = 'Time for a short walk.'; // what `lm sim` answers too
const path = process.argv[2];
if (!path) { console.error('usage: think-standin.mjs SOCKET'); process.exit(2); }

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

rmSync(path, { force: true });
net.createServer((client) => {
  let heard = Buffer.alloc(0);
  client.setTimeout(5000, () => client.destroy());
  client.on('error', () => client.destroy());
  client.on('data', (chunk) => {
    heard = Buffer.concat([heard, chunk]);
    const end = heard.indexOf(10);
    const reply = end >= 0 && end < 16384 ? answerTo(heard.subarray(0, end).toString()) : heard.length > 16384 ? { error: 'request_too_large' } : null;
    if (reply) client.end(`${JSON.stringify(reply)}\n`);
  });
}).listen(path, () => chmodSync(path, 0o600));
