// Filter the public tasks target on the lamp. No task operations are permitted.
import assert from 'node:assert/strict';
const cli = '/opt/lampOS/tasks/current/lamp-tasks request --socket /run/lampos-tasks/request.sock';
const targets =
  '[.targets[]|select(.alias=="lamp")]|length==1 and .[0].engine=="hermes" and .[0].engines[0]=="hermes" and .[0].installed!=false';
export function tasks(ssh) {
  return {
    async hermes() {
      const input =
        'set -eu\nprintf \'%s\\n\' \'{"op":"targets"}\' | ' +
        cli +
        " | jq -ec 'select(.ok==true) | " +
        targets +
        "'\n";
      assert.equal(
        String(await ssh('sudo -n -u lampos sh -s', { input, capture: true, limit: 4096 })).trim(),
        'true',
      );
    },
  };
}
