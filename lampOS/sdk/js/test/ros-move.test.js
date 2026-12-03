// move() and gesture() (src/ros/move.js): the kit's test_move.py, against the fake bridge with a body behind body/mood (the kit's FakeBody).
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
import { test } from 'node:test';
import { GESTURES, MOVE_JOINTS, ServiceError, Timeout, moveCounts, moveRequest, moveTuning, programMoveName } from '../src/ros/index.js';
import { FakeLamp } from '../src/testing.js';

const until = async (check, what, ms = 3000) => { for (let i = 0; i < ms / 5 && !check(); i += 1) await sleep(5); assert.ok(check(), `never: ${what}`); };

// A standing lamp's body/limits and joints, as a real lamp said them (the kit's testing.py LIMITS, LIMITS_WITH_REACH, LIMITS_APP_REACH).
const LIMITS = {
  joints: [
    { name: 'base_yaw', min: 1564, max: 2524, home: 2044 },
    { name: 'shoulder', min: 1628, max: 3061, folded: 2048, stand: 2641 },
    { name: 'elbow', min: 1628, max: 2999, folded: 2048, stand: 2579 },
    { name: 'head_roll', min: 2046, max: 2048, home: 2047 },
    { name: 'head_pitch', min: 1864, max: 2029, home: 2014 },
  ],
  speed: 300.0, acceleration: 1800.0, force: 600, heat_stop: 69, stands: true,
};
const withReach = (reaches, more = {}) => ({ ...LIMITS, joints: LIMITS.joints.map((joint, i) => ({ ...joint, reach: { low: reaches[i][0], high: reaches[i][1] } })), ...more });
const LIMITS_WITH_REACH = withReach([[250, 250], [350, 350], [350, 350], [200, 200], [200, 200]]);
const LIMITS_APP_REACH = withReach([[150, 150], [918, 378], [870, 378], [15, 15], [400, 1000]], { app_reach: true });
const STANDING = { name: ['base_yaw', 'shoulder', 'elbow', 'head_roll', 'head_pitch'], position: [-0.0138, 0.7731, 0.6765, -0.0092, -0.2393], velocity: [], effort: [], commanded: [] };
const expression = (asleep) => ({ stamp: { clock_id: 'boot-1203', at_us: 5_000_000_000, seq: 1 }, enabled: true, behaviours: [asleep ? 'sleeping' : 'breathing'], missing: [], warnings: [], body: true, light: true, asleep });

const LOOK = [[0, 0, 0, 0, 0], [3, 0, 15, 0, 0], [0, 0, 0, 0, 0], [3, 0, -15, 0, 0], [0, 0, 0, 0, 0]];
const OVER = (name) => ({ name, state: 'over' });

// The body behind body/mood (the kit's FakeBody): a gesture or a move is answered { sent: true }, and the body's word on it follows on
// body/gesture, began then over; or dropped, as the options say.
function fakeBody(fake, { drop = false, why = null, reason = null, asleep = false, silent = false, after = 20, stale = false, flood = 0, limits = LIMITS } = {}) {
  const bus = fake.ros;
  const body = { asked: [], drop, why, reason, silent, after, stale, flood, fields: null, told: 0 };
  bus.addTopic('body/gesture', 'lamp_msgs/BodyGesture', 'event');
  bus.addTopic('body/limits', 'lamp_msgs/BodyLimits', 'latest', limits);
  bus.addTopic('expression/state', 'lamp_msgs/ExpressionState', 'latest', expression(asleep));
  bus.addTopic('expression/sleep_claim', 'lamp_msgs/ExpressionSleepClaim', 'latest', { skill: 'night-sleep', on: true });
  bus.channels.get('body/joint_states').kept = STANDING;
  body.sleeps = (now) => bus.publish('expression/state', expression(now));
  const say = (event) => bus.publish('body/gesture', event);
  const play = async (name) => {
    if (body.stale) say({ name, state: 'over' });
    await sleep(body.after);
    say({ name: 'idle', state: 'began' });   // the body's own
    if (body.drop) {   // why, then reason last, as the body orders its fields
      const fields = body.fields ?? { ...(body.why ? { why: body.why } : {}), ...(body.reason ? { reason: body.reason } : {}) };
      say({ name, state: 'dropped', ...fields });
      body.told += 1;
      return;
    }
    say({ name, state: 'began' });
    await sleep(body.after);
    say({ name, state: 'over' });
    body.told += 1;
  };
  bus.service('body/mood', (request) => {
    body.asked.push(request);
    const name = request.gesture ?? request.move?.name;
    const known = bus.channels.get('body/limits').kept?.gestures;
    if (request.gesture !== undefined && known && !known.includes(name)) {
      setImmediate(() => say({ name, state: 'dropped', reason: 'not a gesture this body has' }));
      return { sent: true };
    }
    if (name && body.flood) {
      say({ name, state: 'dropped', why: 'dropped: held by a hand' });
      for (let i = 0; i < body.flood - 3; i += 1) say({ name: 'idle', state: 'began' });
      say({ name, state: 'began' });
      say({ name, state: 'over' });
    } else if (name && !body.silent) {
      play(name);
    }
    return { sent: true };
  });
  return body;
}

// A fake lamp and a connection; `body` options give it a body behind body/mood (false: none). The topics are made before the connection.
async function start(t, body = {}) {
  moveTuning.moveNames.clear();
  const fake = await FakeLamp.start();
  // The fake lamp has a body by default; `body: false` is a lamp with none.
  if (body === false) for (const topic of ['body/gesture', 'body/limits', 'expression/state', 'expression/sleep_claim']) fake.ros.removeTopic(topic);
  const played = body === false ? null : fakeBody(fake, body);
  const ros = await fake.connectRos();
  const warnings = [];
  t.mock.method(console, 'warn', (text) => { warnings.push(String(text)); });
  t.after(async () => { await ros.close(); await fake.stop(); });
  return { fake, ros, body: played, warnings };
}
const withTuning = (t, changes) => { const old = { ...moveTuning }; Object.assign(moveTuning, changes); t.after(() => Object.assign(moveTuning, old)); };
const mood = (fake) => fake.ros.calls('body/mood');

// Each pose and the counts lamp-school's toCounts gives for it, worked out from its own expression, Math.round((deg * WAY[i]) / (360 / 4096)).
const LAMP_SCHOOL = [
  [[10, -5, 2.5, 45, -90], [-114, -57, 28, 512, -1024]],
  [[45 / 1024, 45 / 1024, -45 / 1024, (2.5 * 45) / 512, (-2.5 * 45) / 512], [0, 1, 0, 3, -2]],   // half a count each way: a half goes up
  [[-15, 7.3, -22, 30.05, 0.04], [171, 83, -250, 342, 0]],
];

test('degrees become the body\'s counts as lamp-school makes them', () => {
  for (const [degrees, counts] of LAMP_SCHOOL) assert.deepEqual(moveCounts([degrees]), [counts]);
});

test('the head\'s pitch is up and the rest go with their counts', () => {
  assert.deepEqual([...MOVE_JOINTS], ['head_pitch', 'head_roll', 'base_yaw', 'shoulder', 'elbow']);
  const turn = 4096 / 360;
  const [up, right] = moveCounts([[90, 0, 0, 0, 0], [0, 0, 90, 0, 0]]);
  assert.deepEqual(up, [Math.round(-90 * turn), 0, 0, 0, 0]);   // the head up is fewer counts
  assert.deepEqual(right, [0, 0, Math.round(90 * turn), 0, 0]);   // the base to the lamp's right is more
});

test('move sends exactly the body\'s move on body/mood', async (t) => {
  const { fake, ros } = await start(t, false);
  const nodUp = [[0, 0, 0, 0, 0], [10, 0, 0, 0, 0], [0, 0, 0, 0, 0]];
  assert.deepEqual(await ros.move(nodUp, { stepMs: 750, name: 'nod-up', wait: false }), { sent: true });   // the fake's default body/mood answers sent
  assert.deepEqual(mood(fake), [{ move: { name: 'nod-up', step_ms: 750, frames: [[0, 0, 0, 0, 0], [-114, 0, 0, 0, 0], [0, 0, 0, 0, 0]] } }]);
});

test('a move waited for with the defaults is named after the program and returns the body\'s word', async (t) => {
  const { fake, ros } = await start(t);
  const frames = [[0, 0, 0, 0, 0], [0, 0, 0, 45, -45], [0, 0, 0, 45, -45], [0, 0, 0, 0, 0]];
  const name = programMoveName();
  assert.deepEqual(await ros.move(frames), OVER(name));
  const leant = [0, 0, 0, 512, -512];
  assert.deepEqual(mood(fake), [{ move: { name, step_ms: 600, frames: [[0, 0, 0, 0, 0], leant, leant, [0, 0, 0, 0, 0]] } }]);
  assert.deepEqual(await ros.move(frames, { wait: false }), { sent: true });
});

test('a frame of the wrong length or kind is refused before anything is sent', async (t) => {
  const { fake, ros } = await start(t);
  const zero = [0, 0, 0, 0, 0];
  await assert.rejects(ros.move([zero, [1, 2, 3, 4], zero]), { name: 'RangeError', message: /frame 1 has 4 values, not 5/ });
  await assert.rejects(ros.move([]), { name: 'RangeError', message: /a move has frames/ });
  await assert.rejects(ros.move([5]), { name: 'TypeError', message: /frame 0 is not five numbers/ });
  await assert.rejects(ros.move('nod'), { name: 'TypeError', message: /a list of frames/ });
  await assert.rejects(ros.move([[0, 0, 'left', 0, 0]]), { name: 'TypeError', message: /frame 0's base_yaw is not a number/ });
  await assert.rejects(ros.move([[true, 0, 0, 0, 0]]), { name: 'TypeError', message: /frame 0's head_pitch is not a number/ });
  await assert.rejects(ros.move([[0, 0, 0, 0, NaN]]), { name: 'RangeError', message: /frame 0's elbow is NaN/ });
  await assert.rejects(ros.move([zero], { stepMs: 0 }), { name: 'RangeError', message: /step_ms 0 is not from 40 to 1000/ });
  await assert.rejects(ros.move([zero], { stepMs: 7.5 }), { name: 'RangeError', message: /step_ms is a whole number/ });
  assert.deepEqual(mood(fake), []);
});

test('what every move keeps is checked and reach is left to the body', async (t) => {
  const { fake, ros } = await start(t);
  const zero = [0, 0, 0, 0, 0];
  const up = [zero, [5, 0, 0, 0, 0], zero];
  const cases = [
    [{ frames: up, stepMs: 39 }, 'step_ms 39 is not from 40 to 1000'],
    [{ frames: up, stepMs: 1001 }, 'step_ms 1001 is not from 40 to 1000'],
    [{ frames: up, stepMs: 40 }, 'it lasts 80 ms (3 frames, 40 ms apart), not 1500 to 10000'],
    [{ frames: Array(12).fill(zero), stepMs: 1000 }, 'it lasts 11000 ms'],
    [{ frames: [zero, [5, 0, 0, 0, 0]], stepMs: 1000 }, 'begins and ends standing'],
    [{ frames: [[1, 0, 0, 0, 0], [5, 0, 0, 0, 0], zero], stepMs: 1000 }, 'begins and ends standing'],
    [{ frames: up, stepMs: 750, name: 'Look Up' }, "'Look Up' is not a move's name"],
    [{ frames: up, stepMs: 750, name: 'x'.repeat(33) }, "is not a move's name: 1 to 32 of a-z, 0-9, - and _"],
  ];
  for (const [{ frames, ...options }, said] of cases) {
    await assert.rejects(ros.move(frames, options), (error) => error instanceof RangeError && error.message.includes(said), said);
  }
  assert.deepEqual(mood(fake), []);
  // A sliver of a degree is no count: it still ends standing.
  assert.deepEqual(await ros.move([[0, 0, 0, 0, 0.01], [5, 0, 0, 0, 0], zero], { stepMs: 750, name: 'look_up-2', wait: false }), { sent: true });
  // Past any lamp's reach, on a lamp that says none: still sent; the body judges and says so on body/gesture.
  await ros.move([zero, [0, 0, 0, 0, 170], zero], { stepMs: 750, wait: false });
  assert.deepEqual(mood(fake)[1].move.frames[1], [0, 0, 0, 0, 1934]);
});

test('a move waited for returns the body\'s word once it is over', async (t) => {
  const { ros, body } = await start(t);
  assert.deepEqual(await ros.move(LOOK, { name: 'look' }), OVER('look'));
  assert.deepEqual(body.asked, [{ move: { name: 'look', step_ms: 600, frames: moveCounts(LOOK) } }]);
});

test('a move the body dropped raises saying why', async (t) => {
  const { ros, body } = await start(t, { drop: true, why: 'dropped: busy, conversation' });
  const dropped = (message) => ({ constructor: ServiceError, why: message });
  await assert.rejects(ros.move(LOOK, { name: 'look' }), dropped('the body dropped look: busy, conversation'));
  body.why = null; body.after = 300;   // as a lamp asleep drops it: later, and saying nothing
  body.sleeps(true);
  await assert.rejects(ros.move(LOOK, { name: 'look' }), dropped('the body dropped look: the lamp is asleep (night-sleep holds the body)'));
  body.why = 'dropped: asleep';
  await assert.rejects(ros.move(LOOK, { name: 'look' }), dropped('the body dropped look: the lamp is asleep (night-sleep holds the body)'));
  body.why = null;
  body.sleeps(false);
  await assert.rejects(ros.move(LOOK, { name: 'look' }), /the body dropped look: the body gave no reason/);
});

test('a move the body says nothing of times out', async (t) => {
  const { ros } = await start(t, { silent: true });
  const started = Date.now();
  await assert.rejects(ros.move(LOOK, { name: 'look', timeout: 400 }), (e) => e instanceof Timeout && e.why === 'the body said nothing of look within 0.4 s: it may not have played');
  assert.ok(Date.now() - started < 1000);
});

test('waiting needs the body\'s word', async (t) => {
  const { fake, ros } = await start(t, false);
  withTuning(t, { rescanWait: 100 });
  await assert.rejects(ros.move(LOOK), (e) => e instanceof ServiceError && /says nothing of its gestures/.test(e.message));
  assert.deepEqual(mood(fake), [], 'nothing sent that could not be followed');
});

test('a frame past a joint\'s reach is a warning', async (t) => {
  const { ros, warnings } = await start(t);
  const frames = [[0, 0, 0, 0, 0], [20, 0, 15, 0, 0], [-3, 0, -50, 40, 0], [0, 0, 0, 0, 0]];
  assert.deepEqual(await ros.move(frames, { wait: false }), { sent: true });
  assert.deepEqual(warnings, [
    'lampos ros: frame 1 asks head_pitch for 20.0° up, past its reach on this lamp (1.3° down to 13.2° up from standing): it goes only as far as it reaches',
    'lampos ros: frame 2 asks base_yaw for 50.0° left, past its reach on this lamp (42.2° left to 42.2° right from standing): it goes only as far as it reaches',
    'lampos ros: frame 2 asks shoulder for +40.0°, past its reach on this lamp (-89.0° to +36.9° from standing): it goes only as far as it reaches',
  ]);
  warnings.length = 0;
  await ros.move(LOOK);
  assert.deepEqual(warnings, []);
});

test('a joint resting outside its window is no warning', async (t) => {
  const { fake, ros, warnings } = await start(t);
  fake.ros.publish('body/joint_states', { ...STANDING, position: [-0.0138, 0.7731, 0.6765, -0.0092, -0.2393] });
  await ros.move(LOOK);
  assert.deepEqual(warnings, []);
});

test('a program\'s moves are named after it the same each run', async (t) => {
  const { ros, body } = await start(t);
  const named = (first) => programMoveName(['node', first], {});
  for (const [first, name] of [
    ['/home/me/kit/Peek Left.js', 'peek-left'],
    ['06-move.js', '06-move'],
    ['', 'move'],   // a prompt
    ['-c', 'move'],
    ['/x/moth/main.js', 'moth'],   // its folder's
    ['/x/moth/index.js', 'moth'],
    ['/x/ipykernel_launcher.py', 'move'],
    [`/x/${'a'.repeat(40)}.js`, 'a'.repeat(32)],
  ]) assert.equal(named(first), name, first);
  assert.equal(programMoveName(['node'], {}), 'move');
  const name = programMoveName();
  await ros.move(LOOK);
  await ros.move(LOOK, { wait: true });
  assert.deepEqual(body.asked.map((asked) => asked.move.name), [name, name]);
});

test('a folder app\'s moves are named after its folder or its app', () => {
  assert.equal(programMoveName(['node', '/tmp/Moth Light/main.js'], {}), 'moth-light');
  assert.equal(programMoveName(['node', '/tmp/peek.js'], {}), 'peek');
  assert.equal(programMoveName(['node', '/tmp/peek.js'], { LAMP_APP: 'curtain-call' }), 'curtain-call');
});

test('a program sending many move names is told', async (t) => {
  const { ros, warnings } = await start(t);
  for (let n = 0; n < 10; n += 1) {
    await ros.move(LOOK, { name: `look-${n}`, wait: false });
    await ros.move(LOOK, { name: 'look-0', wait: false });   // a name again is no new one
  }
  assert.deepEqual(warnings, ["lampos ros: this program has sent moves of 9 names; the body keeps 64 at most, each until it restarts, and drops a new one past that: a move's name is like a file name: reuse it; changing the frames under the same name replaces the move"]);
});

test('an earlier move\'s over never ends the wait for this one', async (t) => {
  const { ros, body } = await start(t, { stale: true, drop: true });
  await assert.rejects(ros.move(LOOK, { name: 'look' }), /the body dropped look: /);
  body.drop = false;   // and played: its own began, then its over
  assert.deepEqual(await ros.move(LOOK, { name: 'look' }), OVER('look'));
});

test('a move says who asks and how much it matters', async (t) => {
  const { ros, body } = await start(t);
  assert.deepEqual(await ros.move(LOOK, { name: 'look', priority: 'skill', source: 'skill:showcase' }), OVER('look'));
  assert.equal(body.asked.at(-1).source, 'skill:showcase');
  assert.equal(body.asked.at(-1).priority, 'skill');
  await ros.move(LOOK, { name: 'look' });
  assert.ok(!('source' in body.asked.at(-1)) && !('priority' in body.asked.at(-1)));
  for (const [bad, said] of [
    [{ priority: 'boss' }, 'a priority is one of idle, skill, conversation, safety, person'],
    [{ priority: 'Skill' }, 'a priority is one of'],
    [{ source: '' }, 'a source names who asks'],
    [{ source: 'x'.repeat(65) }, '1 to 64 bytes'],
    [{ source: 'skill:\nmine' }, 'no control characters'],
  ]) await assert.rejects(ros.move(LOOK, { name: 'look', ...bad }), (e) => e instanceof RangeError && e.message.includes(said), said);
});

test('a source is refused as the body would refuse it', async (t) => {
  const { ros } = await start(t);
  for (const bad of ['skill:nel\x85', 'skill:csi\x9b', 'skill:osc\x9d', 'skill:\x00', 'skill:\x7f']) {
    await assert.rejects(ros.move(LOOK, { name: 'look', source: bad }), (e) => e instanceof RangeError && /no control characters/.test(e.message));
  }
  await ros.move(LOOK, { name: 'look', source: 'skill:café ☕' });   // anything else that is text goes
});

test('a wait whose events overflowed is never played', async (t) => {
  const { ros } = await start(t, { flood: 101 });
  withTuning(t, { gestureEvents: 100 });
  await assert.rejects(ros.move(LOOK, { name: 'look' }), (e) => e instanceof ServiceError && /^not sure whether look played: the body's messages came faster than they were read/.test(e.why));
  moveTuning.gestureEvents = 1000;   // room for them all: the drop is read
  await assert.rejects(ros.move(LOOK, { name: 'look' }), { why: 'the body dropped look: held by a hand' });
});

test('a drop lost as the wait takes its next message is never played', async (t) => {
  const { fake, ros, body } = await start(t, { silent: true });
  withTuning(t, { gestureEvents: 1 });
  const waiting = ros.move(LOOK, { name: 'look', timeout: 3000 }).then(() => null, (error) => error);
  await until(() => body.asked.length > 0, 'the body was asked');
  fake.ros.publish('body/gesture', { name: 'look', state: 'began' });
  await sleep(100);   // its began taken
  // Its refusal, lost for room, then an over, both received in one step (numbered as the client numbers what it receives), before the wait reads.
  for (const event of [{ name: 'look', state: 'dropped', why: 'dropped: busy, conversation' }, OVER('look')]) {
    ros.received += 1;
    for (const tap of ros.taps) tap('body/gesture', event, ros.received);
  }
  const error = await waiting;
  assert.ok(error instanceof ServiceError && /^not sure whether look played: the body's messages came faster/.test(error.why), String(error));
});

test('a wait that names its source takes no other asker\'s word', async (t) => {
  const { fake, ros, body } = await start(t, { silent: true });
  const first = ros.move(LOOK, { timeout: 1500, source: 'skill:first' }).then((x) => x, (e) => e);
  const second = ros.move(LOOK, { timeout: 1500, source: 'skill:second' }).then((x) => x, (e) => e);
  await until(() => body.asked.length === 2, 'both asked');
  await sleep(100);   // both written
  const name = programMoveName();
  fake.ros.publish('body/gesture', { name, state: 'began', source: 'skill:first' });
  fake.ros.publish('body/gesture', { name, state: 'over', source: 'skill:first' });
  assert.deepEqual(await first, { name, state: 'over', source: 'skill:first' });
  assert.ok((await second) instanceof Timeout);
});

test('why a move dropped is asked within the move\'s own time', async (t) => {
  const { fake, ros } = await start(t, { drop: true, after: 10 });
  fake.ros.channels.get('expression/state').kept = null;   // there, keeping nothing: a read waits its whole time
  const started = Date.now();
  await assert.rejects(ros.move(LOOK, { name: 'look', timeout: 300 }), /the body dropped look: /);
  assert.ok(Date.now() - started < 600);
});

const REFUSED = "a move this body cannot play: frame 1 takes joint 2 300 counts, farther than 250, this lamp's yaw reach (--reach)";

test('a drop says the body\'s reason first and guesses nothing then', async (t) => {
  const { ros, body } = await start(t, { drop: true });
  for (const [fields, said] of [
    [{ reason: 'a hand holds it' }, 'a hand holds it'],
    [{ reason: 'paused' }, 'paused'],
    [{ reason: 'another gesture plays' }, 'another gesture plays'],
    [{ reason: 'ended by a hand' }, 'ended by a hand'],
    [{ source: 'skill:dance', why: 'dropped: busy, skill', by: 'skill:stretch-break', reason: 'busy, skill' }, 'busy, skill'],
    [{ why: `dropped: ${REFUSED}`, mark: '00000000000000aa', reason: REFUSED }, REFUSED],
  ]) {
    body.fields = fields;
    await assert.rejects(ros.move(LOOK, { name: 'look' }), { why: `the body dropped look: ${said}` });   // never the 64 names' guess
  }
  body.fields = { reason: 'asleep' };
  body.sleeps(true);
  await assert.rejects(ros.move(LOOK, { name: 'look' }), { why: 'the body dropped look: the lamp is asleep (night-sleep holds the body)' });
  body.sleeps(false);
  const names = 'move "look": 64 moves of other names were sent already, none of a new name until the body restarts';
  body.fields = { reason: `a move this body cannot play: ${names}` };
  await assert.rejects(ros.move(LOOK, { name: 'look' }), (e) => e.why.includes(`${names}: reuse a move's name, or restart the body`));
  body.fields = {};   // neither: only then the guess, said as one
  await assert.rejects(ros.move(LOOK, { name: 'look' }), (e) => e.why.includes('the body gave no reason; maybe this name is new to it'));
});

test('a frame past a joint\'s move reach is refused before it is sent', async (t) => {
  const { fake, ros, warnings } = await start(t, { limits: LIMITS_WITH_REACH });
  const yaw = '22.0° left to 22.0° right from standing';
  const zero = [0, 0, 0, 0, 0];
  for (const [frame, said] of [
    [[0, 0, 25, 0, 0], `frame 1 asks base_yaw for 25.0° right, farther than a move may take it on this lamp (${yaw})`],
    [[0, 0, -25, 0, 0], `frame 1 asks base_yaw for 25.0° left, farther than a move may take it on this lamp (${yaw})`],
    [[20, 0, -25, 0, 0], `frame 1 asks head_pitch for 20.0° up, farther than a move may take it on this lamp (17.6° down to 17.6° up from standing); frame 1 asks base_yaw for 25.0° left, farther than a move may take it on this lamp (${yaw})`],
  ]) {
    await assert.rejects(ros.move([zero, frame, zero], { stepMs: 750 }), (e) => e instanceof RangeError && e.message === `${said}: the body refuses such a move, so it wasn't sent`);
  }
  assert.deepEqual(mood(fake), []);
  // Within it, played; past a joint's least or most but within the reach, the body goes only as far as it reaches.
  assert.deepEqual(await ros.move([zero, [15, 0, 20, 0, 0], zero], { stepMs: 750, name: 'look' }), OVER('look'));
  assert.deepEqual(warnings, ['lampos ros: frame 1 asks head_pitch for 15.0° up, past its reach on this lamp (1.3° down to 13.2° up from standing): it goes only as far as it reaches']);
});

test('each way of a joint\'s move reach is its own', async (t) => {
  const { ros } = await start(t, { limits: LIMITS_APP_REACH });
  const zero = [0, 0, 0, 0, 0];
  await assert.rejects(ros.move([zero, [0, 0, 0, 40, 0], zero], { stepMs: 750 }), (e) => e.message.includes('frame 1 asks shoulder for +40.0°, farther than a move may take it on this lamp (-80.7° to +33.2° from standing)'));
  await assert.rejects(ros.move([zero, [40, 0, 0, 0, 0], zero], { stepMs: 750 }), (e) => e.message.includes('frame 1 asks head_pitch for 40.0° up, farther than a move may take it on this lamp (87.9° down to 35.2° up from standing)'));
  assert.deepEqual(await ros.move([zero, [0, 0, 0, -40, 0], zero], { stepMs: 750, wait: false }), { sent: true });   // 455 of the 918 back
});

test('a gesture is one of the body\'s and waited for', async (t) => {
  const { ros, body } = await start(t);
  assert.deepEqual([...GESTURES], ['nod', 'headshake', 'greeting', 'laugh', 'shy', 'stretching']);
  assert.deepEqual(await ros.gesture('nod'), OVER('nod'));
  assert.deepEqual(await ros.gesture('shy', { wait: false, priority: 'skill', source: 'skill:peek' }), { sent: true });
  assert.deepEqual(body.asked, [{ gesture: 'nod' }, { gesture: 'shy', source: 'skill:peek', priority: 'skill' }]);
  for (const [name, said] of [
    ['nodd', "the body's gestures are nod, headshake, greeting, laugh, shy and stretching, not 'nodd'; did you mean 'nod'?"],
    ['dance', "not 'dance'; a move of your own is ros.move()"],
    [null, 'not null; a move of your own is ros.move()'],
  ]) await assert.rejects(ros.gesture(name), (e) => e instanceof RangeError && e.message.includes(said), said);
  await assert.rejects(ros.gesture('nod', { priority: 'urgent' }), /a priority is one of/);
  body.drop = true; body.reason = 'a hand holds it';
  await assert.rejects(ros.gesture('nod'), { why: 'the body dropped nod: a hand holds it' });
  assert.equal(body.asked.length, 3, 'nothing sent for what was refused here');
});

test('a gesture is checked against the names the body says', async (t) => {
  const { ros, body } = await start(t, { limits: { ...LIMITS, gestures: ['nod', 'wiggle'] } });
  assert.deepEqual(await ros.gesture('wiggle'), OVER('wiggle'));
  await assert.rejects(ros.gesture('wigle'), (e) => e.message.includes("the body's gestures are nod and wiggle, not 'wigle'; did you mean 'wiggle'?"));
  await assert.rejects(ros.gesture('laugh'), (e) => e.message.includes("not 'laugh'; a move of your own is ros.move()"));   // one of the product's six, but not this body's
  assert.deepEqual(body.asked, [{ gesture: 'wiggle' }]);
});

test('a gesture is never sent past its one deadline', async (t) => {
  const { fake, ros, body } = await start(t);
  fake.ros.channels.get('body/limits').kept = null;   // there, and says nothing yet
  for (const wait of [true, false]) {
    const started = Date.now();
    await assert.rejects(ros.gesture('nod', { timeout: 50, wait }), (e) => e instanceof Timeout && e.message.includes("nod wasn't sent: its 0.05 s went on reading the body's gestures"));
    assert.ok(Date.now() - started < 400);
  }
  assert.deepEqual(body.asked, []);
  assert.deepEqual(mood(fake), []);
  assert.deepEqual(await ros.gesture('nod', { timeout: 3000 }), OVER('nod'));   // time enough: the six, and played
});

test('stance says a lamp asked to stand low, and a folded one', async (t) => {
  const { fake, ros } = await start(t);
  assert.deepEqual(await ros.stance(), []);
  fake.ros.addTopic('body/stand_asked', 'json', 'latest', { share: 70 });
  await until(() => ros.channelOf.has('body/stand_asked'), 'the topic was advertised');
  assert.deepEqual((await ros.stance()).map(([note]) => note), ['your lamp was asked to stand at 70% of its height: its moves play low, and it may drop some']);
  fake.ros.publish('body/joint_states', { name: ['shoulder'], position: [(2048 - 2048) * 0] });   // at its fold
  assert.ok((await ros.stance()).some(([note]) => note.startsWith('your lamp is folded')));
});
