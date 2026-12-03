// `lamp ls | echo | hz | pub | call | fast | slow | move`: the lamp's bus from a terminal, as the Python port's `lamp` command says them
// (lampOS/dev/python/src/lampos/ros/cli.py): the same lines, the same words, the same exit codes.
//
//   lamp ls [--topics | --services]          every topic (with its type) and service
//   lamp echo room/presence [--once]         each message as it comes (Ctrl-C ends it)
//   lamp hz body/joint_states                how often a topic says something
//   lamp pub my/hello '{"n": 1}'             put a message on the lamp's bus
//   lamp call voice/say '{"text": "Hi"}'     call a service, and print its answer
//   lamp fast "A warm one-line hello"        think fast: the voice's chat model, as the lamp
//   lamp slow "Check tomorrow's weather"     think slow: the lamp's agent, step by step
//   lamp move '[[0,0,0,0,0],[3,0,15,0,0],[0,0,0,0,0]]'
//
// Which lamp: --lamp host[:port] (a pairing's id, kept host or an address), or the LAMP environment variable. Plain lines by default;
// --json for scripts, failures too. Exit codes: 0 ok, 1 the call failed, 2 usage, 3 can't connect, 130 stopped by Ctrl-C before it finished
// (a stream, echo or hz, ends that way with 0).
import { parseArgs } from 'node:util';
import { setTimeout as sleep } from 'node:timers/promises';
import { LampError, Unreachable } from '../errors.js';
import { NotConnected, RosError, Timeout } from './errors.js';

export const ROS_COMMANDS = new Set(['ls', 'echo', 'hz', 'pub', 'call', 'fast', 'slow', 'move']);

export const OK = 0;
export const FAILED = 1;
export const USAGE = 2;
export const UNREACHABLE = 3;
export const INTERRUPTED = 130;

const ONCE_WITHIN = 5;        // seconds `lamp echo --once` waits for its message unless --timeout says otherwise
const OUT_WITHIN = 5000;      // ms `lamp pub` waits for its message to go out whole
const REFUSAL_WITHIN = 500;   // ms it then listens for the bridge to say it refused it
const SAY_WITHIN = 35;        // voice/say's wait, past the 30 s after which the voice gives up a line
const WHOLE_TEXT = 4000;      // `lamp call` prints a text whole up to this long; a longer one (an image's base64) is said by its length
const LINE = 100;             // a list that fits in a line this long prints on it; a longer one an item a line
const MOST_SAID = 200;        // the longest an agent's words (untrusted) are printed
const BACKOFF = [0.5, 1, 2, 4, 8, 10];   // seconds between tries to reach the lamp again once a stream's connection was lost, the last repeated
export const PRIORITIES = ['idle', 'skill', 'conversation', 'safety', 'person'];

class UsageError extends Error {}

const COMMON = '[-h] [--lamp LAMP] [--json]';
const USAGES = {
  ls: `lamp ls ${COMMON} [--topics | --services]`,
  echo: `lamp echo ${COMMON} [--once] [--timeout TIMEOUT] topic`,
  hz: `lamp hz ${COMMON} [--window WINDOW] [--seconds SECONDS] [--timeout TIMEOUT] topic`,
  pub: `lamp pub ${COMMON} [--latest] topic message`,
  call: `lamp call ${COMMON} [--timeout TIMEOUT] [--no-wait] service [request]`,
  fast: `lamp fast ${COMMON} [--system SYSTEM] [--no-persona] [--timeout TIMEOUT] prompt`,
  slow: `lamp slow ${COMMON} [--timeout TIMEOUT] task`,
  move: `lamp move ${COMMON} [--step-ms STEP_MS] [--name NAME] [--timeout TIMEOUT] [--no-wait] [--priority {${PRIORITIES.join(',')}}] [--source SOURCE] frames`,
};
const TEXTS = {
  ls: 'every topic, with its type, and every service',
  echo: 'each message on a topic as it comes; Ctrl-C ends it',
  hz: 'how many messages a second a topic says; Ctrl-C ends it',
  pub: "put one message on the lamp's bus; a listener that subscribes after it misses it, unless --latest",
  call: 'call a service and print its answer',
  fast: "think fast: a line from the voice's chat model, as the lamp, in about a second",
  slow: "think slow: a task for the lamp's agent, each step, then its answer",
  move: 'play a move: frames of degrees from standing, and say whether it played',
};
export const SPECS = {
  ls: { options: { topics: { type: 'boolean' }, services: { type: 'boolean' } }, positionals: [] },
  echo: { options: { once: { type: 'boolean' }, timeout: { type: 'string' } }, positionals: ['topic'] },
  hz: { options: { window: { type: 'string' }, seconds: { type: 'string' }, timeout: { type: 'string' } }, positionals: ['topic'] },
  pub: { options: { latest: { type: 'boolean' } }, positionals: ['topic', 'message'] },
  call: { options: { timeout: { type: 'string' }, 'no-wait': { type: 'boolean' } }, positionals: ['service', '[request]'] },
  fast: { options: { system: { type: 'string' }, 'no-persona': { type: 'boolean' }, timeout: { type: 'string' } }, positionals: ['prompt'] },
  slow: { options: { timeout: { type: 'string' } }, positionals: ['task'] },
  move: { options: { 'step-ms': { type: 'string' }, name: { type: 'string' }, timeout: { type: 'string' }, 'no-wait': { type: 'boolean' }, priority: { type: 'string' }, source: { type: 'string' } }, positionals: ['frames'] },
};

// ---------------------------------------------------------------- output text

// Python's json.dumps(value, ensure_ascii=False): ", " and ": " between.
export function dumps(value) {
  if (Array.isArray(value)) return `[${value.map(dumps).join(', ')}]`;
  if (value !== null && typeof value === 'object') return `{${Object.entries(value).map(([key, item]) => `${JSON.stringify(key)}: ${dumps(item)}`).join(', ')}}`;
  return JSON.stringify(value) ?? 'null';
}

const nonEmpty = (value) => (Array.isArray(value) ? value.length > 0 : value !== null && typeof value === 'object' && Object.keys(value).length > 0);
const isDict = (value) => value !== null && typeof value === 'object' && !Array.isArray(value);
const length = (text) => [...text].length;

// A list said an item a line: one with a dict or a list in it, or one too long for a line.
function listed(value) {
  return Array.isArray(value) && value.length > 0 && (value.some((item) => (isDict(item) || Array.isArray(item)) && nonEmpty(item)) || length(dumps(value)) > LINE);
}

function scalar(value, whole = false) {
  if (typeof value === 'string') return length(value) > (whole ? WHOLE_TEXT : 120) ? `<${length(value)} characters>` : (value || '""');
  const text = dumps(value);
  if (length(text) > 160 && !whole) return Array.isArray(value) ? `<${value.length} values>` : `${[...text].slice(0, 160).join('')}...`;
  return text;
}

function lines(value, indent, whole) {
  if (isDict(value) && nonEmpty(value)) {
    const out = [];
    for (const [key, item] of Object.entries(value)) {
      if ((isDict(item) && nonEmpty(item)) || (whole && listed(item))) {
        out.push(`${indent}${key}:`);
        out.push(...lines(item, `${indent}  `, whole));
      } else out.push(`${indent}${key}: ${scalar(item, whole)}`);
    }
    return out;
  }
  if (whole && listed(value)) {
    const out = [];
    for (const item of value) {
      const inner = lines(item, `${indent}  `, whole);
      out.push(`${indent}- ${inner[0].slice(indent.length + 2)}`);
      out.push(...inner.slice(1));
    }
    return out;
  }
  return [indent + scalar(value, whole)];
}

// A message as plain lines: `key: value`, nested keys indented. Cut short for a topic's messages (a camera frame is its length), unless
// `whole`, for a service's answer: then a list that won't fit a line is an item a line, and only a very long text (base64) is cut.
export const readable = (value, indent = '', { whole = false } = {}) => lines(value, indent, whole).join('\n');

// Untrusted text (an agent's progress, a tool's name) as a terminal may show it: every control or format character a space, spaces run
// together, and at most 200 characters.
export function printable(value) {
  const text = [...String(value)].map((each) => (/[\p{Cc}\p{Cf}\p{Cs}\p{Co}\p{Cn}\p{Zl}\p{Zp}]/u.test(each) || (/\p{Zs}/u.test(each) && each !== ' ') ? ' ' : each)).join('').split(/\s+/).filter(Boolean).join(' ');
  return length(text) <= MOST_SAID ? text : `${[...text].slice(0, MOST_SAID - 3).join('')}...`;
}

// The library's hints, as lamp's commands give them.
function inLampWords(text) {
  return text.replace('ros.topics() lists them', 'lamp ls --topics lists them').replace('ros.services() lists them', 'lamp ls --services lists them');
}

// ---------------------------------------------------------------- arguments

const seconds = (text, flag) => {
  const value = Number(text);
  if (text.trim() === '' || !Number.isFinite(value) || value <= 0) throw new UsageError(`argument ${flag}: '${text}' is not a number of seconds above 0`);
  return value;
};
const whole = (text, flag) => {
  if (!/^\s*[+-]?\d+\s*$/.test(text)) throw new UsageError(`argument ${flag}: invalid int value: '${text}'`);
  return Number(text);
};

// The command line of `name` (after it) as argparse would read it: the values, or a UsageError with argparse's words.
function parse(name, argv) {
  const spec = SPECS[name];
  let parsed;
  try {
    parsed = parseArgs({
      args: argv,
      allowPositionals: true,
      options: { help: { type: 'boolean', short: 'h' }, lamp: { type: 'string' }, json: { type: 'boolean' }, ...spec.options },
    });
  } catch (error) {
    const unknown = /Unknown option '([^']+)'/.exec(error.message);
    const missing = /Option '(--[a-z-]+)(?: <value>)?[^']*' argument missing/.exec(error.message);
    if (unknown) throw new UsageError(`unrecognized arguments: ${unknown[1]}`);
    if (missing) throw new UsageError(`argument ${missing[1]}: expected one argument`);
    throw new UsageError(error.message.split('. To specify')[0]);
  }
  const { values, positionals } = parsed;
  if (values.help) return { help: true, values, args: {} };
  const required = spec.positionals.filter((each) => !each.startsWith('['));
  if (positionals.length < required.length) throw new UsageError(`the following arguments are required: ${required.slice(positionals.length).join(', ')}`);
  if (positionals.length > spec.positionals.length) throw new UsageError(`unrecognized arguments: ${positionals.slice(spec.positionals.length).join(' ')}`);
  if (values.topics && values.services) throw new UsageError('argument --services: not allowed with argument --topics');
  const args = { json: Boolean(values.json), lamp: values.lamp ?? null };
  spec.positionals.forEach((each, index) => { args[each.replace(/[[\]]/g, '')] = positionals[index]; });
  for (const key of ['topics', 'services', 'once', 'latest', 'no-wait', 'no-persona']) if (key in spec.options) args[key] = Boolean(values[key]);
  for (const key of ['timeout', 'seconds']) if (key in spec.options) args[key] = values[key] === undefined ? null : seconds(values[key], `--${key}`);
  if ('window' in spec.options) args.window = values.window === undefined ? 100 : whole(values.window, '--window');
  if ('step-ms' in spec.options) args.stepMs = values['step-ms'] === undefined ? 600 : whole(values['step-ms'], '--step-ms');
  if (name === 'fast' && args.timeout === null) args.timeout = 30;
  if (name === 'slow' && args.timeout === null) args.timeout = 600;
  if (name === 'move' && args.timeout === null) args.timeout = 30;
  if ('name' in spec.options) args.name = values.name ?? 'move';
  if ('system' in spec.options) args.system = values.system ?? null;
  if ('source' in spec.options) args.source = values.source ?? null;
  if ('priority' in spec.options) {
    if (values.priority !== undefined && !PRIORITIES.includes(values.priority)) {
      throw new UsageError(`argument --priority: invalid choice: '${values.priority}' (choose from ${PRIORITIES.map((p) => `'${p}'`).join(', ')})`);
    }
    args.priority = values.priority ?? null;
  }
  if ('request' in args && args.request === undefined) args.request = '{}';
  return { help: false, values, args };
}

const finite = (value) => {
  if (typeof value === 'number') return Number.isFinite(value);
  if (Array.isArray(value)) return value.every(finite);
  if (isDict(value)) return Object.values(value).every(finite);
  return true;
};

function jsonArg(text, what) {
  let value;
  try {
    value = JSON.parse(text);
  } catch (error) {
    throw new UsageError(`${what} is not JSON (${error.message}); quote it, such as '{"n": 1}'`);
  }
  if (!finite(value)) throw new UsageError(`${what} must be JSON: use finite numbers or null instead of NaN or Infinity`);
  return value;
}

function sentence(text, what, example) {
  if (typeof text !== 'string' || !text.trim()) throw new UsageError(`${what} is a sentence, such as "${example}"`);
}

// ---------------------------------------------------------------- the command

// Runs `lamp <command> ...` (`argv` starts at the command). `io`: `out(line)` and `err(line)` (default stdout and stderr), `keyring` (default this
// computer's), `interrupt` (a promise that settles on Ctrl-C), `backoff` (seconds between tries to reach the lamp again). Resolves to the exit code.
export async function main(argv, io = {}) {
  const out = io.out ?? ((text) => process.stdout.write(`${text}\n`));
  const err = io.err ?? ((text) => process.stderr.write(`${text}\n`));
  const [name, ...rest] = argv;
  const json = rest.includes('--json');
  const ctl = { stopped: false, ros: null };
  const printJson = (value) => out(dumps(value));
  const note = (text) => err(`lamp: ${text}`);
  const fail = (code, text) => {
    if (json) printJson({ error: text, exit: code });
    err(`lamp: ${text}`);
    return code;
  };
  let args;
  try {
    const parsed = parse(name, rest);
    if (parsed.help) {
      out(`usage: ${USAGES[name]}\n\n${TEXTS[name]}`);
      return OK;
    }
    ({ args } = parsed);
  } catch (error) {
    if (!(error instanceof UsageError)) throw error;
    if (json) printJson({ error: error.message, exit: USAGE });
    err(`usage: ${USAGES[name]}`);
    err(`lamp ${name}: error: ${error.message}`);
    return USAGE;
  }
  const commands = { ls, echo, hz, pub, call, fast, slow, move };
  const context = { args, io, ctl, out, note, fail, printJson };
  const interrupted = io.interrupt ? io.interrupt.then(() => INTERRUPTED) : new Promise(() => {});
  let code;
  try {
    code = await Promise.race([commands[name](context), interrupted]);
    if (code === INTERRUPTED && !ctl.done) {
      ctl.stopped = true;
      ctl.ros?.close().catch(() => {});
      if (name === 'hz' || (name === 'echo' && !args.once)) return OK;
      if (name === 'echo') return fail(INTERRUPTED, 'interrupted before a message arrived; run the command again to wait');
      const next = name === 'slow' ? "check lamp echo tasks/status --once before submitting another task" : "check the lamp's state before trying again";
      return fail(INTERRUPTED, `interrupted before it finished: what was already sent may still be done on the lamp; ${next}`);
    }
    ctl.done = true;
    return code;
  } catch (error) {
    ctl.done = true;
    if (error instanceof UsageError || error instanceof RangeError || error instanceof TypeError) return fail(USAGE, error.message);
    if (error instanceof NotConnected || error instanceof Unreachable) return fail(UNREACHABLE, error.why);
    if (error instanceof LampError) return fail(FAILED, inLampWords(error instanceof RosError ? error.why : error.message));
    if (error?.code === 'EPIPE') return OK;
    throw error;
  }
}

// A paired lamp's bus: `--lamp` is its id, kept host or address (a kit habit); `LAMP` the same; else the only one paired.
async function open({ args, io, ctl }, timeoutMs = 5000) {
  const { connect } = await import('./index.js');
  const ros = await connect(args.lamp || undefined, { timeout: timeoutMs, ...(io.keyring ? { keyring: io.keyring } : {}) });
  ctl.ros = ros;
  if (ctl.stopped) await ros.close();
  return ros;
}

async function withLamp(context, fn, timeoutMs) {
  const ros = await open(context, timeoutMs);
  try { return await fn(ros); } finally { await ros.close().catch(() => {}); }
}

async function ls({ args, out, printJson, ...context }) {
  const { topics, services } = await withLamp({ args, ...context }, (ros) => ({ topics: args.services ? [] : ros.topics(), services: args.topics ? [] : ros.services() }));
  if (args.json) {
    printJson(args.topics ? topics : args.services ? services : { topics, services });
    return OK;
  }
  const both = !(args.topics || args.services);
  const indent = both ? '  ' : '';
  const width = Math.max(0, ...topics.map((each) => each.topic.length));
  if (!args.services) {
    if (both) out('topics:');
    for (const each of topics) out(`${indent}${each.topic.padEnd(width)}  ${each.type}`);
  }
  if (!args.topics) {
    if (both) out('services:');
    for (const each of services) out(`${indent}${each}`);
  }
  return OK;
}

// Runs `run` (a stream) on a connection to the lamp, and on a new one each time the last is lost, as when its bridge restarts: the lamp is
// tried again after 0.5 s, then longer, to 10 s, saying so, and "reconnected" once it answers. Never past the command's own bounds: `until`
// (a time, ms) and `idle` (its --timeout, seconds, from the loss); past them it fails as the loss did (exit 3). The first connection failing
// fails it at once, as a one-shot command does.
async function streaming(context, run, { until = null, idle = null } = {}) {
  const { ctl, note, io } = context;
  const backoff = io.backoff ?? BACKOFF;
  let ros = await open(context);
  for (;;) {
    let lost;
    try {
      try { return await run(ros); } finally { await ros.close().catch(() => {}); }
    } catch (error) {
      if (!(error instanceof NotConnected) || ctl.stopped) throw error;
      lost = error;
      note(`${error.why}; reconnecting`);
    }
    const by = [until, idle === null ? null : Date.now() + idle * 1000].filter((each) => each !== null);
    const limit = by.length ? Math.min(...by) : null;
    ros = null;
    for (let tries = 0; ros === null; tries += 1) {
      let wait = (backoff[Math.min(tries, backoff.length - 1)]) * 1000;
      if (limit !== null) wait = Math.min(wait, limit - Date.now());
      if (limit !== null && wait <= 0) throw lost;
      await sleep(wait);
      if (ctl.stopped) throw lost;
      const left = limit === null ? null : limit - Date.now();
      if (left !== null && left <= 0) throw lost;
      try { ros = await open(context, left === null ? 5000 : Math.min(5000, left)); } catch (error) { if (!(error instanceof NotConnected || error instanceof Unreachable)) throw error; }
    }
    note(`reconnected to ${ros.lamp?.host ?? 'the lamp'}`);
  }
}

async function echo(context) {
  const { args, out, printJson } = context;
  // --once never waits for ever: a topic that keeps no value, or a bridge that doesn't send it, may say nothing for a long time.
  const timeout = args.timeout ?? (args.once ? ONCE_WITHIN : null);
  // --once is one wait for one message, through a reconnect too; without it, --timeout is each message's, and a reconnect's.
  const until = args.once && timeout !== null ? Date.now() + timeout * 1000 : null;
  let runs = 0;
  const each = async (ros) => {
    const wait = timeout === null ? null : (until === null || runs === 0 ? timeout : Math.max(0.01, (until - Date.now()) / 1000));
    runs += 1;
    for await (const message of await ros.listen(args.topic, { timeout: wait === null ? null : wait * 1000 })) {
      if (args.json) printJson(message);
      else { out(readable(message)); out('---'); }
      if (args.once) break;
    }
    return OK;
  };
  return streaming(context, each, { until, idle: args.once ? null : timeout });
}

async function hz(context) {
  const { args, out, printJson } = context;
  if (args.window < 2) throw new UsageError('--window is at least 2 messages');
  const times = [];
  const started = Date.now();
  const end = args.seconds === null ? null : started + args.seconds * 1000;
  const each = async (ros) => {
    // The topic may come later (lamp hz first, then the program that says it): --timeout, never past --seconds.
    const left = end === null ? null : Math.max(10, end - Date.now());
    const within = [args.timeout === null ? null : args.timeout * 1000, left].filter((one) => one !== null);
    await ros.appear(args.topic, within.length ? Date.now() + Math.min(...within) : Infinity);
    let kept = ros.kindOf(args.topic) === 'latest';
    const messages = await ros.listen(args.topic, { timeout: 200, queueSize: 10_000 });
    try {
      let report = Date.now() + 1000;
      if (end !== null) report = Math.min(report, end);   // a bounded run says its rate by its end at the latest, however late it began to listen
      let fresh = 0;
      while (end === null || Date.now() < end) {
        try {
          const item = await messages.next();
          if (item.done) break;
          if (kept) kept = false;   // the value the topic kept, sent first on subscribing: not a new one
          else { times.push(Date.now()); if (times.length > args.window) times.shift(); fresh += 1; }
        } catch (error) {
          if (!(error instanceof Timeout)) throw error;
        }
        if (Date.now() >= report) {
          report += 1000;
          const rate = times.length > 1 && times.at(-1) > times[0] ? ((times.length - 1) / (times.at(-1) - times[0])) * 1000 : null;
          if (fresh && rate === null) continue;   // one message so far: a rate takes two
          fresh = 0;
          if (args.json) printJson({ topic: args.topic, rate_hz: rate === null ? null : Math.round(rate * 1000) / 1000, window: times.length });
          else if (rate === null) out('no new messages');
          else out(`average rate: ${rate.toFixed(2)} a second (window: ${times.length})`);
        }
      }
    } finally { messages.close(); }
    return OK;
  };
  return streaming(context, each, { until: end });
}

async function pub(context) {
  const { args, out, printJson, note, fail } = context;
  // The protocol never confirms a message: it is "sent" once it has gone out whole. A connection that fails first fails the command; so does a
  // refusal the bridge says in a status within a moment: any warning or error, as this connection does nothing else (the door's refusals of a
  // rate, a count or a size name no topic: sim-2's run of sync9 saw "sent" after one).
  const message = jsonArg(args.message, 'the message');
  const { topicProblem } = await import('./client.js');
  const why = topicProblem(args.topic);
  if (why !== null) throw new UsageError(why);
  const refused = await withLamp(context, async (ros) => {
    const made = !ros.channelOf.has(args.topic);   // a topic this message makes
    const sentAt = Date.now();
    ros.publish(args.topic, message, { latest: args.latest });
    await ros.flush({ timeout: OUT_WITHIN });
    const deadline = Date.now() + REFUSAL_WITHIN;
    let said = [];
    while (Date.now() < deadline && !said.length) {
      said = ros.statuses(sentAt).filter((each) => each.level >= 1).map((each) => each.text);
      await sleep(20);
    }
    if (made && !args.latest && !said.length) context.made = true;
    return said;
  });
  if (refused.length) return fail(FAILED, `the bridge refused it: ${refused[0]}`);
  if (args.json) printJson({ sent: args.topic }); else out(`sent on ${args.topic}`);
  if (context.made) {   // a listener that came a moment later missed it
    note(`${args.topic} is new: nobody listened to it yet, and one who does later won't get this message; --latest keeps it for them`);
  }
  return OK;
}

// What voice/say's answer says when it isn't the words said ({"outcome": "spoken"}): dropped, refused, muted or expired, with its why; null
// when they were.
function unsaid(answer) {
  const outcome = isDict(answer) ? answer.outcome : undefined;
  if (outcome === 'spoken') return null;
  const why = isDict(answer) ? answer.why : undefined;
  return `the lamp didn't say it: ${outcome || 'no outcome'}${why ? ` (${why})` : ''}`;
}

// The gesture's or the move's name in a body/mood request; null for a mood.
function bodyName(request) {
  const { gesture, move } = request;
  if (typeof gesture === 'string' && gesture) return gesture;
  if (isDict(move) && typeof move.name === 'string' && move.name) return move.name;
  return null;
}

const printAnswer = ({ args, out, printJson }, answer) => (args.json ? printJson(answer) : out(readable(answer, '', { whole: true })));

// Asks the body (body/mood) for a gesture or a move named `name`, and waits for its word on body/gesture: the over event; a ServiceError when
// it was dropped, saying why; a Timeout when none came. `onSent(answer)` once the body has it.
async function played(ros, request, name, timeoutMs, onSent) {
  const { ServiceError } = await import('./errors.js');
  if (typeof ros.played === 'function') return ros.played(request, name, { timeout: timeoutMs, onSent });
  let events;
  try { events = await ros.listen('body/gesture', { timeout: 2000, queueSize: 1000 }); } catch {
    throw new ServiceError(`this lamp says nothing of its gestures (no body/gesture), so whether ${name} played can't be known: send it without waiting`);
  }
  try {
    const answer = await ros.call('body/mood', request, { timeout: timeoutMs });
    if (!(isDict(answer) && answer.sent === true)) throw new ServiceError(`the body didn't take ${name}: ${dumps(answer)}`);
    onSent?.(answer);
    const by = Date.now() + timeoutMs;
    for (;;) {
      const left = by - Date.now();
      if (left <= 0) throw new Timeout(`the body said nothing of ${name} within ${timeoutMs / 1000} s: it may not have played`);
      let item;
      try { item = await events.inbox.take(left); } catch (error) { if (error instanceof Timeout) continue; throw error; }
      if (item === null) throw new NotConnected('the connection to the lamp ended');
      const event = item.value;
      if (!isDict(event) || event.name !== name) continue;
      if (event.state === 'dropped') throw new ServiceError(`the body dropped ${name}: ${[event.reason, event.why].find((each) => typeof each === 'string' && each.trim())?.trim() ?? 'the body gave no reason'}`);
      if (event.state === 'over') return event;
    }
  } finally { events.close(); }
}

async function call(context) {
  const { args, out, printJson, fail } = context;
  const request = jsonArg(args.request, 'the request');
  if (!isDict(request)) throw new UsageError('the request is a JSON object, such as \'{"text": "Hello"}\'');
  const name = args.service === 'body/mood' && !args['no-wait'] ? bodyName(request) : null;
  const timeout = (args.timeout ?? (args.service === 'voice/say' ? SAY_WITHIN : 30)) * 1000;
  const result = await withLamp(context, async (ros) => {
    if (name === null) {
      const answer = await ros.call(args.service, request, { timeout });
      printAnswer(context, answer);
      return { answer };
    }
    // A gesture or a move: the answer says only that the body has it, which is printed at once; its word on body/gesture, whether it
    // played, may come seconds later.
    return { event: await played(ros, request, name, timeout, (answer) => printAnswer(context, answer)) };
  });
  if (name !== null) {
    if (args.json) printJson(result.event); else out(`played ${name}`);
    return OK;
  }
  const said = args.service === 'voice/say' ? unsaid(result.answer) : null;
  return said === null ? OK : fail(FAILED, said);   // the lamp answered, and didn't say it: not done
}

async function fast(context) {
  const { args, out, printJson } = context;
  sentence(args.prompt, 'a prompt', 'A warm one-line hello');   // before connecting
  const text = await withLamp(context, (ros) => ros.thinkFast(args.prompt, { system: args.system ?? undefined, persona: !args['no-persona'], timeout: args.timeout * 1000 }));
  if (args.json) printJson({ text }); else out(text);
  return OK;
}

async function slow(context) {
  const { args, out, printJson } = context;
  sentence(args.task, 'a task', "Check tomorrow's weather");   // before connecting
  const onStep = (each) => {
    if (args.json) printJson({ step: each });
    else if (each?.kind === 'progress' && typeof each.about === 'string') out(`step ${printable(each.n)}: ${printable(each.about)}`);
    else out(`step ${printable(each?.n)}: ${`${printable(each?.kind)} ${printable(each?.tool || '')}`.trimEnd()}`);
  };
  const said = [];
  const onState = (each, took) => {   // as it changes, and every 10 s it stays
    if (args.json) printJson({ state: each, seconds: Math.round(took * 10) / 10 });
    else out(said.length && said.at(-1) === each ? `${each}, ${Math.round(took)} s` : each);
    said.push(each);
  };
  const answer = await withLamp(context, (ros) => ros.thinkSlow(args.task, { onStep, timeout: args.timeout * 1000, onState }));
  if (args.json) printJson({ answer }); else out(answer ?? '(finished, with no answer)');
  return OK;
}

async function move(context) {
  const { args, out, printJson, note } = context;
  const frames = jsonArg(args.frames, 'the frames');
  const event = await withLamp(context, async (ros) => {
    // A frame past what a move may take a joint, where the lamp says, is refused (exit 2) and nothing sent; one past a joint's least or most goes
    // only as far as it reaches.
    const notes = typeof ros.reachNotes === 'function' ? await ros.reachNotes(frames) : [];
    for (const each of notes) note(each);
    const options = { stepMs: args.stepMs, name: args.name, timeout: args.timeout * 1000, wait: !args['no-wait'], priority: args.priority ?? undefined, source: args.source ?? undefined };
    return { answer: await ros.move(frames, options), notes };
  });
  if (args['no-wait']) { printAnswer(context, event.answer); return OK; }
  if (args.json) printJson(event.answer);
  else out(`played ${args.name}${event.notes.length ? ', each joint as far as it reaches' : ''}`);
  return OK;
}
