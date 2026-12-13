// Only the selected finished lamp answer leaves this module. Heard words
// are reduced to an overlap and a request number in memory at arrival.
import assert from 'node:assert/strict';
import { performance } from 'node:perf_hooks';
import { setTimeout as sleep } from 'node:timers/promises';

const topics = ['voice/state', 'voice/mute', 'room/presence', 'voice/heard', 'voice/said'];
const words = (s) => new Set(s.toLowerCase().match(/[a-z0-9]+/g) ?? []);
export function tracker(now = () => performance.now()) {
  const boots = new Map(),
    seqs = new Map();
  let state,
    muted,
    byVoice,
    changed = -Infinity,
    lastSpoke = -Infinity;
  let presenceAt = -Infinity,
    stateAt = -Infinity,
    muteAt = -Infinity;
  let target = null;
  function receive(topic, line) {
    const split = line.indexOf(' ');
    assert(split > 0 && topics.includes(topic));
    const h = JSON.parse(line.slice(0, split)),
      v = JSON.parse(line.slice(split + 1));
    assert(h.topic === topic && h.boot && Number.isSafeInteger(h.seq));
    if (boots.has(topic)) {
      assert(boots.get(topic) === h.boot && h.seq > seqs.get(topic));
      if (topic === 'voice/heard' || topic === 'voice/said') assert(h.seq === seqs.get(topic) + 1);
    }
    boots.set(topic, h.boot);
    seqs.set(topic, h.seq);
    const at = now();
    if (topic === 'voice/state') {
      assert(['resting', 'listening', 'thinking', 'speaking'].includes(v.state));
      if (v.state !== state) changed = at;
      if (v.state === 'speaking' || state === 'speaking') lastSpoke = at;
      state = v.state;
      stateAt = at;
    } else if (topic === 'voice/mute') {
      assert(v.muted === false);
      muted = v.muted;
      muteAt = at;
    } else if (topic === 'room/presence') {
      assert(typeof v.someone === 'boolean');
      byVoice = v.someone && v.by !== 'face';
      presenceAt = at;
    } else if (target && at >= target.since && Number.isSafeInteger(v.request)) {
      assert(typeof v.text === 'string' && typeof v.finished === 'boolean');
      if (topic === 'voice/heard' && v.finished) {
        const seen = words(v.text);
        const ratio = [...target.expected].filter((w) => seen.has(w)).length / target.expected.size;
        if (
          ratio >= 0.3 &&
          (ratio > target.ratio || (ratio === target.ratio && v.request > target.id))
        ) {
          target.id = v.request;
          target.ratio = ratio;
        }
      } else if (topic === 'voice/said') {
        const s = target.said.get(v.request) ?? { text: '' };
        s.text += v.text;
        s.finished = v.finished;
        assert(s.text.length <= 100000 && target.said.size <= 100);
        target.said.set(v.request, s);
      }
    }
  }
  return {
    receive,
    ready: () => muted === false && state !== undefined && byVoice !== undefined,
    safe: () => {
      assert(muted === false && now() - Math.min(muteAt, presenceAt, stateAt) <= 15000);
    },
    idle: () => state === 'resting' || state === 'listening',
    empty: () => byVoice === false,
    resting: (ms) => state === 'resting' && now() - changed >= ms,
    last: () => lastSpoke,
    begin: (prompt) => {
      const expected = words(prompt);
      assert(expected.size);
      target = { expected, since: now() - 100, id: null, ratio: 0, said: new Map() };
    },
    finish: () => {
      const request = target.id;
      const s = target.said.get(request);
      const reply = s?.finished && s.text.trim() ? s.text.trim() : null;
      target = null;
      return { request, completed: reply !== null, reply };
    },
  };
}

export function watch(g, rec, track) {
  let closing = false;
  const running = topics.map((topic) =>
    rec
      .tap(topic, (line) => track.receive(topic, line))
      .then(
        () => {
          if (!closing) g.abort();
        },
        () => {
          if (!closing) g.abort();
        },
      ),
  );
  return async () => {
    closing = true;
    try {
      await rec.stop();
    } finally {
      g.stopStreams();
      await Promise.race([
        Promise.all(running),
        sleep(3000, null, { ref: false }).then(() => {
          throw Error('tap stop');
        }),
      ]);
    }
  };
}
