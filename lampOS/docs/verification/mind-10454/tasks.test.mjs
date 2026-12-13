import assert from 'node:assert/strict';
import test from 'node:test';
import { execFileSync } from 'node:child_process';
import { tasks } from './tasks.mjs';
test('only read the public tasks target, requiring live Hermes first', async () => {
  let engine = 'hermes';
  const api = tasks(async (cmd, { input }) => {
    assert.equal(cmd, 'sudo -n -u lampos sh -s');
    assert(input.includes('request.sock'));
    assert.deepEqual(JSON.parse(input.split("'")[3]), { op: 'targets' });
    const data = { ok: true, targets: [{ alias: 'lamp', engine, engines: [engine] }] };
    return execFileSync('jq', ['-ec', input.split("jq -ec '")[1].split("'")[0]], {
      input: JSON.stringify(data),
    });
  });
  await api.hermes();
  engine = 'claude';
  await assert.rejects(api.hermes());
});
