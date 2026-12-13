import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import assert from 'node:assert/strict';
import { setTimeout as pause } from 'node:timers/promises';
import { performance } from 'node:perf_hooks';

export function guard(t0, end, long = false) {
  const now = Date.now();
  assert(
    Number.isSafeInteger(t0) &&
      t0 * 1000 <= now &&
      (long
        ? end === (long === 'sealed' ? 1797192000 : 1797203700) && end - t0 <= 8 * 3600
        : end === t0 + 18000) &&
      end * 1000 > now,
  );
  const until = performance.now() + end * 1000 - now;
  let cancelled = false;
  const left = () => Math.floor(Math.min(end * 1000 - Date.now(), until - performance.now()));
  const active = new Set(),
    streams = new Set();
  let uncertain = false;
  function signal(id, sig) {
    try {
      process.kill(-id, sig);
      return true;
    } catch (e) {
      // macOS can return EPERM for the last exiting group member. Treat
      // every error except ESRCH as possibly live until a fresh absence check.
      return e.code !== 'ESRCH';
    }
  }
  function abort() {
    cancelled = true;
    for (const id of active) {
      signal(id, 'SIGTERM');
      setTimeout(() => {
        if (active.has(id)) signal(id, 'SIGKILL');
      }, 750).unref();
    }
  }
  async function run(
    cmd,
    args,
    {
      input = '',
      env = process.env,
      timeout = 10000,
      cleanup = false,
      capture = false,
      onLine,
      interactive = false,
      limit = 4 * 1024 * 1024,
    } = {},
  ) {
    const ms = Math.min(timeout, left() - (cleanup ? 500 : 30000));
    assert(ms > 0 && (cleanup || !cancelled));
    const p = spawn(cmd, args, {
      detached: true,
      env,
      stdio: ['pipe', capture || onLine ? 'pipe' : 'ignore', 'ignore'],
    });
    const id = p.pid;
    if (id) active.add(id);
    let bytes = 0;
    const chunks = [];
    if (onLine) {
      streams.add(id);
      p.stdout.setEncoding('utf8');
      let pending = '';
      p.stdout.on('data', (b) => {
        try {
          pending += b;
          assert(pending.length < 1024 * 1024);
          const pieces = pending.split('\n');
          pending = pieces.pop();
          for (const line of pieces) onLine(line, p.stdin);
        } catch {
          abort();
        }
      });
    } else
      p.stdout?.on('data', (b) => {
        bytes += b.length;
        if (bytes <= limit) chunks.push(b);
        else if (id) signal(id, 'SIGKILL');
      });
    p.stdin.on('error', () => {});
    if (!interactive) p.stdin.end(input);
    let expired = false;
    const timer = setTimeout(() => {
      expired = true;
      if (id) signal(id, 'SIGKILL');
    }, ms);
    const code = await new Promise((resolve) => {
      p.once('error', () => resolve(-1));
      p.once('exit', resolve);
    });
    clearTimeout(timer);
    if (id) {
      for (let i = 0; i < 5 && signal(id, 0); i++) await pause(20);
      if (signal(id, 0)) {
        signal(id, 'SIGTERM');
        await pause(250);
        if (signal(id, 0)) signal(id, 'SIGKILL');
        for (let i = 0; i < 15 && signal(id, 0); i++) await pause(100);
        if (signal(id, 0)) uncertain = true;
        expired = true;
      }
      active.delete(id);
      streams.delete(id);
    }
    if (capture && !p.stdout.readableEnded) {
      for (let i = 0; i < 20 && !p.stdout.readableEnded; i++) await pause(10);
      if (!p.stdout.readableEnded) {
        p.stdout.destroy();
        expired = true;
      }
    }
    if (expired || bytes > limit || code !== 0 || (!cleanup && cancelled))
      throw Object.assign(Error('child'), { exitStatus: expired ? null : code });
    return Buffer.concat(chunks);
  }
  return {
    left,
    run,
    abort,
    stopStreams: () => {
      for (const id of streams) signal(id, 'SIGTERM');
    },
    uncertain: () => uncertain || active.size > streams.size || cancelled,
  };
}

export const busHash = '0f8aafa8802e83f1a4a9bea7a24d6e5d4649b7ca2e38d52a4683f37afb4dff93';
export function recorder(g, { LAMP_SSH: host, MIND_BUS: bus, MIND_ROOT: root }) {
  assert(/^[a-zA-Z0-9_][a-zA-Z0-9_.@-]*$/.test(host ?? ''));
  for (const path of [bus, root]) {
    assert(
      path?.startsWith('/') &&
        path
          .slice(1)
          .split('/')
          .every((s) => /^[A-Za-z0-9_][A-Za-z0-9_.-]*$/.test(s)),
    );
  }
  assert(bus.endsWith('/lamp-bus-lv'));
  const ns = '/tmp/mind10454-' + randomBytes(16).toString('hex');
  // Only the executable itself, never the sudo monitor or parent shell.
  const prefix = '^' + (bus + ' --root ' + root + ' ').replaceAll('.', '[.]');
  const pattern = prefix + 'record ' + ns + '/bus ';
  const tapName = 'mind10454_' + ns.slice(-12);
  const tapPattern = prefix + 'tap [^ ]+ --name ' + tapName + ' ';
  const ssh = (command, opts) =>
    g.run(
      'ssh',
      [
        '-T',
        '-o',
        'BatchMode=yes',
        '-o',
        'StrictHostKeyChecking=yes',
        '-o',
        'ConnectTimeout=5',
        '-o',
        'ServerAliveInterval=4',
        '-o',
        'ServerAliveCountMax=2',
        host,
        command,
      ],
      opts,
    );
  const shell = (input, cleanup = false) =>
    ssh('sudo -n sh -s', { input, cleanup, timeout: 14000 });
  return {
    ssh,
    tapName,
    tap: (topic, onLine) => {
      assert(
        ['voice/state', 'voice/mute', 'room/presence', 'voice/heard', 'voice/said'].includes(topic),
      );
      const seconds = Math.floor(g.left() / 1000) - 18;
      assert(seconds > 45);
      return ssh(
        'exec sudo -n ' +
          bus +
          ' --root ' +
          root +
          ' tap ' +
          topic +
          ' --name ' +
          tapName +
          ' --seconds ' +
          seconds,
        { onLine, timeout: seconds * 1000 },
      );
    },
    start: async () => {
      const seconds = Math.floor(g.left() / 1000) - 18;
      assert(seconds > 45);
      await shell(
        [
          'set -eu',
          'umask 077',
          'test "$(sha256sum ' + bus + ' | cut -d " " -f 1)" = ' + busHash + ' || exit 61',
          'test -d ' + root + ' || exit 62',
          'mkdir ' + ns + ' || exit 63',
          'mkdir ' + ns + '/bus || exit 64',
          'setsid nohup ' +
            bus +
            ' --root ' +
            root +
            ' record ' +
            ns +
            '/bus voice/turn voice/timing voice/playout --seconds ' +
            seconds +
            ' --max-mb 200 >' +
            ns +
            '/bus.log 2>&1 </dev/null &',
          'sleep 4',
          'rc=0',
          "n=$(pgrep -fc '" + pattern + "') || rc=$?",
          '[ "$rc" = 0 ] || [ "$rc" = 1 ] || exit 65',
          '[ "$n" != 0 ] || exit 66',
          '[ "$rc" = 0 ] && [ "$n" = 1 ] || exit 67',
          '',
        ].join('\n'),
      );
    },
    stop: () =>
      shell(
        [
          'set -eu',
          "pattern='" + pattern + '|' + tapPattern + "'",
          'pkill -TERM -f "$pattern" || [ "$?" = 1 ] || exit 2',
          'sleep 2',
          'rc=0',
          'n=$(pgrep -fc "$pattern") || rc=$?',
          '[ "$rc" = 1 ] && [ "$n" = 0 ] || exit 2',
          '',
        ].join('\n'),
        true,
      ),
    pull: (topic) => {
      assert(['turn', 'timing', 'playout'].includes(topic));
      return ssh('sudo -n cat ' + ns + '/bus/voice_' + topic + '.jsonl', {
        capture: true,
        limit: 200 * 1024 * 1024,
        timeout: 45000,
      });
    },
    ns,
  };
}
