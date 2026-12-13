import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { tasks, probe } from './tasks.mjs';

test('public read extracts only accepted engine proof for the exact synthetic task', async () => {
  const item = {
    ok: true,
    task: { id: 4, target_alias: 'lamp', dispatch: { state: 'accepted' }, observations: 1 },
    target: { engine: 'hermes' },
    text: 'Calculate 17 plus 26.',
  };
  const api = tasks(async (cmd, { input }) => {
    assert.equal(cmd, 'sudo -n -u lampos sh -s');
    assert(!input.includes('app.sock') && !input.includes('voice.sock'));
    const op = JSON.parse(input.split("'")[3]).op;
    const data =
      op === 'targets'
        ? { ok: true, targets: [{ alias: 'lamp', engine: 'hermes', engines: ['hermes'] }] }
        : item;
    const filter = input.split("jq -ec '")[1].split("'")[0];
    return execFileSync('jq', ['-ec', filter], { input: JSON.stringify(data) });
  });
  await api.hermes();
  assert.deepEqual(await api.proof(4), { id: 4, state: 'accepted', observed: 1 });
  item.target.engine = 'claude';
  await assert.rejects(api.proof(4));
  item.target.engine = 'hermes';
  item.text += ' extra';
  await assert.rejects(api.proof(4));
});

test('no acoustic confirmation after a stale, wrong, or unproved task', async () => {
  for (const mode of ['stale', 'wrong', 'pending', 'good', 'busy', 'changed']) {
    const plays = [];
    const api = {
      hermes: async () => assert(mode !== 'changed' || !plays.length),
      status: async () => ({
        retained: plays.length,
        prepared: plays.length,
        busy: mode === 'busy' ? 1 : 0,
      }),
      latest: async () => (mode === 'stale' || !plays.length ? 0 : 1),
      proof: async () => ({
        id: mode === 'wrong' ? 2 : 1,
        state: plays.length === 1 ? 'prepared' : 'accepted',
        observed: mode === 'good' ? 1 : 0,
      }),
    };
    const result = probe(
      api,
      async (k) => plays.push(k),
      async () => {},
      async () => {},
    );
    if (['good', 'pending'].includes(mode)) {
      assert.equal(await result, mode === 'good' ? 'passed' : 'unproven');
      assert.deepEqual(plays, ['ask', 'confirm']);
    } else {
      await assert.rejects(result);
      assert(!plays.includes('confirm'));
    }
  }
});
