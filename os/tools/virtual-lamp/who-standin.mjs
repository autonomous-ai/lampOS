// The virtual lamp has no eyes that know faces: this answers a line to the eyes' old who socket, by `robot/socket`, as eyes that know
// nobody (one JSON line in, one out). The kit's `eyes/who` is asked on the bus (#10152), where `pai-sim kit-who` answers.
//
//     node who-standin.mjs SOCKET        (the entrypoint runs it)
import { rmSync } from 'node:fs';
import net from 'node:net';

const path = process.argv[2];
if (!path) { console.error('usage: who-standin.mjs SOCKET'); process.exit(2); }

const answerTo = (line) => {
  let ask;
  try { ask = JSON.parse(line); } catch { return { error: 'not_json' }; }
  if (ask?.who === true) return { who: null };
  if (ask?.list === true) return { people: [] };
  return { error: 'the virtual lamp keeps no faces' };
};

rmSync(path, { force: true });
net.createServer((client) => {
  let heard = '';
  client.setTimeout(5000, () => client.destroy());
  client.on('error', () => client.destroy());
  client.on('data', (chunk) => {
    heard += chunk;
    const end = heard.indexOf('\n');
    if (end >= 0) client.end(`${JSON.stringify(answerTo(heard.slice(0, end)))}\n`);
    else if (heard.length > 4096) client.destroy();
  });
}).listen(path);
