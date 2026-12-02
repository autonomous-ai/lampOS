// The lamp's tools: the one thing the agent in a chat can call. They are offered by the Model
// Context Protocol over plain HTTP, one JSON-RPC request a POST and one JSON answer, which is all Claude Code needs
// to list and call tools. Every request carries the token the backend made for one chat (chats.ts), so a call can
// only ever act for that chat. The tools themselves are below: try_move, keep_move, look_at.

import { JOINTS, LIMITS, MAX_COG_MM, TODAY } from '../src/lamp/body.ts';
import { EFFECTS, RESTING } from '../src/lamp/led.ts';
import { BOUNDS, CLIPS, EASES, LONGEST, SOUNDS, clipSeconds, fitted, lampMove, made, reads, recorded, type Draft } from '../src/lamp/motion.ts';
import { FITS, MARKS, lampsOwn, shortName, wordOf, type Mark } from '../src/lamp/moves.ts';
import { send, tried, type Chat } from './chats.ts';
import { keepFile } from './lamp.ts';
import { clipLines } from './prompt.ts';

export const VERSIONS = ['2025-11-25', '2025-06-18', '2025-03-26', '2024-11-05'];
export const LARGEST = 1_000_000;      // bytes of one request: a move's draft, the largest thing a tool is given, is a few thousand
export const SERVER = 'lamp';          // the tools' server as Claude Code names it: a tool is mcp__lamp__<name>
type Result = { content: { type: 'text'; text: string }[]; isError?: boolean };
const says = (text: string, isError = false): Result => ({ content: [{ type: 'text', text }], ...(isError ? { isError: true } : {}) });
// (a number's least and most are what the code holds it to: src/lamp/motion.ts `sound`, BOUNDS. The schema tells whoever
// writes a draft; the code is what counts, since nothing makes a caller keep to a schema)
const number = (about: string, least?: number, most?: number) => ({ type: 'number', description: about, ...(least === undefined ? {} : { minimum: least }), ...(most === undefined ? {} : { maximum: most }) });

const TITLE_MOST = 90;                 // letters of a move's one line
const WORDS_MOST = 400;                // letters of a label or a title read at all: what is longer is no name

const TRY_MOVE = {
  name: 'try_move',
  description: 'Try a move. It is checked the way the lamp itself checks one (how far each joint reaches, how fast it may go, how far the body may lean, how long a move is) and, if it passes, '
    + 'plays on the person\'s screen at once. The answer says what the move is, joint by joint, and what was changed to make it playable. A move that is refused does '
    + 'not play: the answer says why, and you fix it and call again.',
  inputSchema: {
    type: 'object',
    properties: {
      parts: {
        type: 'array', minItems: 1, maxItems: BOUNDS.parts,
        description: 'What the lamp does, in order, starting from standing. Each part is exactly one of: a clip (one of the lamp\'s own gestures, whole or bent), keys (poses to pass through) or a hold (stillness).',
        items: {
          type: 'object',
          properties: {
            clip: { type: 'string', enum: Object.keys(CLIPS), description: 'One of the lamp\'s own clips, by name.' },
            from: number('Clip only: where the piece begins, in the clip\'s own seconds. Default 0.', 0, LONGEST),
            to: number('Clip only: where the piece ends, in the clip\'s own seconds. Default its end.', 0, LONGEST),
            speed: number('Clip only: 1 as it is, 0.5 half as fast, 2 twice as fast (0.25 to 3).', BOUNDS.speed[0], BOUNDS.speed[1]),
            size: number('Clip only: 1 as it is, 2 twice as big, measured from the pose the piece starts in (0 to 4).', BOUNDS.size[0], BOUNDS.size[1]),
            mirror: { type: 'boolean', description: 'Clip only: the other way round, left for right (the base\'s turn and the head\'s).' },
            repeat: { type: 'integer', minimum: 1, maximum: BOUNDS.repeat, description: 'Clip only: how many times over.' },
            keys: {
              type: 'array', minItems: 1, maxItems: BOUNDS.keys,
              description: 'Poses to pass through. A key names only the joints it moves; each goes from where it is to the key\'s angle between the key before and this key\'s time.',
              items: {
                type: 'object',
                properties: {
                  at: number('Seconds from the start of this part, never before the key before it.', 0, LONGEST),
                  ...Object.fromEntries(JOINTS.map((joint) => [joint, number(`Degrees from standing, ${LIMITS[joint][0]} to ${LIMITS[joint][1]}.`, -BOUNDS.degrees, BOUNDS.degrees)])),
                  ease: { type: 'string', enum: [...EASES], description: 'How it gets there. Default smooth.' },
                },
                required: ['at'], additionalProperties: false,
              },
            },
            hold: { ...number('Seconds to stay still.', undefined, LONGEST), exclusiveMinimum: 0 },
          },
          additionalProperties: false,
        },
      },
      light: {
        type: 'array', maxItems: BOUNDS.lights,
        description: 'What the ring of light does, from a time on. Left out: the resting warm white.',
        items: {
          type: 'object',
          properties: {
            at: number('Seconds into the move. Default 0.', 0, LONGEST),
            color: { type: 'string', pattern: '^#[0-9a-fA-F]{6}$', description: 'A hex colour, such as "#ffb347".' },
            effect: { type: 'string', enum: [...EFFECTS], description: 'Default solid.' },
            speed: number('How fast the effect goes: a breath takes 3 / speed seconds. Default 1 (0.05 to 3).', 0.05, 3),
          },
          required: ['color'], additionalProperties: false,
        },
      },
      sounds: {
        type: 'array', maxItems: BOUNDS.sounds,
        description: 'Small noises, each at a time.',
        items: {
          type: 'object',
          properties: { at: number('Seconds into the move.', 0, LONGEST), sound: { type: 'string', enum: [...SOUNDS] } },
          required: ['at', 'sound'], additionalProperties: false,
        },
      },
    },
    required: ['parts'], additionalProperties: false,
  },
};
const KEEP_MOVE = {
  name: 'keep_move',
  description: 'Keep a try as a move of the person\'s: it goes among their moves, under this name. Call it as soon as they are pleased with a try. Calling it again for the same try renames it.',
  inputSchema: {
    type: 'object',
    properties: {
      label: { type: 'string', maxLength: 40, description: `Its name in their row: one or two words, ${FITS} letters at most with the space. "Sneaky peek", "Proud", "Big yes".` },
      title: { type: 'string', maxLength: TITLE_MOST, description: 'One plain line of what it is: "Creeps round to the left, then pops up tall".' },
      mark: { type: 'string', enum: [...MARKS], description: 'The drawing on its slot: the nearest to what it is.' },
      try: { type: 'integer', minimum: 1, description: 'Which try to keep. Left out: the latest.' },
    },
    required: ['label', 'title', 'mark'], additionalProperties: false,
  },
};
const LOOK_AT = {
  name: 'look_at',
  description: 'Look at one of the lamp\'s own clips: how long it is, what it does joint by joint, and every turning point as angle@second. With from and to, a piece of it. '
    + 'Use it when a piece must be cut exactly; the list you were given is enough for most moves.',
  inputSchema: {
    type: 'object',
    properties: {
      clip: { type: 'string', enum: Object.keys(CLIPS) },
      from: number('Seconds into the clip where the piece begins.', 0, LONGEST),
      to: number('Seconds into the clip where the piece ends.', 0, LONGEST),
    },
    required: ['clip'], additionalProperties: false,
  },
};
export const TOOLS = [TRY_MOVE, KEEP_MOVE, LOOK_AT];
/** The tools as Claude Code names them, to be allowed by name (agent.ts). */
export const TOOL_NAMES = TOOLS.map((tool) => `mcp__${SERVER}__${tool.name}`);

const round = (value: number) => Math.round(value * 10) / 10;

function tryMove(chat: Chat, given: Record<string, unknown>): Result {
  // (a list longer than a move can be is not gone through: `made` says so from its length alone)
  if (!Array.isArray(given.parts) || (given.parts.length <= BOUNDS.parts && given.parts.some((part) => !part || typeof part !== 'object' || Array.isArray(part)))) {
    send(chat, { type: 'refused', problems: ['The move had no parts to play.'] });
    return says('Not played. parts is a list of parts, each an object with a clip, keys or a hold.', true);
  }
  const { motion, report } = made(given as unknown as Draft);
  if (!motion || !report.ok) {
    send(chat, { type: 'refused', problems: report.problems });
    return says(`Not played. ${report.problems.join(' ')}\nFix the move and call try_move again.`, true);
  }
  const one = tried(chat, motion, report);
  send(chat, { type: 'attempt', n: one.n, motion, report });
  const lines = [
    `Try ${one.n} is playing on their screen now. It passed the lamp's checks.`,
    'What it is:',
    ...report.reads.map((line) => `  ${line}`),
    `It lasts ${report.seconds} s and leans ${report.lean} mm off the base at its furthest (${MAX_COG_MM} is the limit).`,
  ];
  // (how fast it was written is said only where that changed something: told the fastest joint's speed beside the
  // limit every time, the lamp took itself to have been slowed when it had not, and said so: seen on 1 December 2026)
  if (report.notes.length) lines.push('Changed to make it playable, or worth knowing:', ...report.notes.map((note) => `  ${note}`));
  else lines.push('Nothing was changed: it plays as you wrote it, at the speed you wrote.');
  return says(lines.join('\n'));
}

function keepMove(chat: Chat, given: Record<string, unknown>): Result {
  if (!chat.count) return says('Nothing has been tried in this chat yet: there is no move to keep. Try one first.', true);
  if (given.try !== undefined && !(Number.isInteger(given.try) && (given.try as number) >= 1)) return says(`try is the number of one of your tries: 1 to ${chat.count}. Left out, the latest is kept.`, true);
  const n = given.try === undefined ? chat.count : (given.try as number);
  const one = chat.tries.find((tried) => tried.n === n);
  if (!one) {
    return says(n >= 1 && n <= chat.count ? `Try ${n} was too long ago to keep: its move is gone. The tries that can be kept are ${chat.tries[0].n} to ${chat.count}.`
      : `There is no try ${n}. This chat has tries 1 to ${chat.count}.`, true);
  }
  // (its name and its line are words: anything else, or more words than any name has, is not read further)
  if (typeof given.label !== 'string' || !given.label.trim()) return says('A move needs a label: one or two words.', true);
  if (given.label.length > WORDS_MOST) return says(`That label is ${given.label.length} letters. A label is ${FITS} at most, the space counted.`, true);
  const label = given.label.replace(/["“”]/g, '').replace(/\s+/g, ' ').trim();
  if (!label) return says('A move needs a label: one or two words.', true);
  if (label.length > FITS) return says(`"${label}" is ${label.length} letters. A label is ${FITS} at most, the space counted. "${shortName(label)}" fits.`, true);
  const title = (typeof given.title === 'string' ? given.title.slice(0, WORDS_MOST) : '').replace(/\s+/g, ' ').trim().slice(0, TITLE_MOST) || label;
  const mark: Mark = MARKS.includes(given.mark as Mark) ? (given.mark as Mark) : 'spark';
  const named = label[0].toUpperCase() + label.slice(1);
  send(chat, { type: 'kept', n, name: wordOf(named), label: named, title, mark });
  // (where moves are kept as files - LAMP_SCHOOL_EXPORTS - the lamp's own move file, fitted to what a lamp takes today, as the page's download is)
  keepFile(lampMove(fitted(one.motion, TODAY).motion, wordOf(named)));
  return says(`Kept try ${n} as "${named}". It is among their moves now.`);
}

function lookAt(given: Record<string, unknown>): Result {
  const name = typeof given.clip === 'string' ? given.clip : '';
  if (!Object.hasOwn(CLIPS, name)) return says(`The lamp has no clip called ${JSON.stringify(name.slice(0, 32))}. It has: ${Object.keys(CLIPS).join(', ')}.`, true);
  const whole = clipSeconds(name);
  for (const when of ['from', 'to'] as const) {
    const value = given[when];
    if (value !== undefined && !(typeof value === 'number' && Number.isFinite(value) && value >= 0 && value <= LONGEST)) return says(`${when} is a number of seconds into the clip, which is ${round(whole)} s long.`, true);
  }
  const from = typeof given.from === 'number' ? given.from : 0, to = typeof given.to === 'number' ? Math.min(whole, given.to) : whole;
  if (!(to - from >= 0.2)) return says(`"${name}" is ${round(whole)} s long: from ${from} to ${to} is no piece of it.`, true);
  const move = lampsOwn().find((one) => one.name === name);
  const motion = recorded(name, [{ ...RESTING }]);
  const points = clipLines(name, { from, to });
  return says([
    `${name}: ${round(whole)} s${move ? `. In the row it is "${move.label}": ${move.title.toLowerCase()}` : ''}.`,
    'What it is:',
    ...reads(motion).slice(1, -2).map((line) => `  ${line}`),
    from > 0 || to < whole ? `Its turning points from ${round(from)} s to ${round(to)} s, as angle@second:` : 'Its turning points, as angle@second:',
    ...(points.length ? points.map((line) => `  ${line}`) : ['  (no joint moves 2 degrees or more)']),
  ].join('\n'));
}

/** One of the tools, called for a chat. With LAMP_SCHOOL_LOG set, each call and what it was answered is printed: how
    the lamp writes its moves is read there while what it is told (prompt.ts) is worked on. */
export function call(chat: Chat, name: string, given: unknown): Result {
  const args = given && typeof given === 'object' && !Array.isArray(given) ? (given as Record<string, unknown>) : {};
  let result: Result;
  try {
    if (name === 'try_move') result = tryMove(chat, args);
    else if (name === 'keep_move') result = keepMove(chat, args);
    else if (name === 'look_at') result = lookAt(args);
    else result = says(`There is no tool called "${name}". The tools are ${TOOLS.map((tool) => tool.name).join(', ')}.`, true);
  } catch (error) {
    // (a draft so far from one that it could not be read at all: said, so that it is written again)
    result = says(`That could not be read as written (${error instanceof Error ? error.message : String(error)}). Write it again as the tool describes.`, true);
  }
  if (process.env.LAMP_SCHOOL_LOG) console.log(`[tool] ${chat.id} ${name} ${JSON.stringify(given)}\n[tool]   ${result.isError ? 'refused' : 'answered'}: ${result.content[0].text.split('\n')[0]}`);
  return result;
}

export type Reply = { status: number; body?: unknown };
const failed = (id: unknown, code: number, message: string) => ({ jsonrpc: '2.0', id: id ?? null, error: { code, message } });

/** What the tool endpoint answers one request with. `chat`: whose it is by its token, or none. `raw`: what was sent,
    or null where it was larger than a request to the tools can be. */
export function answer(chat: Chat | undefined, raw: string | null): Reply {
  if (!chat) return { status: 401, body: failed(null, -32001, 'not authorised') };
  if (raw === null) return { status: 413, body: failed(null, -32600, 'the request is too large') };
  let message: unknown;
  try {
    message = JSON.parse(raw);
  } catch {
    return { status: 400, body: failed(null, -32700, 'parse error') };
  }
  if (!message || typeof message !== 'object' || Array.isArray(message) || !('method' in message)) return { status: 202 };
  const { method, id, params } = message as { method: unknown; id?: unknown; params?: Record<string, unknown> };
  if (id === undefined || id === null) return { status: 202 };          // a notification: taken note of, nothing to answer
  const asked = params || {};
  let result: unknown;
  if (method === 'initialize') {
    const version = typeof asked.protocolVersion === 'string' && VERSIONS.includes(asked.protocolVersion) ? asked.protocolVersion : VERSIONS[0];
    result = { protocolVersion: version, capabilities: { tools: { listChanged: false } }, serverInfo: { name: SERVER, title: 'Lamp School', version: '1.0' },
      instructions: 'The lamp\'s own tools. Each call acts for the person whose chat this is.' };
  } else if (method === 'ping') result = {};
  else if (method === 'tools/list') result = { tools: TOOLS };
  else if (method === 'tools/call') result = call(chat, String(asked.name ?? ''), asked.arguments);
  else return { status: 200, body: failed(id, -32601, `no such method: ${String(method)}`) };
  return { status: 200, body: { jsonrpc: '2.0', id, result } };
}
