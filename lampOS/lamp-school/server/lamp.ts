// A lamp beside the page: with LAMP_SCHOOL_LAMP set to a lampOS pairing folder (the one `lamp pair ... --name lamp-school` made, with
// the grant `body`), a move that is made here is also played on that lamp, through the SDK's `move`, as any app plays one. A virtual
// lamp (MuJoCo) or a real one: the SDK does not tell them apart. Not set: nothing here runs and nothing changes.
//
// The SDK is the repository's own (../../sdk/js, with its `ws`); where it is not installed there, the one sentence says so.

import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { TODAY } from '../src/lamp/body.ts';
import { check, type LampMove } from '../src/lamp/motion.ts';

// (the SDK's own classes: the page has none of them, and its types are not this folder's)
type Lamp = {
  withLease: <T>(parts: string[], body: () => Promise<T>, options?: { forMs?: number; why?: string }) => Promise<T>;
  move: (frames: number[][], stepMs: number, options?: { wait?: boolean }) => Promise<unknown>;
  close: () => Promise<void>;
};

/** The pairing folder of the lamp this backend plays on, or '' where there is none. */
export const folder = (): string => (process.env.LAMP_SCHOOL_LAMP || '').trim();
export const lampOn = (): boolean => folder() !== '';
/** Where kept moves are written as files, or '' where nothing is kept on disk (as before). */
export const exportsAt = (): string => (process.env.LAMP_SCHOOL_EXPORTS || '').trim();

let held: Promise<Lamp> | null = null;
async function connected(): Promise<Lamp> {
  if (!held) {
    held = (async () => {
      const sdk = await import(new URL('../../sdk/js/src/index.js', import.meta.url).href).catch(() => {
        throw new Error('the SDK is not installed here: run `npm install` in sdk/js');
      }) as { Lamp: { connect: (lamp: unknown, options: { keyring: unknown }) => Promise<Lamp> }; Keyring: new (folder: string) => unknown };
      return sdk.Lamp.connect(undefined, { keyring: new sdk.Keyring(folder()) });
    })();
    held.catch(() => { held = null; });
  }
  return held;
}
/** Let the connection go (a new one is made at the next move): after a failure, and when the backend ends. */
export async function letGo(): Promise<void> {
  const was = held;
  held = null;
  if (was) await was.then((lamp) => lamp.close()).catch(() => {});
}

export type Played = { ok: boolean; why?: string };
let playing: Promise<Played> = Promise.resolve({ ok: true });

/** A move on the lamp. Never throws: what went wrong is the answer, in one line, for the page's log and the person. The body takes one
    move at a time, so the moves are sent one after another (the lamp's own refusal for a busy body is said as it is). */
export function playOnLamp(file: LampMove): Promise<Played> {
  if (!lampOn()) return Promise.resolve({ ok: false, why: 'No lamp is set: LAMP_SCHOOL_LAMP names the pairing folder of the one to play on.' });
  const why = check(file, TODAY);
  if (why) return Promise.resolve({ ok: false, why });
  const run = async (): Promise<Played> => {
    for (let again = 0; again < 2; again += 1) {
      try {
        const lamp = await connected();
        // (the body's lease for the move's own length: taken, the move played to its end, given back)
        const forMs = Math.max(2_000, file.frames.length * file.step_ms + 2_000);
        await lamp.withLease(['body'], () => lamp.move(file.frames, file.step_ms, { wait: true }), { forMs, why: 'Lamp School plays a move' });
        return { ok: true };
      } catch (error) {
        const text = error instanceof Error ? error.message : String(error);
        // (a dropped connection is made again once; the lamp's own refusals - busy, private, no grant - are said as they are)
        if (again === 0 && /closed|not open|ECONN|socket|dropped|Unreachable/i.test(text)) { await letGo(); continue; }
        return { ok: false, why: text };
      }
    }
    return { ok: false, why: 'The lamp could not be reached.' };
  };
  playing = playing.then(run, run);
  return playing;
}

/** A kept move as the file the lamp takes (the body's own move file), under exports: `<name>.json`. The name is already the lamp's
    (moveName: a-z, 0-9, - and _), so no path can be made of it. Returns where it went, or null where nothing is kept on disk. */
export function keepFile(file: LampMove): string | null {
  const dir = exportsAt();
  if (!dir || !/^[a-z0-9_-]{1,32}$/.test(file.name)) return null;
  if (!existsSync(dir)) mkdirSync(dir, { recursive: true });
  const at = join(dir, `${file.name}.json`);
  writeFileSync(at, `${JSON.stringify(file)}\n`);
  return at;
}
