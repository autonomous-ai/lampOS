#!/usr/bin/env node
import { createReadStream } from 'node:fs';
import { stat } from 'node:fs/promises';
import { createGunzip } from 'node:zlib';
import { pipeline } from 'node:stream/promises';
import { PassThrough } from 'node:stream';
import { performance } from 'node:perf_hooks';
import { Watchdog, WatchdogError, isoTime } from './watchdog.mjs';
import { boundedLines, parseLine } from './journal.mjs';

const HELP = `Usage: node watch.mjs [JOURNAL[.gz] | -] [options]
  --follow                 Follow stdin; alert on silence or EOF
  --max-lines N            More than N first-audio events (default 3)
  --minutes M              Sliding window in minutes (default 5)
  --repeat N               Consecutive equal complete lengths (default 3)
  --setup-minutes M         Observed setup/redo marker lifetime (default 5)
  --stale-seconds N         Follow input silence threshold (default 60)
JSONL alerts on stdout, numeric end summary on stderr. No words are copied.
Exit 0 = observation only, 1 = behavioral alerts, 2 = monitoring incomplete.
`;

function options(args) {
  let path = '-', follow = false, staleMs = 60_000, pathSeen = false;
  const rules = {};
  const fields = new Map([['--max-lines', ['maxLines', 1]], ['--minutes', ['windowMs', 60_000]],
    ['--repeat', ['repeat', 1]], ['--setup-minutes', ['setupMs', 60_000]],
    ['--stale-seconds', ['staleMs', 1000]]]);
  const seen = new Set();
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    if (arg === '--follow' && !follow) { follow = true; continue; }
    if (fields.has(arg) && !seen.has(arg)) {
      seen.add(arg);
      const value = args[++i];
      if (!/^\d+(?:\.\d+)?$/.test(value ?? '')) throw new WatchdogError('INVALID_OPTIONS');
      const [key, scale] = fields.get(arg);
      const parsed = Number(value) * scale;
      if (key === 'staleMs') staleMs = parsed;
      else rules[key] = parsed;
    } else if (!pathSeen && (arg === '-' || !arg.startsWith('-'))) {
      path = arg;
      pathSeen = true;
    } else throw new WatchdogError('INVALID_OPTIONS');
  }
  if (follow && path !== '-' || !Number.isSafeInteger(staleMs) || staleMs < 1000 || staleMs > 600_000)
    throw new WatchdogError('INVALID_OPTIONS');
  return { path, follow, staleMs, rules };
}

async function main() {
  if (process.argv.length === 3 && process.argv[2] === '--help') {
    process.stdout.write(HELP);
    return;
  }
  let watchdog, input, source, pumping, timer, incomplete = false, outputBroken = false;
  const queue = [];
  const enqueue = alert => {
    if (queue.length >= 64) throw new WatchdogError('OUTPUT_LIMIT');
    queue.push(alert);
  };
  const print = async () => {
    while (queue.length) {
      const line = `${JSON.stringify(queue.shift())}\n`;
      await new Promise((resolve, reject) => {
        const timeout = setTimeout(() => {
          // Do not retain an unbounded queue when the observer is not reading.
          process.stderr.write('{"code":"OUTPUT_BLOCKED"}\n');
          process.exit(2);
        }, 5000);
        process.stdout.write(line, error => {
          clearTimeout(timeout);
          if (error) reject(new WatchdogError('OUTPUT_FAILED'));
          else resolve();
        });
      });
    }
  };
  process.stdout.on('error', () => { outputBroken = true; input?.destroy(new WatchdogError('OUTPUT_FAILED')); });
  try {
    const config = options(process.argv.slice(2));
    watchdog = new Watchdog(config.rules, enqueue);
    if (config.path === '-') input = process.stdin;
    else {
      if (!(await stat(config.path)).isFile()) throw new WatchdogError('INPUT_NOT_FILE');
      source = createReadStream(config.path, { highWaterMark: 65_536 });
      if (config.path.endsWith('.gz')) {
        input = new PassThrough({ highWaterMark: 65_536 });
        pumping = pipeline(source, createGunzip(), input).catch(error => { input.destroy(error); });
      } else input = source;
    }
    let received = performance.now(), stale = false, ticking = false;
    if (config.follow) timer = setInterval(async () => {
      if (ticking) return;
      ticking = true;
      try {
        const elapsed = performance.now() - received;
        if (elapsed >= config.staleMs && !stale) {
          watchdog.alert('INPUT_STALE');
          incomplete = stale = true;
        }
        if (watchdog.inputAt !== null) watchdog.advance(watchdog.inputAt + Math.floor(elapsed), true);
        await print();
      } catch (error) { input.destroy(error); }
      finally { ticking = false; }
    }, 250);
    for await (const line of boundedLines(input)) {
      const record = parseLine(line);
      if (record) {
        received = performance.now();
        stale = false;
        watchdog.accept(record);
      }
      await print();
    }
    if (config.follow) { watchdog.alert('INPUT_ENDED'); incomplete = true; }
    if (!watchdog.stats.records) { watchdog.alert('NO_RECORDS'); incomplete = true; }
    watchdog.finish();
    incomplete ||= watchdog.stats.unknown_lengths > 0;
    await print();
    await pumping;
    process.exitCode = incomplete ? 2 : watchdog.stats.alerts ? 1 : 0;
  } catch (error) {
    clearInterval(timer);
    incomplete = true;
    const code = error instanceof WatchdogError ? error.code : 'INPUT_IO';
    // Flush a full queue before reporting its overflow. This path must not
    // call the same failing enqueue operation with the queue still full.
    if (!outputBroken) {
      try {
        await print();
        enqueue({ schema: 'lamp-trial-watchdog/1', code, at: isoTime(watchdog?.at) });
        await print();
      } catch { outputBroken = true; }
    }
    if (outputBroken) process.stderr.write('{"code":"OUTPUT_FAILED"}\n');
    process.exitCode = 2;
  } finally {
    clearInterval(timer);
    source?.destroy();
    input?.destroy();
    await pumping;
    if (watchdog) process.stderr.write(`${JSON.stringify({ schema: 'lamp-trial-watchdog-summary/1',
      status: incomplete ? 'INCOMPLETE' : 'OBSERVATION_ENDED', ...watchdog.stats })}\n`);
  }
}

await main();
