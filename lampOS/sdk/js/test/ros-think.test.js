// say, thinkFast, thinkSlow (src/ros/think.js): the kit's test_think.py and the say test of test_client.py, against the fake bridge.
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
import { test } from 'node:test';
import { ServiceError, SlowAnswer, SlowTask, Timeout, thinkTuning } from '../src/ros/index.js';
import { FakeLamp } from '../src/testing.js';

const STORE = '0123456789abcdef0123456789abcdef';
const ANSWER = 'Sunny tomorrow, 24 C.';
const EVENTS = 'think/slow/events';

async function start(t) {
  const fake = await FakeLamp.start();
  const ros = await fake.connectRos();
  t.after(async () => { await ros.close(); await fake.stop(); });
  return { fake, ros };
}
const until = async (check, what, ms = 3000) => { for (let i = 0; i < ms / 10 && !check(); i += 1) await sleep(10); assert.ok(check(), `never: ${what}`); };
const subCount = (fake) => [...fake.ros.sessions.values()].reduce((sum, x) => sum + x.subs.size, 0);
const subscribedTo = (fake, topic) => [...fake.ros.sessions.values()].some((s) => [...s.subs.values()].includes(topic));
// The services this fake lists are the ones the client knew at connect; a replaced one answers under its old id.
const withTuning = (t, changes) => { const old = { ...thinkTuning }; Object.assign(thinkTuning, changes); t.after(() => Object.assign(thinkTuning, old)); };

// think/slow as the bridge gives it (the kit's FakeAgent, its fast path): {task} asked, {task_id, store} answered, then the task's events.
function fakeAgent(fake, { end = 'finished', error = null, answer = ANSWER, ends = true, delay = 0, otherStoreFirst = false, uncertain = false } = {}) {
  const agent = { requests: [], violations: [] };
  const event = (state, more = {}) => ({ task_id: '42', store: STORE, state, completion: 'unverified', ...more });
  const step = (n, kind, tool = '') => ({ task: 42, engine: 'openclaw', n, kind, tool, args: '', result: '', store_id: STORE });
  fake.ros.addTopic(EVENTS, 'json', 'event');
  const work = async () => {
    await sleep(10);
    const emit = (e) => fake.ros.publish(EVENTS, e);
    if (uncertain) { emit(event('unknown', { error: 'agent handoff outcome is uncertain; do not blindly resubmit' })); return; }
    emit(event('queued'));
    emit({ ...event('queued'), task_id: '41' });
    if (otherStoreFirst) emit({ ...event('finished', { answer: "Another store's task 42: not this answer.", untrusted: true }), store: 'f'.repeat(32) });
    emit(event('unknown'));
    emit(event('starting'));
    emit(event('working', { step: step(1, 'call', 'web_search') }));
    emit(event('working', { step: step(2, 'reply') }));
    if (!ends) return;
    await sleep(delay);
    if (end === 'finished') emit(event('finished', { answer, untrusted: true }));
    else emit(event(end, error ? { error } : {}));
  };
  fake.ros.service('think/slow', (request) => {
    agent.requests.push(request);
    if (Object.keys(request).join() !== 'task') throw new Error('expected {task: string}');
    if (!subscribedTo(fake, EVENTS)) agent.violations.push(`think/slow called before subscribing to ${EVENTS}`);
    work();
    if (uncertain) throw new Error(`confirmation outcome unknown for ${STORE}:42; listen for its events before resubmitting`);
    return { task_id: '42', store: STORE };
  });
  return agent;
}
// A client that learns of a replaced service handler needs no wait: `service()` on a known name swaps its handler in place.
const thinkFast = (request) => {
  const { prompt, system, persona = true } = request;
  if (typeof prompt !== 'string' || !prompt.trim() || !(system === undefined || typeof system === 'string') || typeof persona !== 'boolean'
    || Object.keys(request).some((k) => !['prompt', 'system', 'persona'].includes(k))) return { error: 'invalid_request' };
  return { text: 'Time for a short walk.' };
};

test('thinkFast returns the text', async (t) => {
  const { fake, ros } = await start(t);
  fake.ros.service('think/fast', thinkFast);
  assert.equal(await ros.thinkFast('A warm one-line hello', { system: 'You are a desk lamp.' }), 'Time for a short walk.');
  assert.deepEqual(fake.ros.calls('think/fast'), [{ prompt: 'A warm one-line hello', system: 'You are a desk lamp.' }]);
});

test('thinkFast raises on an error answer', async (t) => {
  const { fake, ros } = await start(t);
  fake.ros.service('think/fast', () => ({ error: 'no such socket' }));
  await assert.rejects(ros.thinkFast('Hi'), (e) => e instanceof ServiceError && e.why === 'think/fast: no such socket');
  fake.ros.service('think/fast', () => ({ nothing: 1 }));
  await assert.rejects(ros.thinkFast('Hi'), (e) => /think\/fast answered no text: \{"nothing":1\}/.test(e.why));
});

test('thinkFast answers as the lamp unless told not to; persona is sent only when off', async (t) => {
  const { fake, ros } = await start(t);
  fake.ros.service('think/fast', thinkFast);
  assert.equal(await ros.thinkFast('A warm hello'), 'Time for a short walk.');
  assert.deepEqual(fake.ros.calls('think/fast').at(-1), { prompt: 'A warm hello' });
  await ros.thinkFast('Label this: tea', { system: 'Answer with one word.', persona: false });
  assert.deepEqual(fake.ros.calls('think/fast').at(-1), { prompt: 'Label this: tea', system: 'Answer with one word.', persona: false });
  await ros.thinkFast('A warm hello', { system: 'One sentence.', persona: true });
  assert.deepEqual(fake.ros.calls('think/fast').at(-1), { prompt: 'A warm hello', system: 'One sentence.' });
  await assert.rejects(ros.thinkFast('A warm hello', { persona: 'no' }), (e) => e instanceof TypeError && /persona is true/.test(e.message));
  await assert.rejects(ros.thinkFast('  '), (e) => e instanceof RangeError && /a prompt is a sentence/.test(e.message));
});

test('thinkSlow follows its events and returns the finished answer', async (t) => {
  const { fake, ros } = await start(t);
  const agent = fakeAgent(fake);
  const steps = [];
  assert.equal(String(await ros.thinkSlow("Check tomorrow's weather", { onStep: (s) => steps.push(s), timeout: 5000 })), ANSWER);
  assert.deepEqual(agent.requests, [{ task: "Check tomorrow's weather" }]);
  assert.deepEqual(agent.violations, []);
  assert.deepEqual(steps.map((s) => [s.task, s.n, s.kind, s.tool]), [[42, 1, 'call', 'web_search'], [42, 2, 'reply', '']]);
  await until(() => subCount(fake) === 0, 'the events subscription is let go');
});

test("thinkSlow never takes another store's task of the same number", async (t) => {
  const { fake, ros } = await start(t);
  fakeAgent(fake, { otherStoreFirst: true });
  assert.equal(String(await ros.thinkSlow("Check tomorrow's weather", { timeout: 5000 })), ANSWER);
});

test("thinkSlow times out on another store's answer alone", async (t) => {
  const { fake, ros } = await start(t);
  fakeAgent(fake, { otherStoreFirst: true, ends: false });
  await assert.rejects(ros.thinkSlow("Check tomorrow's weather", { timeout: 400 }), (e) => e instanceof Timeout && /did not finish task 42 within 0.4 s/.test(e.why));
});

for (const [end, error, said] of [
  ['failed', 'not_sent', /the lamp's agent failed on task 42: not_sent/],
  ['stopped', 'cancelled', /the lamp's agent stopped on task 42: cancelled/],
  ['needs_input', null, /stopped on task 42 to ask for more/],
  ['unknown', 'tracking timed out; the agent may still be working', /lost track of task 42: tracking timed out; .* don't hand it over again/],
]) {
  test(`thinkSlow says an end that is not an answer: ${end}`, async (t) => {
    const { fake, ros } = await start(t);
    fakeAgent(fake, { end, error });
    await assert.rejects(ros.thinkSlow("Check tomorrow's weather", { timeout: 5000 }), (e) => e instanceof ServiceError && said.test(e.why));
    await until(() => subCount(fake) === 0, 'the events subscription is let go');
  });
}

test("thinkSlow keeps the caller's deadline while the agent works", async (t) => {
  const { fake, ros } = await start(t);
  fakeAgent(fake, { delay: 1000 });
  const started = Date.now();
  await assert.rejects(ros.thinkSlow("Check tomorrow's weather", { timeout: 300 }), (e) => e instanceof Timeout && /did not finish task 42 within 0.3 s; it goes on on the lamp/.test(e.why));
  assert.ok(Date.now() - started < 600);
  await until(() => subCount(fake) === 0, 'the events subscription is let go');
});

test('thinkSlow says an uncertain hand-over, and not to send it again', async (t) => {
  const { fake, ros } = await start(t);
  fakeAgent(fake, { uncertain: true });
  await assert.rejects(ros.thinkSlow("Check tomorrow's weather", { timeout: 5000 }), (e) => e instanceof ServiceError && /confirmation outcome unknown for .*listen for its events before resubmitting/.test(e.why));
});

test('thinkSlow on a bridge without its events hands nothing over', async (t) => {
  const { fake, ros } = await start(t);
  withTuning(t, { rescanWait: 50 });
  fake.ros.service('think/slow', () => ({ task_id: '42', store: STORE }));
  await assert.rejects(ros.thinkSlow("Check tomorrow's weather", { timeout: 5000 }), (e) => e instanceof ServiceError && new RegExp(`has no ${EVENTS}`).test(e.why));
  assert.deepEqual(fake.ros.calls('think/slow'), []);
});

for (const late of [null, 300]) {
  test(`thinkSlow keeps its deadline while its events channel is looked for (${late === null ? 'never' : 'advertised late'})`, async (t) => {
    const { fake, ros } = await start(t);
    fake.ros.service('think/slow', () => ({ task_id: '42', store: STORE }));
    if (late !== null) setTimeout(() => fake.ros.addTopic(EVENTS, 'json', 'event'), late).unref();
    const started = Date.now();
    await assert.rejects(ros.thinkSlow("Check tomorrow's weather", { timeout: 50 }), (e) => e instanceof Timeout && new RegExp(`${EVENTS} wasn't there within 0.05 s; nothing was handed over`).test(e.why));
    assert.ok(Date.now() - started < 250);
    assert.deepEqual(fake.ros.calls('think/slow'), []);
  });
}

test('thinkSlow on a bridge whose think/slow is not in yet', async (t) => {
  const { fake, ros } = await start(t);
  fake.ros.addTopic(EVENTS, 'json', 'event');
  fake.ros.service('think/slow', () => { throw new Error('not yet'); });
  await assert.rejects(ros.thinkSlow("Check tomorrow's weather", { timeout: 5000 }), (e) => e instanceof ServiceError && /not yet/.test(e.why));
});

test("thinkSlow's answer is a String that says its task", async (t) => {
  const { fake, ros } = await start(t);
  fakeAgent(fake);
  const answer = await ros.thinkSlow("Check tomorrow's weather");
  assert.ok(answer instanceof SlowAnswer && answer instanceof String);
  assert.equal(answer == ANSWER, true); // eslint-disable-line eqeqeq
  assert.deepEqual([answer.taskId, answer.store], ['42', STORE]);
  assert.equal(answer.toUpperCase(), ANSWER.toUpperCase());
  assert.equal(`${answer}`, ANSWER);
});

test('thinkSlow without an answer gives null', async (t) => {
  const { fake, ros } = await start(t);
  fakeAgent(fake, { answer: '  ' });
  assert.equal(await ros.thinkSlow("Check tomorrow's weather"), null);
});

test('thinkSlow with wait: false gives a SlowTask at once, followed as it goes', async (t) => {
  const { fake, ros } = await start(t);
  fakeAgent(fake, { delay: 150 });
  const task = await ros.thinkSlow('Plan my evening', { wait: false });
  assert.ok(task instanceof SlowTask);
  assert.deepEqual([task.taskId, task.store, task.done], ['42', STORE, false]);
  assert.equal(typeof task.status(), 'string');
  await assert.rejects(task.answer({ timeout: 20 }), (e) => e instanceof Timeout && /task 42 hasn't ended within 0.02 s; it goes on on the lamp/.test(e.why));
  assert.equal(String(await task.answer()), ANSWER);
  assert.equal(task.status(), 'finished');
  assert.equal(task.done, true);
  assert.equal(String(await task.answer({ timeout: 10 })), ANSWER);
  await until(() => subCount(fake) === 0, 'the events subscription is let go');
});

test('a SlowTask that ends badly rejects its answer() with what thinkSlow would', async (t) => {
  const { fake, ros } = await start(t);
  fakeAgent(fake, { end: 'failed', error: 'not_sent' });
  const task = await ros.thinkSlow('Plan my evening', { wait: false });
  await assert.rejects(task.answer(), (e) => e instanceof ServiceError && /failed on task 42: not_sent/.test(e.why));
  assert.equal(task.status(), 'failed');
});

test('onState says each state once and again every progressEvery while it stays', async (t) => {
  const { fake, ros } = await start(t);
  withTuning(t, { progressEvery: 40 });
  fakeAgent(fake, { delay: 150 });
  const said = [];
  await ros.thinkSlow("Check tomorrow's weather", { timeout: 5000, onState: (state, s) => said.push([state, s]) });
  assert.deepEqual(said.slice(0, 3).map(([state]) => state), ['queued', 'starting', 'working']);
  assert.ok(said.filter(([state]) => state === 'working').length >= 2, 'a still-at-it for working');
  assert.ok(said.every(([, s]) => typeof s === 'number' && s >= 0));
});

test('say says it word for word, and again only when it was not made in time', async (t) => {
  const { fake, ros } = await start(t);
  withTuning(t, { sayAgainAfter: 50 });
  const answers = [];
  fake.ros.service('voice/say', () => answers.shift());
  const slow = { outcome: 'refused', why: 'not rendered: not within 6 s' };
  answers.push(slow, { outcome: 'spoken' });
  assert.deepEqual(await ros.say('Sunny tomorrow.'), { outcome: 'spoken' });
  assert.deepEqual(fake.ros.calls('voice/say').slice(-2), Array(2).fill({ text: 'Sunny tomorrow.', exact: true }));
  answers.push(slow, slow);
  assert.deepEqual(await ros.say('Sunny tomorrow.'), slow);    // once again, then its outcome as it is
  for (const other of [{ outcome: 'refused', why: 'paused' }, { outcome: 'muted' }, { outcome: 'dropped', why: 'busy' }]) {
    answers.push(other);
    const calls = fake.ros.calls('voice/say').length;
    assert.deepEqual(await ros.say('Sunny tomorrow.'), other);
    assert.equal(fake.ros.calls('voice/say').length, calls + 1);
  }
  answers.push(slow);
  assert.deepEqual(await ros.say('Sunny tomorrow.', { retries: 0 }), slow);
  await assert.rejects(ros.say('  '), (e) => e instanceof RangeError && /a text to say is a sentence/.test(e.message));
  await assert.rejects(ros.say('Hi', { retries: -1 }), (e) => e instanceof RangeError && /retries is a whole number/.test(e.message));
});
