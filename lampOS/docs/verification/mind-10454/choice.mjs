import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { performance } from 'node:perf_hooks';

// Tonight only: the starting file must be absent. Keep a hard link to
// each installed choice so recovery cannot mistake somebody else's file
// for ours, even when it contains exactly the same JSON.
export function choice(ssh, invocation, engine = 'claude') {
  assert(engine === 'claude' || engine === 'codex');
  assert(/^[a-f0-9]{32}$/.test(invocation));
  const mark = '.mind10454-' + randomBytes(12).toString('hex');
  const header = [
    'set -eu',
    'umask 077',
    'cd /var/lib/lampos-tasks/store',
    'test "$(pwd -P)" = /var/lib/lampos-tasks/store',
    'file=engine-default.json',
    'mark=' + mark,
    'absent() { test ! -e "$file" && test ! -L "$file"; }',
    'ours() { test ! -L "$file" && test -f "$file" && test "$file" -ef "$mark/$1" &&',
    '  printf \'{"version":1,"engine":"%s"}\\n\' "$1" | cmp -s - "$file"; }',
    'alive() { test "$(systemctl show lamp-tasks.service -p InvocationID --value)" = ' +
      invocation +
      ' && systemctl is-active --quiet lamp-tasks.service; }',
  ];
  const run = (lines, cleanup = false) =>
    ssh('sudo -n -u lampos sh -s', {
      input: [...header, ...lines, ''].join('\n'),
      cleanup,
      timeout: 10000,
    });
  function guard(arm) {
    assert(arm === 'autonomous' || arm === engine);
    return arm === 'autonomous' ? 'absent' : 'ours ' + arm;
  }
  return {
    mark,
    async begin() {
      await run([
        'alive',
        'absent',
        'mkdir "$mark"',
        'for arm in ' + engine + '; do',
        '  printf \'{"version":1,"engine":"%s"}\\n\' "$arm" >"$mark/$arm"',
        'done',
      ]);
    },
    async check(arm) {
      await run(['alive', guard(arm)]);
    },
    async select(from, arm) {
      const steps = ['alive', guard(from)];
      if (from !== arm) {
        if (arm === 'autonomous') steps.push('unlink "$file"');
        else steps.push('ln -T "$mark/' + arm + '" "$file"');
      }
      steps.push(guard(arm), 'alive');
      const t = performance.now();
      await run(steps);
      return { arm, switch_ms: Math.round(performance.now() - t) };
    },
    async restore() {
      await run(
        [
          'if ! absent; then',
          '  ours ' + engine + ' || exit 2',
          '  unlink "$file"',
          'fi',
          'absent',
          'if test -d "$mark" && test ! -L "$mark"; then',
          '  for f in ' + engine + '; do',
          '    if test -f "$mark/$f"; then unlink "$mark/$f"; fi',
          '  done',
          '  rmdir "$mark"',
          'fi',
          'alive',
        ],
        true,
      );
    },
  };
}
