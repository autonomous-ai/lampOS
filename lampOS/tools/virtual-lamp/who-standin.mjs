// The virtual lamp has no eyes that know faces: this answers the developer kit's `eyes/who` as eyes that know nobody (one JSON line in, one out),
// or, after `sim face NAME`, as eyes that know that one made-up face and see it now (`sim face none` takes it away). Nothing is ever remembered.
//
//     node who-standin.mjs SOCKET        (the entrypoint runs it)
import { readFileSync, rmSync } from 'node:fs';
import net from 'node:net';
import { dirname, join } from 'node:path';

const path = process.argv[2];
if (!path) { console.error('usage: who-standin.mjs SOCKET'); process.exit(2); }

// The socket is DIR/kit-run/lampos-eyes/who.sock (entrypoint.sh); `lamp-sim face` writes DIR/face.
const faceFile = join(dirname(dirname(dirname(path))), 'face');
const face = () => {
  try { return readFileSync(faceFile, 'utf8').trim().slice(0, 64); } catch { return ''; }
};

const answerTo = (line) => {
  let ask;
  try { ask = JSON.parse(line); } catch { return { error: 'not_json' }; }
  const name = face();
  if (ask?.who === true) return name ? { who: name, likeness: 0.9 } : { who: null };
  if (ask?.list === true) return { people: name ? [name] : [] };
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
