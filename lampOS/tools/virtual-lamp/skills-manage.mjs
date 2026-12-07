// Root's skills manage helper, for the virtual lamp: systemd starts `lamp-skills asked` per connection on a real lamp; here this does, so the developer
// kit's `skills/list` and `skills/remove` answer. The socket's folder is private to the container's one user, and the helper's own switch (the kit's) still holds.
//
//     node skills-manage.mjs SOCKET PROGRAM [ARGS...]        (the entrypoint runs it)
import { spawn } from 'node:child_process';
import { rmSync } from 'node:fs';
import net from 'node:net';

const [path, program, ...args] = process.argv.slice(2);
if (!path || !program) { console.error('usage: skills-manage.mjs SOCKET PROGRAM [ARGS...]'); process.exit(2); }

let running = 0;
rmSync(path, { force: true });
net.createServer((client) => {
  client.on('error', () => client.destroy());
  if (running >= 4) { client.destroy(); return; }
  running += 1;
  // No cgroup says who asks in a container: the helper is told to take this one user's asking.
  const helper = spawn(program, args, { stdio: ['pipe', 'pipe', 'inherit'], env: { ...process.env, LAMP_SKILLS_ANY_ASKER: 'on' }, timeout: 60_000 });
  helper.stdin.on('error', () => {});
  helper.on('error', () => client.destroy());
  helper.on('close', () => { running -= 1; client.end(); });
  client.pipe(helper.stdin);
  helper.stdout.pipe(client, { end: false });
}).listen(path);
