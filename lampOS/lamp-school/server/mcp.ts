// The lamp's tools: the one thing the agent in a chat can call. They are offered by the Model
// Context Protocol over plain HTTP, one JSON-RPC request a POST and one JSON answer, which is all Claude Code needs
// to list and call tools. Every request carries the token the backend made for one chat (chats.ts), so a call can
// only ever act for that chat. The tools themselves are below: try_move, keep_skill, look_at.

import { JOINTS, LIMITS, MAX_COG_MM } from '../src/lamp/body.ts';
import { EFFECTS, RESTING } from '../src/lamp/led.ts';
import { CLIPS, EASES, SOUNDS, clipSeconds, made, reads, recorded, seconds, type Draft } from '../src/lamp/moves.ts';
import { FITS, MARKS, lampsOwn, shortName, wordOf, type Mark } from '../src/lamp/skills.ts';
import { send, tried, type Chat } from './chats.ts';
import { clipLines } from './prompt.ts';

export const VERSIONS = ['2025-11-25', '2025-06-18', '2025-03-26', '2024-11-05'];
export const LARGEST = 1_000_000;      // bytes of one request: a move's draft, the largest thing a tool is given, is a few thousand
export const SERVER = 'lamp';          // the tools' server as Claude Code names it: a tool is mcp__lamp__<name>
// Seconds: a try longer than this is sent back once to be shortened, unless it is marked long. Twelve, not nine: sent back
// at 9.5 s, two first tries of three came 7 and 5 s later than they would have (15 and 19 s after the words were sent,
// 1 December 2026), and a wait that long is felt by everyone, where a move of ten seconds is only a little long.
export const LONG_TRY = 12;

type Result = { content: { type: 'text'; text: string }[]; isError?: boolean };
const says = (text: string, isError = false): Result => ({ content: [{ type: 'text', text }], ...(isError ? { isError: true } : {}) });
const number = (about: string) => ({ type: 'number', description: about });

const TRY_MOVE = {
  name: 'try_move',
  description: 'Try a move. It is checked the way the real lamp checks one (joint limits, how fast a joint may turn, how far the body may lean) and, if it passes, '
    + 'plays on the person\'s screen at once. The answer says what the move is, joint by joint, and what was changed to make it playable. A move that is refused does '
    + 'not play: the answer says why, and you fix it and call again.',
  inputSchema: {
    type: 'object',
    properties: {
      parts: {
        type: 'array', minItems: 1, maxItems: 24,
        description: 'What the lamp does, in order, starting from home. Each part is exactly one of: a clip (one of the lamp\'s own recorded moves, whole or bent), keys (poses to pass through) or a hold (stillness).',
        items: {
          type: 'object',
          properties: {
            clip: { type: 'string', enum: Object.keys(CLIPS), description: 'One of the lamp\'s own recorded moves, by name.' },
            from: number('Clip only: where the piece begins, in the clip\'s own seconds. Default 0.'),
            to: number('Clip only: where the piece ends, in the clip\'s own seconds. Default its end.'),
            speed: number('Clip only: 1 as recorded, 0.5 half as fast, 2 twice as fast (0.25 to 3).'),
            size: number('Clip only: 1 as recorded, 1.5 half as big again, measured from the pose the piece starts in (0 to 2.5).'),
            mirror: { type: 'boolean', description: 'Clip only: the other way round, left for right (the turn and the cock of the head).' },
            repeat: { type: 'integer', minimum: 1, maximum: 8, description: 'Clip only: how many times over.' },
            keys: {
              type: 'array', minItems: 1, maxItems: 60,
              description: 'Poses to pass through. A key names only the joints it moves; each goes from where it is to the key\'s angle between the key before and this key\'s time.',
              items: {
                type: 'object',
                properties: {
                  at: number('Seconds from the start of this part.'),
                  ...Object.fromEntries(JOINTS.map((joint) => [joint, number(`Degrees, ${LIMITS[joint][0]} to ${LIMITS[joint][1]}.`)])),
                  ease: { type: 'string', enum: [...EASES], description: 'How it gets there. Default smooth.' },
                },
                required: ['at'], additionalProperties: false,
              },
            },
            hold: number('Seconds to stay still.'),
          },
          additionalProperties: false,
        },
      },
      light: {
        type: 'array', maxItems: 12,
        description: 'What the ring of light does, from a time on. Left out: the resting warm white.',
        items: {
          type: 'object',
          properties: {
            at: number('Seconds into the move. Default 0.'),
            color: { type: 'string', pattern: '^#[0-9a-fA-F]{6}$', description: 'A hex colour, such as "#ffb347".' },
            effect: { type: 'string', enum: [...EFFECTS], description: 'Default solid.' },
            speed: number('How fast the effect goes: a breath takes 3 / speed seconds. Default 1 (0.05 to 3).'),
          },
          required: ['color'], additionalProperties: false,
        },
      },
      sounds: {
        type: 'array', maxItems: 8,
        description: 'Small noises, each at a time.',
        items: {
          type: 'object',
          properties: { at: number('Seconds into the move.'), sound: { type: 'string', enum: [...SOUNDS] } },
          required: ['at', 'sound'], additionalProperties: false,
        },
      },
      ends: { type: 'string', enum: ['home', 'held'], description: 'home (the default): back to sitting at the end. held: it stays in its last pose a moment.' },
      long: { type: 'boolean', description: `Only when the person asked for a long move: without it a move past ${LONG_TRY} s is sent back to be shortened.` },
    },
    required: ['parts'], additionalProperties: false,
  },
};
const KEEP_SKILL = {
  name: 'keep_skill',
  description: 'Keep a try as a skill of the person\'s: it goes among their skills, under this name. Call it as soon as they are pleased with a try. Calling it again for the same try renames it.',
  inputSchema: {
    type: 'object',
    properties: {
      label: { type: 'string', description: `Its name in their row: one or two words, ${FITS} letters at most with the space. "Sneaky peek", "Proud", "Big yes".` },
      title: { type: 'string', description: 'One plain line of what it is: "Creeps round to the left, then pops up tall".' },
      mark: { type: 'string', enum: [...MARKS], description: 'The drawing on its slot: the nearest to what it is.' },
      try: { type: 'integer', minimum: 1, description: 'Which try to keep. Left out: the latest.' },
    },
    required: ['label', 'title', 'mark'], additionalProperties: false,
  },
};
const LOOK_AT = {
  name: 'look_at',
  description: 'Look at one of the lamp\'s own recorded moves: how long it is, what it does joint by joint, and every turning point as angle@second. With from and to, a piece of it. '
    + 'Use it when a piece must be cut exactly; the list you were given is enough for most moves.',
  inputSchema: {
    type: 'object',
    properties: {
      clip: { type: 'string', enum: Object.keys(CLIPS) },
      from: number('Seconds into the clip where the piece begins.'),
      to: number('Seconds into the clip where the piece ends.'),
    },
    required: ['clip'], additionalProperties: false,
  },
};
export const TOOLS = [TRY_MOVE, KEEP_SKILL, LOOK_AT];
/** The tools as Claude Code names them, to be allowed by name (agent.ts). */
export const TOOL_NAMES = TOOLS.map((tool) => `mcp__${SERVER}__${tool.name}`);

const round = (value: number) => Math.round(value * 10) / 10;

function tryMove(chat: Chat, given: Record<string, unknown>): Result {
  if (!Array.isArray(given.parts) || given.parts.some((part) => !part || typeof part !== 'object' || Array.isArray(part))) {
    send(chat, { type: 'refused', problems: ['The move had no parts to play.'] });
    return says('Not played. parts is a list of parts, each an object with a clip, keys or a hold.', true);
  }
  const { move, report } = made(given as unknown as Draft);
  if (!move || !report.ok) {
    send(chat, { type: 'refused', problems: report.problems });
    return says(`Not played. ${report.problems.join(' ')}\nFix the move and call try_move again.`, true);
  }
  // One idea a move. A draft that runs very long is sent back once, unplayed and unsaid to the person, to be cut: taught
  // in the browser on 1 December 2026, six first tries of fifteen ran 10 to 14 s and each cost the person a "shorter".
  // Sent back twice running it plays as it is: the lamp's judgement stands over a rule that would not let it through.
  if (report.seconds > LONG_TRY && given.long !== true && chat.tooLong !== chat.count) {
    chat.tooLong = chat.count;
    return says(`Not played yet: it lasts ${report.seconds} s. A move is one idea, ${LONG_TRY} s at most, unless the person asked for a long one. Make it shorter (drop a repeat, shorten a hold, `
      + 'cut the part least needed) and call try_move again; the person has seen nothing, so say nothing of this. If they did ask for a long one, send it again with "long": true.', true);
  }
  const one = tried(chat, move, report);
  send(chat, { type: 'attempt', n: one.n, move, report });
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

function keepSkill(chat: Chat, given: Record<string, unknown>): Result {
  if (!chat.count) return says('Nothing has been tried in this chat yet: there is no move to keep. Try one first.', true);
  const n = typeof given.try === 'number' ? Math.round(given.try) : chat.count;
  const one = chat.tries.find((tried) => tried.n === n);
  if (!one) {
    return says(n >= 1 && n <= chat.count ? `Try ${n} was too long ago to keep: its move is gone. The tries that can be kept are ${chat.tries[0].n} to ${chat.count}.`
      : `There is no try ${n}. This chat has tries 1 to ${chat.count}.`, true);
  }
  const label = String(given.label ?? '').replace(/["“”]/g, '').replace(/\s+/g, ' ').trim();
  if (!label) return says('A skill needs a label: one or two words.', true);
  if (label.length > FITS) return says(`"${label}" is ${label.length} letters. A label is ${FITS} at most, the space counted. "${shortName(label)}" fits.`, true);
  const title = String(given.title ?? '').replace(/\s+/g, ' ').trim().slice(0, 90) || label;
  const mark: Mark = MARKS.includes(given.mark as Mark) ? (given.mark as Mark) : 'spark';
  const named = label[0].toUpperCase() + label.slice(1);
  send(chat, { type: 'kept', n, name: wordOf(named), label: named, title, mark });
  return says(`Kept try ${n} as "${named}". It is among their skills now.`);
}

function lookAt(given: Record<string, unknown>): Result {
  const name = String(given.clip ?? '');
  if (!CLIPS[name]) return says(`The lamp has no recorded move called "${name}". It has: ${Object.keys(CLIPS).join(', ')}.`, true);
  const whole = clipSeconds(name);
  const from = typeof given.from === 'number' ? Math.max(0, given.from) : 0, to = typeof given.to === 'number' ? Math.min(whole, given.to) : whole;
  if (!(to - from >= 0.2)) return says(`"${name}" is ${round(whole)} s long: from ${from} to ${to} is no piece of it.`, true);
  const skill = lampsOwn().find((one) => one.name === name);
  const move = recorded(name, [{ ...RESTING }]);
  const points = clipLines(name, { from, to });
  return says([
    `${name}: ${round(whole)} s as recorded${skill ? `. In the row it is "${skill.label}": ${skill.title.toLowerCase()}` : ''}.`,
    `As the lamp plays it (${round(seconds(move))} s):`,
    ...reads(move).slice(1, -1).map((line) => `  ${line}`),
    from > 0 || to < whole ? `Its turning points from ${round(from)} s to ${round(to)} s, as angle@second:` : 'Its turning points, as angle@second:',
    ...(points.length ? points.map((line) => `  ${line}`) : ['  (no joint moves 4 degrees or more)']),
  ].join('\n'));
}

/** One of the tools, called for a chat. With LAMP_SCHOOL_LOG set, each call and what it was answered is printed: how
    the lamp writes its moves is read there while what it is told (prompt.ts) is worked on. */
export function call(chat: Chat, name: string, given: unknown): Result {
  const args = given && typeof given === 'object' && !Array.isArray(given) ? (given as Record<string, unknown>) : {};
  let result: Result;
  try {
    if (name === 'try_move') result = tryMove(chat, args);
    else if (name === 'keep_skill') result = keepSkill(chat, args);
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
