// The row of moves at the foot of the page, as a game keeps its hotbar. Nine slots, each one move, shown as a drawing
// of it and its name in a word or two; a press on a slot, or its number key, and the lamp does it there. After the
// slots, two squares of the same size: the search, which opens every move there is, to be put into the row by pressing
// one and then a slot or a number, or by dragging it there; and the plus, which opens a new chat to teach a new one
// (both as the owner asked for them on 30 November 2026). The move being taught has a slot at once, and a press on it
// plays its newest try.
// One line of words over the row says what the slot pointed at is, or what the lamp is doing now.
// Its keys: 1 to 9 a slot, E every move, T the chat (a new one where none is open), Esc closes the list.

import { useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from './lib.tsx';
import { MoveMark } from './marks.tsx';
import { lampsOwn, type Move } from './lamp/moves.ts';
import { LEARN, store, useStore } from './store.ts';
import './moverow.css';

type Entry = { key: string; name: string; label: string; title: string; mark?: string; own: boolean; move: Move | null };

export function MoveRow({ playing, trying, teaching, onPress, onNew, onTalk, onDownload }: {
  playing: string | null;                   // what the lamp is doing now: a move's id, or LEARN for the chat's try
  trying: number | null;                    // the open chat's newest try, by its number: the move being taught
  teaching: boolean;                        // a chat is open
  onPress: (key: string) => void;
  onNew: () => void;                        // the plus: a new chat
  onTalk: () => void;                       // T: the chat there is, or a new one
  onDownload: (move: Move) => void;
}) {
  const { own, row } = useStore();
  const entries = useMemo<Entry[]>(() => [
    ...(trying != null ? [{ key: LEARN, name: 'new_move', label: 'New move', title: `try ${trying}, as it has learned so far`, mark: 'spark', own: true, move: null }] : []),
    ...[...own].reverse().map((one) => ({ key: one.id, name: one.name, label: one.label, title: one.title, mark: one.mark, own: true, move: one })),
    ...lampsOwn().map((one) => ({ key: one.id, name: one.name, label: one.label, title: one.title, mark: one.mark, own: false, move: one })),
  ], [own, trying]);
  const byKey = useMemo(() => new Map(entries.map((one) => [one.key, one])), [entries]);
  const [pointed, setPointed] = useState<string | null>(null);
  const [all, setAll] = useState(false);
  const [sought, setSought] = useState('');                    // what the list of moves is searched for
  const [held, setHeld] = useState<string | null>(null);       // a move picked in the list, to be put into a slot
  const [sure, setSure] = useState(false);                     // Forget pressed once: the next press forgets
  const open = (now: boolean) => { setAll(now); setHeld(null); setSought(''); setSure(false); };
  const hold = (key: string | null) => {
    setHeld(key);
    setSure(false);
    if (key) (document.activeElement as HTMLElement | null)?.blur?.();      // (so that a number is the slot's key, not a letter of the search)
  };
  const put = (slot: number, key: string) => {
    store.put(slot, key);
    open(false);                               // (put where it was wanted: the list closes by itself)
  };
  const press = (key: string) => {
    if (!byKey.has(key)) return;
    onPress(key);
  };
  // The list, open: a press anywhere else closes it, as any menu closes; E, Esc and its own button close it too.
  const whole = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!all) return undefined;
    const away = (event: Event) => { if (!whole.current?.contains(event.target as Node)) open(false); };
    window.addEventListener('pointerdown', away, true);
    return () => window.removeEventListener('pointerdown', away, true);
  }, [all]);
  useEffect(() => {
    const typing = (target: EventTarget | null) => {
      const el = target as HTMLElement | null;
      return Boolean(el && (el.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName)));
    };
    const key = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey || event.repeat || typing(event.target)) return;
      const n = /^Digit([1-9])$/.exec(event.code);
      if (n) {
        const slot = Number(n[1]) - 1;
        event.preventDefault();
        if (held) put(slot, held);
        else if (row.slots[slot]) press(row.slots[slot]!);
      } else if (event.code === 'KeyT') {
        event.preventDefault();
        open(false);
        onTalk();
      } else if (event.code === 'KeyE') {
        event.preventDefault();
        open(!all);
      } else if (event.code === 'Escape' && all) {
        open(false);
      }
    };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  });
  // (what is pointed at, else what the lamp is doing now: a name left over a row at rest would be of nothing there)
  const shown = byKey.get(held || pointed || playing || '') || null;
  const about = (one: Entry) => (one.title && one.title.toLowerCase() !== one.label.toLowerCase() ? one.title : '');
  const line = held ? `${byKey.get(held)?.label} · press a slot or a number to put it there` : shown ? [shown.label, about(shown)].filter(Boolean).join(' · ') : '';
  const words = sought.trim().toLowerCase();
  const found = words ? entries.filter((one) => `${one.label} ${one.title} ${one.name}`.toLowerCase().includes(words)) : entries;
  const mine = held ? byKey.get(held)?.move ?? null : null;
  return (
    <div className="mrow" ref={whole}>
      <p className="mrow-line" aria-live="polite">{line}</p>
      <div className="mrow-slots" role="toolbar" aria-label="Your moves">
        {row.slots.map((key, i) => {
          const one = key ? byKey.get(key) : null;
          return (
            <button key={i} type="button" data-slot={i + 1} data-move={one?.name ?? ''}
              className={`mrow-slot${one ? '' : ' mrow-empty'}${one?.key === LEARN ? ' mrow-learning' : ''}${one && playing === one.key ? ' mrow-on' : ''}${held ? ' mrow-taking' : ''}`}
              aria-label={one ? `${i + 1}: ${one.label}${one.key === LEARN ? ', being taught' : ''}` : `${i + 1}: empty`}
              onClick={(event) => { if (held) put(i, held); else if (one) press(one.key); event.currentTarget.blur(); }}
              onPointerEnter={() => setPointed(one?.key ?? null)} onPointerLeave={() => setPointed(null)} onFocus={() => setPointed(one?.key ?? null)} onBlur={() => setPointed(null)}
              onDragOver={(event) => event.preventDefault()}
              onDrop={(event) => { event.preventDefault(); const key = event.dataTransfer.getData('text/plain'); if (byKey.has(key)) put(i, key); }}>
              {one && <MoveMark mark={one.mark} name={`${one.label} ${one.name}`} />}
              {one && <span className="mrow-name" aria-hidden="true">{one.label}</span>}
              <small aria-hidden="true">{i + 1}</small>
            </button>
          );
        })}
        <button type="button" className={`mrow-slot mrow-tool${all ? ' on' : ''}`} aria-haspopup="dialog" aria-expanded={all} aria-label="Your moves (E)"
          title="Your moves (E)" onClick={() => open(!all)}>
          <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" aria-hidden="true">
            <circle cx="10.5" cy="10.5" r="6" /><path d="M15 15l5 5" />
          </svg>
        </button>
        <button type="button" className={`mrow-slot mrow-tool mrow-new${teaching ? ' on' : ''}`} aria-label="Teach a new move (T)" title="Teach a new move (T)"
          onClick={(event) => { open(false); onNew(); event.currentTarget.blur(); }}>
          <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" aria-hidden="true">
            <path d="M12 5v14M5 12h14" />
          </svg>
        </button>
      </div>
      {all && (
        <div className="mrow-all-moves" role="dialog" aria-label="Your moves">
          <input type="search" className="mrow-search" placeholder="Search your moves" aria-label="Search your moves" autoFocus value={sought}
            onChange={(event) => setSought(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && found.length === 1) { event.preventDefault(); hold(found[0].key); }
              else if (event.key === 'Escape') { event.stopPropagation(); open(false); }
            }} />
          <div className="mrow-list">
            {/* (one already in the row is greyed, its slot's number beside it; it can still be picked, to move it) */}
            {found.length ? found.map((one) => {
              const slot = row.slots.indexOf(one.key);
              return (
                <button key={one.key} type="button" draggable data-move={one.name} className={`mrow-chip${held === one.key ? ' on' : ''}${slot >= 0 ? ' mrow-chip-in' : ''}`}
                  aria-pressed={held === one.key} aria-label={slot >= 0 ? `${one.label}, in slot ${slot + 1}` : undefined}
                  onClick={() => hold(held === one.key ? null : one.key)} onDragStart={(event) => event.dataTransfer.setData('text/plain', one.key)}>
                  <MoveMark mark={one.mark} name={`${one.label} ${one.name}`} size={20} />
                  <span><b>{one.label}</b>{about(one) && <small>{about(one)}</small>}</span>
                  {one.own && one.key !== LEARN && <i className="mrow-chip-own" aria-hidden="true">yours</i>}
                  {slot >= 0 && <i className="mrow-chip-slot" aria-hidden="true">{slot + 1}</i>}
                </button>
              );
            }) : <span className="mrow-none">No move by that name</span>}
          </div>
          {/* (what else can be done with the one picked: any move goes out as the file a lamp takes; one of the
              player's own can be forgotten, on a second press) */}
          {mine && (
            <div className="mrow-more">
              <button type="button" className="mrow-act" onClick={() => onDownload(mine)}><Icon name="download" size={15} /><span>Get its file</span></button>
              {mine.own && (
                <button type="button" className={`mrow-act${sure ? ' mrow-act-sure' : ''}`}
                  onClick={() => { if (!sure) { setSure(true); return; } store.forget(mine.id); hold(null); }}>
                  <Icon name="trash" size={15} /><span>{sure ? 'Forget it for good' : 'Forget it'}</span>
                </button>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
