// The person's own lamp, on the page: the round button at the top right that connects one (its address and, for a
// real one, its password, used once), and "Send to my lamp" on a skill, which puts the skill on that lamp and plays it
// there. The backend does the sending (server/lamp.ts, POST /api/lamp/connect and /api/lamp/send): the lamp is on the
// person's own network, which a page cannot always call but the backend on their computer can. What the page keeps is
// what connect gave it, in this browser: where the lamp is and the session it gave, never its password.

import { useEffect, useRef, useState, useSyncExternalStore, type FormEvent } from 'react';
import { Refused } from './api.ts';
import { Button } from './lib.tsx';
import { seconds } from './lamp/moves.ts';
import type { Skill } from './lamp/skills.ts';
import './mylamp.css';

/** The lamp the page is connected to, as the backend's connect gave it (server/lamp.ts LampAt). */
export type MyLamp = { address: string; kind: 'lamp' | 'simulator'; token?: string };
/** A skill on its way to the lamp, or what came of it. */
type Going = { id: string; label: string; state: 'sending' | 'playing' | 'refused'; words?: string };

const KEY = 'lampschool.lamp.v1';
const NO_BACKEND = 'Lamp School\'s own backend is not running, so nothing could be sent.';

// ------------------------------------------------------------------ what is kept, and who is told
function kept(): MyLamp | null {
  try {
    const one = JSON.parse(localStorage.getItem(KEY) || 'null') as Partial<MyLamp> | null;
    if (!one || typeof one.address !== 'string' || !one.address || (one.kind !== 'lamp' && one.kind !== 'simulator')) return null;
    return { address: one.address, kind: one.kind, ...(typeof one.token === 'string' && one.token ? { token: one.token } : {}) };
  } catch {
    return null;                               // (a browser that keeps nothing: the lamp is connected for this visit)
  }
}
function keep(lamp: MyLamp | null): void {
  try {
    if (lamp) localStorage.setItem(KEY, JSON.stringify(lamp));
    else localStorage.removeItem(KEY);
  } catch { /* (the same) */ }
}

type Mine = {
  lamp: MyLamp | null;
  open: boolean;              // the lamp's panel is open
  address: string;            // what the address field begins with: the lamp there was last
  waiting: Skill | null;      // a skill pressed with no lamp connected: it goes as soon as one is
  going: Going | null;
};
const first = kept();
let mine: Mine = { lamp: first, open: false, address: first?.address || '', waiting: null, going: null };
const told = new Set<() => void>();
const set = (change: Partial<Mine>) => { mine = { ...mine, ...change }; told.forEach((one) => one()); };
const listen = (one: () => void) => { told.add(one); return () => { told.delete(one); }; };
const useMine = (): Mine => useSyncExternalStore(listen, () => mine, () => mine);

/** What the backend said no with, in its own words ({error: "..."}). */
async function refusal(answer: Response, otherwise: string): Promise<Refused> {
  let said = '';
  try { said = ((await answer.json()) as { error?: string }).error || ''; } catch { said = ''; }
  return new Refused(said || otherwise, answer.status);
}
const wordsOf = (error: unknown): string => (error instanceof Refused && error.message ? error.message : NO_BACKEND);

/** A lamp connected: found, signed in to where it asks, and kept. The skill that was waiting for one goes to it. */
async function join(address: string, password: string): Promise<void> {
  const answer = await fetch('/api/lamp/connect', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ address, password }) });
  if (!answer.ok) throw await refusal(answer, 'Your lamp could not be connected.');
  const { lamp } = (await answer.json()) as { lamp: MyLamp };
  keep(lamp);
  const waiting = mine.waiting;
  set({ lamp, address: lamp.address, waiting: null, going: null });
  if (waiting) void sendTo(waiting);
}

let over: number | undefined;
/** A skill sent to the lamp and played there. With no lamp connected, the lamp's panel opens and the skill waits. */
async function sendTo(skill: Skill): Promise<void> {
  const lamp = mine.lamp;
  if (!lamp) { set({ waiting: skill, open: true, going: null }); return; }
  window.clearTimeout(over);
  const going = { id: skill.id, label: skill.label };
  set({ going: { ...going, state: 'sending' } });
  try {
    const answer = await fetch('/api/lamp/send', { method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ lamp, skill: { id: skill.id, name: skill.name, label: skill.label }, move: skill.move }) });
    if (!answer.ok) throw await refusal(answer, 'That could not be sent to your lamp.');
    set({ going: { ...going, state: 'playing' } });
    // (the lamp eases into a move for two seconds before it begins)
    over = window.setTimeout(() => { if (mine.going?.id === skill.id && mine.going.state === 'playing') set({ going: null }); }, (seconds(skill.move) + 2) * 1000);
  } catch (error) {
    const refused: Going = { ...going, state: 'refused', words: wordsOf(error) };
    // (its session is over: what it gave is forgotten, and its panel opens for its password, the skill waiting)
    if (error instanceof Refused && error.status === 401) { keep(null); set({ lamp: null, waiting: skill, open: true, going: refused }); return; }
    set({ going: refused });
  }
}
function leave(): void {
  keep(null);
  set({ lamp: null, waiting: null, going: null });
}

// ------------------------------------------------------------------ what is drawn
function LampDrawing({ size = 20 }: { size?: number }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M5 16.500h8" /><path d="M9 16.500v-3.300L6 9l3-4" /><path d="M8 3.500l6.200 2-1.600 4z" /><path d="M15.300 10.200l1.500 1.100M13.300 11.600l.8 1.700" />
    </svg>
  );
}

/** The lamp's round button at the top right, and the panel under it: connect a lamp, or see the one connected. */
export function LampButton() {
  const { lamp, open, address, waiting, going } = useMine();
  const holder = useRef<HTMLDivElement>(null);
  useEffect(() => {                                    // (closed by a press elsewhere, or Escape: and the Escape is its own)
    if (!open) return undefined;
    const away = (event: Event) => { if (!holder.current?.contains(event.target as Node)) set({ open: false, waiting: null }); };
    const key = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      event.preventDefault();
      event.stopPropagation();
      set({ open: false, waiting: null });
    };
    document.addEventListener('pointerdown', away);
    document.addEventListener('keydown', key, true);
    return () => { document.removeEventListener('pointerdown', away); document.removeEventListener('keydown', key, true); };
  }, [open]);
  return (
    <div className="mylamp" ref={holder}>
      <button type="button" className={`c3d-round mylamp-button${lamp ? ' mylamp-has' : ''}`} aria-haspopup="dialog" aria-expanded={open} aria-label="Your lamp"
        title={lamp ? `Your lamp: ${lamp.address}` : 'Your lamp'} onClick={() => set({ open: !open, waiting: null })}>
        <LampDrawing />{lamp && <i aria-hidden="true" />}
      </button>
      {open && (
        <div className="mylamp-panel" role="dialog" aria-label="Your lamp">
          {lamp ? (
            <>
              <p className="mylamp-at"><b>{lamp.address}</b><span className="mylamp-ok"><i aria-hidden="true" />Connected</span></p>
              {lamp.kind === 'simulator' && <p className="fine">This one is a simulator, not a real lamp.</p>}
              {going && going.state !== 'refused' && <p className="mylamp-now" role="status">{going.state === 'sending' ? `Sending ${going.label}` : `Playing ${going.label} on your lamp`}</p>}
              {going?.state === 'refused' && <p className="mylamp-bad" role="alert">{going.words}</p>}
              <Button kind="plain" small onClick={leave}>Disconnect</Button>
            </>
          ) : <Connect address={address} waiting={waiting} said={going?.state === 'refused' ? going.words || '' : ''} />}
        </div>
      )}
    </div>
  );
}

/** A lamp's address and password asked for. `said`: why it is asked again (the lamp's session was over). */
function Connect({ address, waiting, said }: { address: string; waiting: Skill | null; said: string }) {
  const [where, setWhere] = useState(address);
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState(said);
  const connect = async (event: FormEvent) => {
    event.preventDefault();
    if (!where.trim() || busy) return;
    setBusy(true);
    setProblem('');
    try {
      await join(where.trim(), password);
    } catch (error) {
      setProblem(error instanceof Refused && error.message ? error.message : 'Lamp School\'s own backend is not running, so your lamp could not be reached.');
      setBusy(false);
    }
  };
  return (
    <form className="mylamp-form" onSubmit={connect}>
      <p className="mylamp-says">Send a skill to your real lamp and it plays it there. Your lamp has to be on the same Wi-Fi as this computer.</p>
      {waiting && <p className="mylamp-now">{waiting.label} goes to it as soon as it is connected.</p>}
      <label><span>Your lamp's address</span>
        <input type="text" inputMode="url" placeholder="lamp-xxxx.local" autoComplete="off" autoCapitalize="none" autoCorrect="off" spellCheck={false} autoFocus={!address}
          value={where} onChange={(event) => setWhere(event.target.value)} />
      </label>
      <label><span>Its password</span>
        <input type="password" autoComplete="off" autoFocus={Boolean(address)} value={password} onChange={(event) => setPassword(event.target.value)} />
      </label>
      {problem && <p className="mylamp-bad" role="alert">{problem}</p>}
      <Button kind="primary" type="submit" busy={busy} disabled={!where.trim()}>Connect</Button>
      <p className="fine">Your password is used once to sign in to your lamp, and is not kept.</p>
    </form>
  );
}

/** "Send to my lamp", on a skill: it is put on the lamp and played there. `quiet`: the small form, for a line of the
    chat. With no lamp connected a press opens the lamp's panel, and the skill goes once one is. */
export function SendToLamp({ skill, quiet = false }: { skill: Skill; quiet?: boolean }) {
  const { going } = useMine();
  const now = going?.id === skill.id ? going : null;
  const sending = now?.state === 'sending', playing = now?.state === 'playing';
  return (
    <span className={`mylamp-send${quiet ? ' mylamp-send-quiet' : ''}`}>
      <button type="button" className={`mylamp-send-button${playing ? ' mylamp-playing' : ''}`} disabled={sending} aria-busy={sending || undefined}
        onClick={(event) => { event.currentTarget.blur(); void sendTo(skill); }}>
        <LampDrawing size={quiet ? 14 : 16} /><span aria-live="polite">{sending ? 'Sending' : playing ? 'Playing on your lamp' : 'Send to my lamp'}</span>
      </button>
      {now?.state === 'refused' && <span className="mylamp-bad" role="alert">{now.words}</span>}
    </span>
  );
}
