// Read only public operations. Neither the app setter nor trusted sockets
// are used. Filter the task itself on the lamp before any output leaves it.
import assert from 'node:assert/strict';
import { setTimeout as pause } from 'node:timers/promises';

const cli = '/opt/lampOS/tasks/current/lamp-tasks request --socket /run/lampos-tasks/request.sock';
const targets =
  '[.targets[]|select(.alias=="lamp")]|length==1 and .[0].engine=="hermes" and .[0].engines[0]=="hermes" and .[0].installed!=false';
const status =
  '{prepared:.summary.prepared, busy:(.summary.queued+.summary.pending+.summary.attempting), retained:.summary.retained}';
const list = '{ids:[.items[].id],next:.next_after_id}';
// Only recognise the deliberately synthetic arithmetic task. Any other
// preparation must never receive an automated confirmation.
const proof =
  'select(.task.target_alias=="lamp" and .target.engine=="hermes" and (.text|ascii_downcase|test("^(calculate |compute |what is )?(17|seventeen) (plus|[+]) (26|twenty[- ]six)[?.]?$"))) | {id:.task.id,state:.task.dispatch.state,observed:.task.observations}';
export function tasks(ssh) {
  async function read(body, filter) {
    const input =
      "set -eu\nprintf '%s\\n' '" +
      JSON.stringify(body) +
      "' | " +
      cli +
      " | jq -ec 'select(.ok==true) | " +
      filter +
      "'\n";
    return JSON.parse(
      String(await ssh('sudo -n -u lampos sh -s', { input, capture: true, limit: 4096 })),
    );
  }
  return {
    async hermes() {
      assert.equal(await read({ op: 'targets' }, targets), true);
    },
    async status() {
      return read({ op: 'status' }, status);
    },
    async latest() {
      let after = 0;
      for (let i = 0; i < 128; i++) {
        const { ids, next } = await read({ op: 'list', after_id: after, limit: 8 }, list);
        for (const id of ids) {
          assert(Number.isSafeInteger(id) && id > after);
          after = id;
        }
        if (next === null) return after;
        assert(next === after && ids.length === 8);
      }
      throw Error('pagination');
    },
    async proof(id) {
      assert(Number.isSafeInteger(id) && id > 0);
      return read({ op: 'get_task', id }, proof);
    },
  };
}

export async function probe(api, play, check, delay = pause) {
  // An acoustic turn, with no engine named. Never create or confirm a task
  // from a protocol client. Require an otherwise idle desk and no old ask.
  await check();
  await api.hermes();
  const before = await api.status();
  assert(before.prepared === 0 && before.busy === 0);
  const last = await api.latest();
  await play('ask');
  await check();
  await api.hermes();
  const id = await api.latest();
  assert(id > last);
  const current = await api.status();
  assert(current.retained === before.retained + 1 && current.busy === 0);
  const match = await api.proof(id);
  assert(match.id === id && match.state === 'prepared' && current.prepared === 1);
  await check();
  await play('confirm');
  for (let i = 0; i < 10; i++) {
    await check();
    await api.hermes();
    assert((await api.latest()) === id);
    const receipt = await api.proof(id);
    assert(receipt.id === id);
    if (receipt.state === 'accepted' && receipt.observed > 0) return 'passed';
    if (!['prepared', 'queued', 'attempting', 'accepted', 'pending'].includes(receipt.state)) break;
    await delay(1500);
  }
  return 'unproven';
}
