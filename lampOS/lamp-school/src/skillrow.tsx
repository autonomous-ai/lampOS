// The row of skills at the foot of the page, as a game keeps its hotbar. Nine slots, each one skill, shown as a drawing of the move and its name in a word or two; a press
// on a slot, or its number key, and the lamp does it there. After the slots, two squares of the same size: the search,
// which opens every skill there is, to be put into the row by pressing one and then a slot or a number, or by dragging
// it there; and the plus (the owner, 30 November 2026: "add icon + next to search. click on + will pop up a new chat
// session to teach a new skill"). The skill being taught has a slot at once, and a press on it plays its newest try.
// One line of words over the row says what the slot pointed at is, or what the lamp is doing now.
// Its keys: 1 to 9 a slot, E every skill, T the chat (a new one where none is open), Esc closes the list.

import { useEffect, useMemo, useRef, useState } from 'react';
import { Icon } from './lib.tsx';
import { SkillMark } from './marks.tsx';
import { lampsOwn, type Skill } from './lamp/skills.ts';
import { SendToLamp } from './mylamp.tsx';
import { LEARN, store, useStore } from './store.ts';
import './skillrow.css';

type Entry = { key: string; name: string; label: string; title: string; mark?: string; own: boolean; skill: Skill | null };

export function SkillRow({ playing, trying, teaching, onPress, onNew, onTalk, onDownload }: {
  playing: string | null;                   // what the lamp is doing now: a skill's id, or LEARN for the chat's try
  trying: number | null;                    // the open chat's newest try, by its number: the skill being taught
  teaching: boolean;                        // a chat is open
  onPress: (key: string) => void;
  onNew: () => void;                        // the plus: a new chat
  onTalk: () => void;                       // T: the chat there is, or a new one
  onDownload: (skill: Skill) => void;
}) {
  const { own, row } = useStore();
  const entries = useMemo<Entry[]>(() => [
    ...(trying != null ? [{ key: LEARN, name: 'new_skill', label: 'New skill', title: `try ${trying}, as it has learned so far`, mark: 'spark', own: true, skill: null }] : []),
    ...[...own].reverse().map((one) => ({ key: one.id, name: one.name, label: one.label, title: one.title, mark: one.mark, own: true, skill: one })),
    ...lampsOwn().map((one) => ({ key: one.id, name: one.name, label: one.label, title: one.title, mark: one.mark, own: false, skill: one })),
  ], [own, trying]);
  const byKey = useMemo(() => new Map(entries.map((one) => [one.key, one])), [entries]);
  const [pointed, setPointed] = useState<string | null>(null);
  const [all, setAll] = useState(false);
  const [sought, setSought] = useState('');                    // what the list of skills is searched for
  const [held, setHeld] = useState<string | null>(null);       // a skill picked in the list, to be put into a slot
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
  const mine = held ? byKey.get(held)?.skill ?? null : null;
  return (
    <div className="srow" ref={whole}>
      <p className="srow-line" aria-live="polite">{line}</p>
      <div className="srow-slots" role="toolbar" aria-label="Your skills">
        {row.slots.map((key, i) => {
          const one = key ? byKey.get(key) : null;
          return (
            <button key={i} type="button" data-slot={i + 1} data-skill={one?.name ?? ''}
              className={`srow-slot${one ? '' : ' srow-empty'}${one?.key === LEARN ? ' srow-learning' : ''}${one && playing === one.key ? ' srow-on' : ''}${held ? ' srow-taking' : ''}`}
              aria-label={one ? `${i + 1}: ${one.label}${one.key === LEARN ? ', being taught' : ''}` : `${i + 1}: empty`}
              onClick={(event) => { if (held) put(i, held); else if (one) press(one.key); event.currentTarget.blur(); }}
              onPointerEnter={() => setPointed(one?.key ?? null)} onPointerLeave={() => setPointed(null)} onFocus={() => setPointed(one?.key ?? null)} onBlur={() => setPointed(null)}
              onDragOver={(event) => event.preventDefault()}
              onDrop={(event) => { event.preventDefault(); const key = event.dataTransfer.getData('text/plain'); if (byKey.has(key)) put(i, key); }}>
              {one && <SkillMark mark={one.mark} name={`${one.label} ${one.name}`} />}
              {one && <span className="srow-name" aria-hidden="true">{one.label}</span>}
              <small aria-hidden="true">{i + 1}</small>
            </button>
          );
        })}
        <button type="button" className={`srow-slot srow-tool${all ? ' on' : ''}`} aria-haspopup="dialog" aria-expanded={all} aria-label="Your skills (E)"
          title="Your skills (E)" onClick={() => open(!all)}>
          <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" aria-hidden="true">
            <circle cx="10.5" cy="10.5" r="6" /><path d="M15 15l5 5" />
          </svg>
        </button>
        <button type="button" className={`srow-slot srow-tool srow-new${teaching ? ' on' : ''}`} aria-label="Teach a new skill (T)" title="Teach a new skill (T)"
          onClick={(event) => { open(false); onNew(); event.currentTarget.blur(); }}>
          <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" aria-hidden="true">
            <path d="M12 5v14M5 12h14" />
          </svg>
        </button>
      </div>
      {all && (
        <div className="srow-all-skills" role="dialog" aria-label="Your skills">
          <input type="search" className="srow-search" placeholder="Search your skills" aria-label="Search your skills" autoFocus value={sought}
            onChange={(event) => setSought(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && found.length === 1) { event.preventDefault(); hold(found[0].key); }
              else if (event.key === 'Escape') { event.stopPropagation(); open(false); }
            }} />
          <div className="srow-list">
            {/* (one already in the row is greyed, its slot's number beside it; it can still be picked, to move it) */}
            {found.length ? found.map((one) => {
              const slot = row.slots.indexOf(one.key);
              return (
                <button key={one.key} type="button" draggable data-skill={one.name} className={`srow-chip${held === one.key ? ' on' : ''}${slot >= 0 ? ' srow-chip-in' : ''}`}
                  aria-pressed={held === one.key} aria-label={slot >= 0 ? `${one.label}, in slot ${slot + 1}` : undefined}
                  onClick={() => hold(held === one.key ? null : one.key)} onDragStart={(event) => event.dataTransfer.setData('text/plain', one.key)}>
                  <SkillMark mark={one.mark} name={`${one.label} ${one.name}`} size={20} />
                  <span><b>{one.label}</b>{about(one) && <small>{about(one)}</small>}</span>
                  {one.own && one.key !== LEARN && <i className="srow-chip-own" aria-hidden="true">yours</i>}
                  {slot >= 0 && <i className="srow-chip-slot" aria-hidden="true">{slot + 1}</i>}
                </button>
              );
            }) : <span className="srow-none">No skill by that name</span>}
          </div>
          {/* (what else can be done with the one picked: any skill goes out as the recording a real lamp takes; one of the
              player's own can be forgotten, on a second press) */}
          {mine && (
            <div className="srow-more">
              <SendToLamp skill={mine} />
              <button type="button" className="srow-act" onClick={() => onDownload(mine)}><Icon name="download" size={15} /><span>Get its file</span></button>
              {mine.own && (
                <button type="button" className={`srow-act${sure ? ' srow-act-sure' : ''}`}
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
