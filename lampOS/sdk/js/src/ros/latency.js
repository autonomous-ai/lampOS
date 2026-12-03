// The bus layer's latency probe: what `examples/ros-latency.js` prints. Paired, connected with `lampos/ros`, each measure is min / median / max over
// N runs, from a boundary said exactly (the `boundary` of each row), by this process's own clock (performance.now(), ms). It sends nothing audible
// unless asked (`speak`): its calls are `body/gaze` with no face (the body looks where it was) and, when the lamp offers it as a service, `light/request`.
import { performance } from 'node:perf_hooks';
import { connect } from './index.js';
import * as wire from './wire.js';

export const MEASURES = Object.freeze({
  connect: 'a whole connection: socket open to the ok of ros, ros sent to its ok, the ok to the first serverInfo',
  first: 'a subscribe: the frame handed to the socket to the first message data on it',
  rate: 'steady: messages a second over the window, and the largest gap between two messages',
  call: 'a service call: the request handed to the socket to its response received',
  e2e: 'publish on demo/ping by one connection to the message read by a second one',
});

const median = (sorted) => (sorted.length % 2 ? sorted[(sorted.length - 1) / 2] : (sorted[sorted.length / 2 - 1] + sorted[sorted.length / 2]) / 2);
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// A row: name, the boundary in words, its unit, and the values of each run (a miss is left out and counted).
function row(name, boundary, unit, values, missed = 0) {
  const sorted = [...values].sort((a, b) => a - b);
  return { name, boundary, unit, n: sorted.length, missed, min: sorted[0] ?? null, median: sorted.length ? median(sorted) : null, max: sorted.at(-1) ?? null };
}

// Everything a connection says and is told, with this process's time: frames decoded as they pass `ros.trace`.
function watch(ros) {
  const seen = { sentSubscribe: new Map(), subscriptions: new Map(), arrivals: new Map(), calls: new Map(), published: new Map(), listeners: new Set(), taps: [] };
  ros.trace = ({ at, dir, data, isBinary }) => {
    try {
      if (dir === 'out' && !isBinary) {
        const op = JSON.parse(data);
        if (op.op === 'subscribe') for (const s of op.subscriptions) seen.sentSubscribe.set(s.id, at);
      } else if (dir === 'out') {
        const frame = wire.clientBinary(data);
        if (frame.kind === 'call') seen.calls.set(frame.call, { sent: at });
        else { const { n } = JSON.parse(frame.payload.toString()); if (Number.isInteger(n)) seen.published.set(n, at); }
      } else if (isBinary) {
        const frame = wire.serverBinary(data);
        if (frame.kind === 'message') {
          const list = seen.arrivals.get(frame.subscription) ?? [];
          list.push(at);
          seen.arrivals.set(frame.subscription, list);
          for (const tap of seen.taps) tap(frame.subscription, at, frame);
        } else {
          const call = seen.calls.get(frame.call);
          if (call) call.answered = at;
        }
      }
    } catch { /* a frame this probe does not read */ }
  };
  return seen;
}

async function open(options, timing) { return connect(options.lamp, { ...(options.connect ?? {}), timing }); }

// Measures and returns { rows, skipped: [why...] }. `options`: lamp (a pairing's id or address, else as connect() chooses), connect (more options of
// connect(), a keyring...), runs (20), seconds (a rate window: 5), rateRuns (3), speak (false), topics (the two that keep a value and stream), say
// (a line to count a say's time with), services (to call, the silent ones by default), progress (a function told each step).
export async function measure(options = {}) {
  const { runs = 20, seconds = 5, rateRuns = 3, speak = false, topics = ['room/presence', 'body/joint_states'], progress = () => {} } = options;
  const rows = [];
  const skipped = [];

  // (1) connect
  progress('connect');
  const open1 = [];
  const sentToOk = [];
  const okToInfo = [];
  for (let i = 0; i < runs; i += 1) {
    const timing = {};
    const ros = await open(options, timing);
    open1.push(timing.rosOk - timing.start);
    sentToOk.push(timing.rosOk - timing.rosSent);
    if (timing.serverInfo !== undefined) okToInfo.push(timing.serverInfo - timing.rosOk);
    await ros.close();
  }
  rows.push(row('connect: open to ok', `${MEASURES.connect.split(':')[1].split(',')[0].trim()} (the pairing's TLS, welcome and hello are in it)`, 'ms', open1));
  rows.push(row('connect: ros to ok', 'the ros request handed to the socket to its ok', 'ms', sentToOk));
  rows.push(row('connect: ok to serverInfo', 'the ok of ros to the first serverInfo frame', 'ms', okToInfo, runs - okToInfo.length));

  const ros = await open(options, null);
  const seen = watch(ros);
  const present = new Set(ros.topics().map((t) => t.topic));
  const offered = new Set(ros.services());
  try {
    // (2) first message
    for (const topic of topics) {
      if (!present.has(topic)) { skipped.push(`${topic}: not on this lamp's bus`); continue; }
      progress(`first message on ${topic}`);
      const times = [];
      let missed = 0;
      for (let i = 0; i < runs; i += 1) {
        const listener = await ros.listen(topic, { timeout: 3000 });
        const state = ros.topics_.get(topic);
        const subId = state.sub;
        try {
          await listener.next();
          const arrivedAt = seen.arrivals.get(subId)?.[0];
          const sentAt = seen.sentSubscribe.get(subId);
          if (arrivedAt === undefined || sentAt === undefined) missed += 1; else times.push(arrivedAt - sentAt);
        } catch { missed += 1; }
        listener.close();
        await sleep(20);
      }
      rows.push(row(`first message: ${topic}`, 'subscribe frame handed to the socket to the first message data on it', 'ms', times, missed));
    }

    // (3) steady rate
    for (const topic of topics) {
      if (!present.has(topic)) continue;
      progress(`rate of ${topic}`);
      const rates = [];
      const gaps = [];
      for (let i = 0; i < rateRuns; i += 1) {
        const listener = await ros.listen(topic, { queueSize: 10_000 });
        const subId = ros.topics_.get(topic).sub;
        const startedAt = performance.now();
        await sleep(seconds * 1000);
        const stoppedAt = performance.now();
        const arrivals = (seen.arrivals.get(subId) ?? []).filter((at) => at >= startedAt && at <= stoppedAt);
        listener.close();
        rates.push(arrivals.length / ((stoppedAt - startedAt) / 1000));
        gaps.push(arrivals.length > 1 ? Math.max(...arrivals.slice(1).map((at, j) => at - arrivals[j])) : null);
        await sleep(20);
      }
      rows.push(row(`rate: ${topic}`, `messages a second over ${seconds} s (from the first window frame to its end)`, 'Hz', rates));
      rows.push(row(`largest gap: ${topic}`, `the longest time between two messages in ${seconds} s`, 'ms', gaps.filter((g) => g !== null), gaps.filter((g) => g === null).length));
    }

    // (4) service calls
    const services = [...new Set([...(options.services ?? ['body/gaze', 'light/request']), ...(speak ? ['voice/say'] : [])])];
    for (const service of services) {
      if (!offered.has(service)) { skipped.push(`${service}: not a service on this lamp's bus`); continue; }
      progress(`call ${service}`);
      // What the door can read (services.rs): a look at no face sends nothing and moves nothing; a half-second warm glow at level 1.
      const request = { 'voice/say': { text: options.say ?? 'ok' }, 'body/gaze': { face: null },
        'light/request': { light: { on: true, colour: 'warm', level: 1 }, for_ms: 500 } }[service] ?? {};
      const times = [];
      let failed = 0;
      for (let i = 0; i < runs; i += 1) {
        const before = new Set(seen.calls.keys());
        try { await ros.call(service, request, { timeout: 30_000 }); } catch { failed += 1; continue; }
        const call = [...seen.calls].find(([id]) => !before.has(id))?.[1];
        if (call?.answered !== undefined) times.push(call.answered - call.sent); else failed += 1;
      }
      rows.push(row(`call: ${service}`, 'serviceCallRequest handed to the socket to its response received', 'ms', times, failed));
    }

    // (5) publish end to end, read back on a second connection
    progress('publish to demo/ping');
    const other = await open(options, null);
    const otherSeen = watch(other);
    const arrived = new Map();
    otherSeen.taps.push((sub, at, frame) => {
      try { const { n } = JSON.parse(frame.payload.toString()); if (Number.isInteger(n) && !arrived.has(n)) arrived.set(n, at); } catch { /* not ours */ }
    });
    try {
      const listener = await other.listen('demo/ping', { queueSize: 10_000 });
      let n = 0;
      // Until the second connection has the topic (a program's topic is rescanned in about 2 s on a real lamp): warm-up pings count for nothing.
      const warmUntil = performance.now() + 10_000;
      while (arrived.size === 0 && performance.now() < warmUntil) {
        n -= 1;
        ros.publish('demo/ping', { n });
        await ros.flush();
        await sleep(100);
      }
      const times = [];
      let lost = 0;
      if (arrived.size === 0) skipped.push('demo/ping: the second connection never heard it (a bridge that did not rescan in 10 s)');
      else {
        for (let i = 1; i <= runs; i += 1) {
          ros.publish('demo/ping', { n: i });
          const by = performance.now() + 3000;
          while (!arrived.has(i) && performance.now() < by) await sleep(1);
          const sentAt = seen.published.get(i);
          if (arrived.has(i) && sentAt !== undefined) times.push(arrived.get(i) - sentAt); else lost += 1;
          await sleep(20);
        }
        rows.push(row('publish to read: demo/ping', 'the publish handed to the socket by one connection to the message received by a second connection', 'ms', times, lost));
      }
      listener.close();
    } finally {
      await other.close();
    }
  } finally {
    await ros.close();
  }
  return { rows, skipped };
}

const fixed = (value) => (value === null ? '-' : value >= 100 ? value.toFixed(0) : value.toFixed(value >= 10 ? 1 : 2));

// The table as text: one line a measure, `min / median / max` with its unit, the runs counted, then what was skipped and why.
export function format({ rows, skipped }) {
  const width = Math.max(...rows.map((r) => r.name.length), 8);
  const lines = [`${'measure'.padEnd(width)}  ${'min'.padStart(8)} ${'median'.padStart(8)} ${'max'.padStart(8)}  unit  runs`];
  for (const r of rows) {
    lines.push(`${r.name.padEnd(width)}  ${fixed(r.min).padStart(8)} ${fixed(r.median).padStart(8)} ${fixed(r.max).padStart(8)}  ${r.unit.padEnd(4)}  ${r.n}${r.missed ? ` (+${r.missed} missed)` : ''}`);
  }
  lines.push('', 'boundaries:');
  for (const r of rows) lines.push(`  ${r.name}: ${r.boundary}`);
  for (const why of skipped) lines.push(`skipped: ${why}`);
  return lines.join('\n');
}
