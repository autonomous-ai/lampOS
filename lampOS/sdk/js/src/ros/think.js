// The bus layer's voice and thinking calls, ported from the kit's Python client (lamp/client.py): say, thinkFast, thinkSlow.
// They are methods of `Ros` (index.js assigns `thinkMethods` onto its prototype), so `this` is the connection. Timeouts are in
// milliseconds; Python's keyword arguments are an options object in camelCase (on_step -> onStep, on_state -> onState).
import { ServiceError, Timeout, UnknownTopic } from './errors.js';

// Tunable like Python's module constants (its tests monkeypatch them); milliseconds.
export const thinkTuning = {
  sayAgainAfter: 2000,    // a say refused only for "not rendered" is tried again after about this
  rescanWait: 2500,       // how long think/slow/events is waited for, at most, never past the caller's deadline
  progressEvery: 10_000,  // onState says "still at it" this often
};
export const SAY_WITHIN = 35_000;           // a try's own timeout: past the bridge's 30 s expiry of a line
export const THINK_SLOW_EVENTS = 'think/slow/events';
export const PROGRESS_STATES = Object.freeze(['queued', 'starting', 'working']);

// think_slow's answer: the agent's own words (untrusted text). A String subclass, so `${answer}`, `answer == 'x'`, JSON.stringify and
// string methods work as with the Python str subclass; note `answer === 'x'` is false for any String object (use String(answer)).
// It also says which task it was: `taskId` and `store` (lamp-tasks numbers tasks per store).
export class SlowAnswer extends String {
  constructor(text, { taskId, store }) {
    super(text);
    this.taskId = taskId;
    this.store = store;
  }
}

// think_slow(wait: false)'s task: handed to the lamp's agent, and followed as it goes. `status()` is its state now (queued, starting,
// working, then finished, failed, stopped, needs_input or unknown); `answer({ timeout })` (ms) is a Promise of what thinkSlow would
// give (its SlowAnswer, or null), or rejects with what it would. There is no cancel: once the agent has a task it cannot be stopped
// from here.
export class SlowTask {
  constructor(taskId, store) {
    this.taskId = taskId;
    this.store = store;
    this.state = 'queued';    // handed over: at least queued
    this.ended = false;
    this.finished = new Promise((resolve, reject) => { this.settle = { resolve, reject }; });
    this.finished.catch(() => {});
  }

  status() { return this.state; }

  // Whether it has ended, or can no longer be followed.
  get done() { return this.ended; }

  async answer({ timeout = null } = {}) {
    if (timeout === null) return this.finished;
    let timer;
    const limit = new Promise((_, reject) => { timer = setTimeout(() => reject(new Timeout(`task ${this.taskId} hasn't ended within ${timeout / 1000} s; it goes on on the lamp`)), timeout); });
    try { return await Promise.race([this.finished, limit]); } finally { clearTimeout(timer); }
  }

  end(answer, error) {
    this.ended = true;
    if (error) this.settle.reject(error); else this.settle.resolve(answer);
  }

  toString() { return `<lamp.SlowTask ${this.taskId} ${this.state}>`; }
}

function checkSentence(text, what, example) {
  if (typeof text !== 'string' || !text.trim()) throw new RangeError(`${what} is a sentence, such as "${example}"`);
}

const seconds = (ms) => ms / 1000;
const left = (deadline, cap = null) => {
  const rest = deadline === null ? null : deadline - Date.now();
  if (cap !== null) return rest === null ? cap : Math.min(rest, cap);
  return rest;
};
const text = (value) => (typeof value === 'string' && value.trim() ? value.trim() : null);

// Whether a say was refused only because its speech was not made in time: the one refusal worth trying again.
function notRendered(answer) {
  if (answer === null || typeof answer !== 'object' || Array.isArray(answer)) return false;
  const outcome = String(answer.outcome || '');
  const why = String(answer.why || answer.reason || '');
  const said = why ? `${outcome}: ${why}` : outcome;
  return said.startsWith('refused') && said.includes('not rendered');
}

// Whether a think slow event ends its task, and its answer (or null). Throws ServiceError for a task failed, stopped, stopped to ask
// for more, or lost track of. { done: false } while it goes on (queued, starting, working, and unknown with no error).
function thinkSlowEnd(event, taskId) {
  const { state } = event;
  const why = event.error;
  const said = typeof why === 'string' && why ? `: ${why}` : '';
  if (state === 'finished') return { done: true, answer: text(event.answer) };
  if (state === 'failed' || state === 'stopped') throw new ServiceError(`the lamp's agent ${state} on task ${taskId}${said}`);
  if (state === 'needs_input') throw new ServiceError(`the lamp's agent stopped on task ${taskId} to ask for more, which think slow can't answer yet`);
  if (state === 'unknown' && said) throw new ServiceError(`think slow lost track of task ${taskId}${said}; it may still run on the lamp, so don't hand it over again`);
  return { done: false, answer: null };
}

// Follows the task `handle` names on think/slow/events until its end: its answer, or what thinkSlow throws. Keeps its state on `handle`.
async function followSlow(ros, listener, handle, deadline, timeout, onStep, onState) {
  const { taskId, store } = handle;
  const inbox = listener.inbox;
  const handed = Date.now();
  let saidAt = handed;
  let stateSaid = null;
  for (;;) {
    if (listener.dropped) {    // its end may have been among them: never wait for it on
      throw new ServiceError(
        `lost track of task ${taskId}: ${listener.dropped} of think slow's events were lost before they could be read (a slow onStep, or a busy lamp), `
        + 'so how it ended can\'t be known here; it may have finished on the lamp: don\'t hand it over again',
      );
    }
    const rest = left(deadline);
    if (rest !== null && rest <= 0) throw new Timeout(`the lamp's agent did not finish task ${taskId} within ${seconds(timeout)} s; it goes on on the lamp`);
    let wait = rest;
    if (onState && stateSaid !== null) {    // its next "still at it"
      const tick = Math.max(0, saidAt + thinkTuning.progressEvery - Date.now());
      wait = wait === null ? tick : Math.min(wait, tick);
    }
    let item;
    try {
      item = await inbox.take(wait);
    } catch (error) {
      if (error instanceof Timeout) {
        if (onState && stateSaid !== null && Date.now() - saidAt >= thinkTuning.progressEvery) {
          saidAt = Date.now();
          await onState(stateSaid, seconds(saidAt - handed));
        }
        continue;
      }
      throw error;
    }
    if (item === null) throw ros.gone ?? new ServiceError('the connection ended');
    const event = item.value;
    if (event === null || typeof event !== 'object' || Array.isArray(event) || String(event.task_id) !== taskId || event.store !== store) continue;    // another task's, or another store's task of the same number
    const { state } = event;
    if (typeof state === 'string') handle.state = state;
    const end = thinkSlowEnd(event, taskId);
    if (end.done) return end.answer === null ? null : new SlowAnswer(end.answer, { taskId, store });
    if (onState && PROGRESS_STATES.includes(state) && state !== stateSaid) {
      stateSaid = String(state);
      saidAt = Date.now();
      await onState(stateSaid, seconds(saidAt - handed));
    }
    const { step } = event;
    if (onStep && state === 'working' && step !== null && typeof step === 'object' && !Array.isArray(step)) await onStep(step);
  }
}

export const thinkMethods = {
  // Says `text` aloud, word for word (voice/say, exact), and gives its outcome: { outcome: 'spoken' }, or 'dropped', 'refused' or
  // 'muted', with `why`. A refusal because the speech was not made in time ("not rendered", a slow night) is tried again after about
  // 2 s, `retries` times; any other refusal never is, nor a say that was dropped. Each try has its own `timeout` (ms, default 35 s).
  async say(text, { retries = 1, timeout = SAY_WITHIN } = {}) {
    checkSentence(text, 'a text to say', 'Hello from my laptop!');
    if (!Number.isInteger(retries) || retries < 0) throw new RangeError(`retries is a whole number, 0 or more, not ${JSON.stringify(retries)}`);
    let answer = await this.call('voice/say', { text, exact: true }, { timeout });
    for (let i = 0; i < retries; i += 1) {
      if (!notRendered(answer)) break;
      await new Promise((resolve) => setTimeout(resolve, thinkTuning.sayAgainAfter));
      answer = await this.call('voice/say', { text, exact: true }, { timeout });
    }
    return answer;
  },

  // Think fast: the voice's own chat model answers `prompt` in about a second (think/fast). It answers as the lamp: the lamp's own
  // character first, then `system` (your own instructions), then the prompt. `persona: false` makes it a plain model call, for JSON
  // or labels: only `system` and the prompt.
  async thinkFast(prompt, { system = null, persona = true, timeout = 30_000 } = {}) {
    checkSentence(prompt, 'a prompt', 'A warm one-line hello');
    if (typeof persona !== 'boolean') throw new TypeError(`persona is true (answer as the lamp) or false (a plain model call), not ${JSON.stringify(persona)}`);
    const request = { prompt };
    if (system !== null && system !== undefined) request.system = system;
    if (!persona) request.persona = false;    // said only when turned off: a bridge from before it answers as it did
    const answer = await this.call('think/fast', request, { timeout });
    const said = answer !== null && typeof answer === 'object' ? answer.text : null;
    if (typeof said !== 'string') {
      const why = answer !== null && typeof answer === 'object' ? answer.error : null;
      throw new ServiceError(why ? `think/fast: ${why}` : `think/fast answered no text: ${JSON.stringify(answer)}`);
    }
    return said;
  },

  // Think slow: hands `task` to the lamp's agent (think/slow) and waits for its answer, following think/slow/events (listened to
  // before the task is handed over) by both task_id and store. `onStep(step)` gets observed progress lines and tasks/step messages;
  // `onState(state, seconds)` is called as the state changes (queued, starting, working) and every 10 s it stays one. Gives the
  // answer, a SlowAnswer (a String with `taskId` and `store`), or null when it finished without any. Rejects with ServiceError when
  // the task failed, was stopped, stopped to ask for more, or was lost track of (it may still run on the lamp: do not hand it over
  // again), and Timeout after `timeout` ms (default 10 min), while the task goes on on the lamp.
  // `wait: false` resolves once the agent has the task, with a SlowTask followed in the background: `status()` is its state now,
  // `answer({ timeout })` a Promise of its end. It has no cancel.
  async thinkSlow(task, { onStep = null, timeout = 600_000, onState = null, wait = true } = {}) {
    checkSentence(task, 'a task', "Check tomorrow's weather");
    const deadline = timeout === null ? null : Date.now() + timeout;
    // Listen before the task is handed over: the events are a stream the bridge keeps nothing of, and a task can be queued, or done,
    // the moment it is taken. The bridge makes the channel at its start: a rescan's wait at most, never past the caller's deadline.
    const appearIn = Math.max(0, Math.min(thinkTuning.rescanWait, left(deadline, thinkTuning.rescanWait)));
    let listener;
    try {
      listener = await this.listen(THINK_SLOW_EVENTS, { queueSize: 1000, timeout: appearIn });
    } catch (error) {
      if (!(error instanceof UnknownTopic)) throw error;
      if (left(deadline) !== null && left(deadline) <= 0) {    // the caller's time ran out first
        throw new Timeout(`${THINK_SLOW_EVENTS} wasn't there within ${seconds(timeout)} s; nothing was handed over`);
      }
      throw new ServiceError(`this lamp's bridge has no ${THINK_SLOW_EVENTS}, so think slow can't be followed on it`);
    }
    let following = false;
    try {
      const started = await this.call('think/slow', { task }, { timeout: Math.max(0, left(deadline, 30_000)) });
      const isObject = started !== null && typeof started === 'object';
      const taskId = isObject ? started.task_id : null;
      const store = isObject ? started.store : null;
      if (taskId === null || taskId === undefined || store === null || store === undefined) {
        const why = isObject ? started.error : null;
        throw new ServiceError(why ? `think/slow: ${why}` : `think/slow started no task: ${JSON.stringify(started)}`);
      }
      // Both, from start to finish: lamp-tasks numbers tasks per store, and a store made again counts from 1 again, so a number
      // alone may name another store's task.
      const handle = new SlowTask(String(taskId), String(store));
      if (wait) return await followSlow(this, listener, handle, deadline, timeout, onStep, onState);
      followSlow(this, listener, handle, deadline, timeout, onStep, onState)
        .then((answer) => handle.end(answer, null), (error) => handle.end(null, error))
        .finally(() => listener.close());
      following = true;
      return handle;
    } finally {
      if (!following) listener.close();
    }
  },
};
