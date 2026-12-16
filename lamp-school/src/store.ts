// What a player has, kept in their browser: the moves they taught, their row of nine, whether the lamp makes a
// sound, and the AI they chose for it to think with. The row is the player's own to fill, by these
// rules: a new row holds eight of the lamp's own with the ninth slot free; a move just taught drops into the first
// free slot; one that is gone leaves the row and the row closes up; never an empty slot before a move.
// Nothing here is on a server yet: another browser starts afresh. What a browser kept before these were moves on the
// lamp's own body (under earlier names, for the first lamp software's body) cannot be read as one now: it is neither
// read nor taken away, and such a browser starts with a new row.

import { useSyncExternalStore } from 'react';
import { FIRST_ROW, lampsOwn, type Move } from './lamp/moves.ts';

export const SLOTS = 9;
/** The row's key for the move being taught in the open chat: its newest try, until it is kept or the chat is closed. */
export const LEARN = 'learn';
export type Row = { slots: (string | null)[]; seen: string[] };
type State = { own: Move[]; row: Row; sound: boolean; learning: boolean; ai: string | null };

const KEYS = { own: 'lampschool.moves.v2', row: 'lampschool.row.v2', sound: 'lampschool.sound.v1', ai: 'lampschool.ai.v1' };
const read = <T,>(key: string): T | undefined => {
  try { return JSON.parse(window.localStorage.getItem(key) || 'null') ?? undefined; } catch { return undefined; }
};
const write = (key: string, value: unknown) => {
  try { window.localStorage.setItem(key, JSON.stringify(value)); } catch { /* (not kept: it is as it starts next time) */ }
};

const packed = (slots: (string | null)[]): (string | null)[] => {
  const out: (string | null)[] = slots.filter((one): one is string => Boolean(one)).slice(0, SLOTS);
  while (out.length < SLOTS) out.push(null);
  return out;
};
/** A key put into a row that has no place asked for it: the first free slot; none free, in place of the last of the
    lamp's own there (never one of the player's own, which they put there themselves). `taking` false: a free slot or nothing. */
const dropped = (slots: (string | null)[], key: string, taking = true): (string | null)[] => {
  const out = [...slots];
  const free = out.indexOf(null);
  if (free >= 0) out[free] = key;
  else if (taking) {
    const last = out.map((one) => Boolean(one?.startsWith('lamp:'))).lastIndexOf(true);
    if (last >= 0) out[last] = key;
  }
  return out;
};

/** The row brought up to date with the moves there are now. */
export function rowNow(kept: Row | undefined, own: Move[], learning: boolean): Row {
  const known = new Set([...own.map((one) => one.id), ...lampsOwn().map((one) => one.id), ...(learning ? [LEARN] : [])]);
  let slots: (string | null)[];
  let seen: Set<string>;
  if (!kept || !kept.seen?.length) {
    slots = packed(FIRST_ROW.filter((id) => known.has(id)));
    seen = new Set(lampsOwn().map((one) => one.id));
  } else {
    slots = Array.from({ length: SLOTS }, (_, i) => (kept.slots[i] && known.has(kept.slots[i]!) ? kept.slots[i] : null));
    seen = new Set(kept.seen);
  }
  for (const one of own) {
    if (!seen.has(one.id) && !slots.includes(one.id)) slots = dropped(slots, one.id);
    seen.add(one.id);
  }
  slots = packed(slots);
  if (learning && !slots.includes(LEARN)) slots = dropped(slots, LEARN, false);
  for (const one of lampsOwn()) seen.add(one.id);
  return { slots, seen: [...seen] };
}

const valid = (one: unknown): one is Move => {
  const move = one as Move;
  return Boolean(move && typeof move.id === 'string' && move.id.startsWith('own:') && typeof move.label === 'string'
    && Array.isArray(move.motion?.frames) && move.motion.frames.length > 1 && Array.isArray(move.motion.light));
};
const began = (): State => {
  const own = (read<unknown[]>(KEYS.own) || []).filter(valid);
  const ai = read<unknown>(KEYS.ai);
  return { own, row: rowNow(read<Row>(KEYS.row), own, false), sound: read<boolean>(KEYS.sound) ?? true, learning: false, ai: typeof ai === 'string' ? ai : null };
};

let state: State = typeof window === 'undefined' ? { own: [], row: rowNow(undefined, [], false), sound: true, learning: false, ai: null } : began();
const heard = new Set<() => void>();
const set = (next: Partial<State>) => {
  state = { ...state, ...next };
  if (next.own) write(KEYS.own, state.own);
  // (the move being taught is this visit's: the row is kept without it)
  if (next.row) write(KEYS.row, { ...state.row, slots: packed(state.row.slots.map((one) => (one === LEARN ? null : one))) });
  if (next.sound !== undefined) write(KEYS.sound, state.sound);
  if (next.ai !== undefined) write(KEYS.ai, state.ai);
  heard.forEach((one) => one());
};

export const store = {
  get: () => state,
  /** A move into a slot, by the player: out of any slot it was in, the row closed up. */
  put(slot: number, key: string) {
    const slots = state.row.slots.map((one) => (one === key ? null : one));
    slots[slot] = key;
    set({ row: { ...state.row, slots: packed(slots) } });
  },
  /** The chat has a try to press (or has none any more): its slot in the row, while there is a free one. */
  learning(on: boolean) {
    if (on === state.learning) return;
    set({ learning: on, row: rowNow(state.row, state.own, on) });
  },
  /** A try kept as a move: among the player's own, and in the row where its try was (else as any new move drops in).
      Answers the slot it is in, from 1, or 0 where the row had no place for it. */
  keep(move: Move): number {
    const own = [...state.own.filter((one) => one.id !== move.id), move];
    const at = state.row.slots.indexOf(LEARN);
    const slots = at >= 0 ? state.row.slots.map((one, i) => (i === at ? move.id : one)) : dropped(state.row.slots, move.id);
    const row = { slots: packed(slots), seen: [...new Set([...state.row.seen, move.id])] };
    set({ own, row, learning: false });
    return row.slots.indexOf(move.id) + 1;
  },
  /** One of the player's own, gone for good. */
  forget(id: string) {
    const own = state.own.filter((one) => one.id !== id);
    set({ own, row: rowNow(state.row, own, state.learning) });
  },
  sound(on: boolean) { set({ sound: on }); },
  /** The AI the player chose for their lamp to think with (an Ai's id: lamp/wire.ts). */
  ai(id: string) { set({ ai: id }); },
};

export const useStore = (): State => useSyncExternalStore((one) => { heard.add(one); return () => heard.delete(one); }, () => state);
