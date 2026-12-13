// Only the selected finished lamp answer leaves this module. Heard words
// are reduced to an overlap and a request number in memory at arrival.
import assert from 'node:assert/strict';
import { performance } from 'node:perf_hooks';
import { setTimeout as sleep } from 'node:timers/promises';

const topics = ['voice/state', 'voice/mute', 'room/presence', 'voice/heard', 'voice/said'];
const words = (s) => new Set(s.toLowerCase().match(/[a-z0-9']+/g) ?? []);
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
  const heardIds = new Set(),
    spokenIds = new Set();
  let target = null,
    firstSpeaking;
  function prime(prompt) {
    const expected = words(prompt);
    assert(expected.size);
    target = { expected, since: Infinity, candidates: [], hearings: [], said: new Map() };
  }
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
      if (v.state === 'speaking' && firstSpeaking === null) firstSpeaking = at;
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
    } else {
      // Speech.request is optional. An unnumbered hearing cannot
      // prove exclusivity, even if a later final has a number.
      if (v.request == null) {
        if (topic === 'voice/heard' && target) target.unknownHearing = true;
        return;
      }
      assert(Number.isSafeInteger(v.request) && v.request >= 0);
      const id = v.request;
      assert(typeof v.text === 'string' && typeof v.finished === 'boolean');
      if (topic === 'voice/heard') {
        heardIds.add(id);
        if (!target) return;
        target.hearings.push({ at, id });
        if (!v.finished) return;
        const seen = words(v.text);
        const ratio = [...target.expected].filter((w) => seen.has(w)).length / target.expected.size;
        if (ratio >= 0.3) target.candidates.push({ at, id, ratio });
      } else if (topic === 'voice/said') {
        const previous = spokenIds.has(id);
        spokenIds.add(id);
        if (!target) return;
        const s = target.said.get(id) ?? { id, first: at, text: '', previous };
        s.text += v.text;
        s.last = at;
        s.finished = v.finished;
        assert(s.text.length <= 100000 && target.said.size <= 100);
        target.said.set(id, s);
      }
    }
  }
  return {
    receive,
    ready: () => muted === false && state !== undefined && byVoice !== undefined,
    safe: () => {
      assert(muted === false && now() - Math.min(muteAt, presenceAt, stateAt) <= 15000);
    },
    startWake: () => {
      firstSpeaking = null;
    },
    firstSpeaking: () => firstSpeaking,
    speakingFor: (ms) => state === 'speaking' && now() - changed >= ms,
    activity: () => [lastSpoke, seqs.get('voice/heard') ?? 0],
    idle: () => state === 'resting' || state === 'listening',
    empty: () => byVoice === false,
    resting: (ms) => state === 'resting' && now() - changed >= ms,
    last: () => lastSpoke,
    prime,
    begin: (prompt) => {
      if (prompt !== undefined) prime(prompt);
      target.since = now() - 100;
    },
    // Include partials and the padding on both sides of the target.
    identified: () => !target.unknownHearing,
    requests: () => [...new Set(target.hearings.map((h) => h.id))],
    finish: () => {
      const { since, candidates, hearings, said } = target;
      target = null;
      const request =
        candidates.filter((c) => c.at >= since).sort((a, b) => b.ratio - a.ratio || b.id - a.id)[0]
          ?.id ?? null;
      const first = said.get(request);
      const miss = { request, completed: false, reply: null };
      if (!first || first.first < since || !first.finished || !first.text.trim()) return miss;
      // A new hearing breaks attribution. Never append a request with a
      // hearing anywhere in this session or speech begun in a prior case.
      const stray = hearings.find((h) => h.at > first.first && h.id !== request)?.at ?? Infinity;
      const extra = [...said.values()].filter(
        (s) =>
          s.id !== request &&
          !heardIds.has(s.id) &&
          !s.previous &&
          s.first > first.last &&
          s.last < stray,
      );
      for (let i = 1; i < extra.length; i++) if (extra[i].first <= extra[i - 1].last) return miss;
      if (extra.some((s) => !s.finished || !s.text.trim())) return miss;
      extra.sort((a, b) => a.id - b.id);
      const reply = [first, ...extra].map((s) => s.text.trim()).join(' ');
      return {
        request,
        completed: true,
        reply,
        ...(extra.length ? { follow_on_requests: extra.map((s) => s.id) } : {}),
      };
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
