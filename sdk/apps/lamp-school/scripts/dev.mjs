// Lamp School while it is worked on: the backend (started again whenever one of its files changes) and the page (Vite,
// which passes /api through to the backend), together. Ctrl-C stops both; either stopping stops the other.
//   pnpm dev            the page is on http://127.0.0.1:5273 (PAI_SCHOOL_PAGE_PORT), its backend on 8810 (PAI_SCHOOL_PORT)
import { spawn } from 'node:child_process';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setting } from '../server/setting.ts';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const port = setting('PORT') || '8810';
const run = (name, command, args) => {
  const child = spawn(command, args, { cwd: root, stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, PAI_SCHOOL_PORT: port, FORCE_COLOR: '1' } });
  const said = (stream) => {
    let rest = '';
    stream.on('data', (piece) => {
      const lines = (rest + piece).split('\n');
      rest = lines.pop() ?? '';
      for (const line of lines) if (line.trim()) console.log(`${name.padEnd(8)}| ${line}`);
    });
  };
  said(child.stdout);
  said(child.stderr);
  return child;
};

const backend = run('backend', process.execPath, ['--watch', join('server', 'index.ts')]);
const page = run('page', process.execPath, [join('node_modules', 'vite', 'bin', 'vite.js')]);
let stopping = false;
const stop = (code = 0) => {
  if (stopping) return;
  stopping = true;
  for (const child of [backend, page]) if (child.exitCode === null) child.kill('SIGTERM');
  setTimeout(() => process.exit(code), 300).unref();
};
backend.on('exit', (code) => { if (!stopping) { console.log(`backend | stopped (${code ?? 'ended'})`); stop(code || 1); } });
page.on('exit', (code) => { if (!stopping) { console.log(`page    | stopped (${code ?? 'ended'})`); stop(code || 1); } });
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(signal, () => stop(0));
console.log('Lamp School: the page is on http://127.0.0.1:' + (Number(setting('PAGE_PORT')) || 5273) + ' (its backend on ' + port + '). Ctrl-C stops both.');
