import assert from 'node:assert/strict';
import test from 'node:test';
import { driver, offset } from './player.mjs';
import { tracker } from './follow.mjs';
import { guard } from './guard.mjs';

test('clock ping starts only after setup, minimum RTT wins', async () => {
  const times = [1, 2, 22, 23, 27, 28, 35];
  const sync = await offset(
    async (cmd, { onLine }) => {
      assert(cmd.includes('date +%s%3N'));
      const w = { write() {}, end() {} };
      for (const line of ['ready', '1800000000012', '1800000000026', '1800000000030'])
        onLine(line, w);
    },
    () => times.shift(),
  );
  assert.deepEqual(sync, { offset_ms: 1800000000001, rtt_ms: 4 });
  const now = Math.floor(Date.now() / 1000);
  const g = guard(now, now + 18000);
  const real = await offset((cmd, opts) =>
    g.run('sh', ['-c', cmd.replace('date +%s%3N', 'echo 1800000000000')], opts),
  );
  assert(real.rtt_ms <= 200);
});
function rig() {
  let time = 0;
  const t = tracker(() => time);
  const seq = new Map();
  function send(topic, v, boot = 'a') {
    if (topic === 'voice/heard' || topic === 'voice/said') time += 0.01;
    const n = (seq.get(topic) ?? 0) + 1;
    seq.set(topic, n);
    t.receive(topic, JSON.stringify({ topic, seq: n, boot }) + ' ' + JSON.stringify(v));
  }
  const state = (s) => send('voice/state', { state: s });
  function tick(ms) {
    time += ms;
    state('resting');
    send('voice/mute', { muted: false });
    send('room/presence', { someone: false });
  }
  tick(0);
  return {
    t,
    tick,
    send,
    state,
    now: () => time,
    advance: (ms) => {
      time += ms;
    },
    stale: () => {
      time += 15001;
    },
  };
}
test('a stale feed, mute and changed voice stop playback', () => {
  const { t, stale, send } = rig();
  assert(t.ready());
  t.safe();
  send('room/presence', { someone: true, by: 'voice' });
  assert(!t.empty());
  send('room/presence', { someone: true, by: 'face' });
  assert(t.empty());
  stale();
  assert.throws(() => t.safe());
  assert.throws(() => send('voice/mute', { muted: true }));
  assert.throws(() => send('voice/state', { state: 'resting' }, 'b'));
});
test('only the best target request and its finished lamp text escape the tracker', () => {
  const { t, send } = rig();
  for (const finished of [true, false]) {
    t.begin('One two three four');
    for (const [request, text] of [
      [2, 'one'],
      [3, 'two three'],
      [4, 'one two'],
      [5, 'unrelated'],
    ]) {
      send('voice/heard', { request, text, finished: true });
      send('voice/said', { request, text: request === 4 ? 'A ' : 'wrong', finished: false });
    }
    send('voice/said', { request: 4, text: 'B', finished });
    assert.deepEqual(t.finish(), {
      request: 4,
      completed: finished,
      reply: finished ? 'A B' : null,
    });
  }
  t.begin('one two three four');
  send('voice/heard', { request: 1, text: 'four', finished: true });
  send('voice/said', { request: 1, text: 'bad', finished: true });
  assert.deepEqual(t.finish(), { request: null, completed: false, reply: null });
});
for (const silent of [true, false])
  test('wake, context, target and gap with no retries, silent=' + silent, async () => {
    const { t, tick, send, state, now } = rig();
    const plays = [];
    const g = { left: () => 10000000, uncertain: () => false };
    const d = driver(
      g,
      t,
      async (clip) => {
        if (silent && clip === 'c') assert.equal(now() - 45000 - 1300, 4000);
        plays.push(clip);
        tick(1300);
        if (!silent) {
          state('speaking');
          tick(900);
          send('voice/heard', { request: 9, text: 'target', finished: true });
          send('voice/said', { request: 9, text: 'synthetic', finished: true });
        }
      },
      async () => ({ offset_ms: 2, rtt_ms: 2 }),
      now,
      () => 1800000000000 + now(),
      tick,
    );
    await d.initial();
    assert.equal(now(), 45000);
    const result = await d.run({
      category: 'tools',
      wake: 'w',
      context: 'c',
      target: 't',
      prompt: 'target',
      ms: 1300,
      last: 1250,
    });
    assert.deepEqual(plays, ['w', 'c', 't']);
    assert.equal(result.heard.completed, !silent);
    assert.deepEqual(result.heard_requests, silent ? [] : [9]);
    assert(result.tap_continuous);
    assert(result.uncertainty_ms >= 3);
    assert.equal(result.target_start_ms, Math.round(Number(result.start) * 1000));
    assert(result.reply_wait_end_ms > Number(result.end) * 1000);
    assert(result.reply_wait_end_ms < 1800000000000 + now() - 21000);
    assert.equal(result.waits.wake, silent ? 'silent' : 'rested');
    assert.equal(result.waits.target, silent ? 'silent' : 'rested');
    assert(1800000000000 + now() >= Number(result.end) * 1000 + 24990);
    if (silent) assert(now() >= 45000 + 4000 + 60000 + 60000 + 22000);
  });

test('lamp-only continuation must finish and must belong to this target', () => {
  for (const mode of ['complete', 'unfinished', 'stray', 'before', 'outside', 'interleaved']) {
    const { t, send } = rig();
    const hear = (request, text) => send('voice/heard', { request, text, finished: true });
    const say = (request, text, finished = true) => send('voice/said', { request, text, finished });
    if (mode === 'outside') say(6, 'earlier');
    t.begin('synthetic');
    hear(5, 'synthetic');
    if (mode === 'before') say(6, 'earlier');
    say(5, 'Start.', mode !== 'interleaved');
    if (mode === 'stray') hear(6, 'unrelated');
    if (!['before', 'outside'].includes(mode)) say(6, 'End.', mode !== 'unfinished');
    if (mode === 'interleaved') say(5, ' More.');
    const result = t.finish();
    if (mode === 'complete') {
      assert.equal(result.reply, 'Start. End.');
      assert(result.completed);
    } else if (mode === 'unfinished') {
      assert.equal(result.reply, null);
      assert(!result.completed);
    } else {
      assert(!result.reply?.includes('End.'));
      assert(!result.reply?.includes('earlier'));
    }
  }
});
test('apostrophes stay inside the distinct-word hearing match', () => {
  const { t, send } = rig();
  t.begin("don't");
  send('voice/heard', { request: 1, text: "Don't", finished: true });
  send('voice/heard', { request: 2, text: 'don t', finished: true });
  send('voice/said', { request: 1, text: 'ok', finished: true });
  assert.equal(t.finish().request, 1);
});
test('join only unambiguous continuations, with no numeric adjacency requirement', () => {
  const { t, send } = rig();
  const say = (request, text, finished = true) => send('voice/said', { request, text, finished });
  const hear = (request, text) => send('voice/heard', { request, text, finished: true });
  hear(2, 'previous');
  t.prime('target');
  hear(9, 'target');
  t.begin();
  say(9, 'First.');
  say(2, 'exclude');
  say(14, 'Thi', false);
  say(14, 'rd.');
  say(11, 'Second.');
  hear(17, 'stray');
  say(18, 'exclude');
  assert.deepEqual(t.finish(), {
    request: 9,
    completed: true,
    reply: 'First. Second. Third.',
    follow_on_requests: [11, 14],
  });
});

test('tools exclusion includes partial hearings, pre-sync and gap, without words', () => {
  const { t, send } = rig();
  t.prime('synthetic');
  const hear = (request, finished = false) =>
    send('voice/heard', { request, finished, text: 'synthetic' });
  hear(8);
  t.begin();
  hear(9);
  hear(9, true);
  hear(10);
  assert.deepEqual(t.requests(), [8, 9, 10]);
  assert.equal(t.finish().request, 9);
  t.begin('synthetic');
  assert.deepEqual(t.requests(), []);
  assert(t.identified());
  hear(null);
  assert(!t.identified());
  hear(17, true);
  assert(!t.identified());
  assert.equal(t.finish().request, 17);
  t.begin('synthetic');
  assert(t.identified());
  assert.throws(() => hear(-1));
});

test('one cut follows sustained speech without wake or reusing the story request', async () => {
  const { t, tick, send, state, now, advance } = rig();
  const plays = [];
  const d = driver(
    { left: () => 1e7, uncertain: () => false },
    t,
    async (clip) => {
      plays.push(clip);
      tick(1200);
      if (clip === 'story') {
        send('voice/heard', { request: 8, text: 'story', finished: true });
        state('speaking');
      } else if (clip === 'cut') {
        send('voice/heard', { request: 9, text: 'question', finished: true });
        state('speaking');
        send('voice/said', { request: 9, text: 'reply', finished: true });
        tick(500);
      }
    },
    async () => ({ offset_ms: 4, rtt_ms: 8 }),
    now,
    () => 1800000000000 + now(),
    (ms) => {
      if (plays.at(-1) === 'story') {
        // Refresh state while continuing to speak.
        tickSpeaking(ms);
      } else tick(ms);
    },
  );
  function tickSpeaking(ms) {
    advance(ms);
    state('speaking');
  }
  const result = await d.run({
    wake: 'wake',
    prompt: 'story',
    target: 'story',
    ms: 1200,
    last: 1100,
    cut: { target: 'cut', prompt: 'question', ms: 1200, last: 1100 },
  });
  assert.deepEqual(plays, ['wake', 'story', 'cut']);
  assert.equal(result.heard.request, 8);
  assert(result.cut_attempt);
  assert.equal(result.next.heard.request, 9);
  assert.equal(result.next.heard.reply, 'reply');
});
