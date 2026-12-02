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
  act: (op: string, fields: Record<string, unknown>, wait: boolean, onTaken?: () => void) => Promise<unknown>;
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
let playing: Promise<void> = Promise.resolve();

/** A move on the lamp. Never throws: what went wrong is the answer, in one line, for the page's log and the person. The answer comes
    when the lamp has TAKEN the move, not when it has played it (a move is 2 to 10 s, and the first one from a folded arm begins with the
    body standing up): the page has no use for waiting. The body takes one move at a time, so the moves are played one after another, each
    under its own body lease, and the next begins when the last has ended. */
export function playOnLamp(file: LampMove): Promise<Played> {
  if (!lampOn()) return Promise.resolve({ ok: false, why: 'No lamp is set: LAMP_SCHOOL_LAMP names the pairing folder of the one to play on.' });
  const why = check(file, TODAY);
  if (why) return Promise.resolve({ ok: false, why });
  return new Promise<Played>((answer) => {
    const run = async (): Promise<void> => {
      for (let again = 0; again < 2; again += 1) {
        let taken = false;      // this try: the lamp has taken the move (a move taken is never sent again)
        try {
          const lamp = await connected();
          // (the lease lasts the move's own length, the stand-up before it and the ease back after it)
          const forMs = Math.max(4_000, file.frames.length * file.step_ms + 12_000);
          await lamp.withLease(['body'], () => lamp.act('move', { step_ms: file.step_ms, frames: file.frames }, true, () => { taken = true; answer({ ok: true }); }), { forMs, why: 'Lamp School plays a move' });
          answer({ ok: true });
          return;
        } catch (error) {
          const text = error instanceof Error ? error.message : String(error);
          // (only a move the lamp has NOT taken is sent again: one that was taken may have played, and is not played a second time unasked;
          // the page already has its "ok", and the link is made again at the next move)
          if (taken) { await letGo(); answer({ ok: true }); return; }
          if (again === 0 && /closed|not open|ECONN|socket|dropped|Unreachable/i.test(text)) { await letGo(); continue; }
          answer({ ok: false, why: text });
          return;
        }
      }
      answer({ ok: false, why: 'The lamp could not be reached.' });
    };
    playing = playing.then(run, run);
  });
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
