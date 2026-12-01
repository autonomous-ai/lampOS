// The AI the lamp thinks with, picked in the chat's head (the owner, 1 December 2026: DeepSeek for free, or bring
// your own login). DeepSeek, free: Lamp School pays for it. One of Claude's models, on the person's own Claude plan:
// the Claude Code signed in on the computer the backend runs on. The name alone is the button ("Opus 5.5", plain);
// its menu says whose each one is. The choice is the player's, kept in their browser (store.ts), and holds from
// their next message: a chat goes on with the new AI in a conversation of its own, told what was said.

import { useEffect, useRef, useState } from 'react';
import { Icon } from './lib.tsx';
import type { Ai } from './lamp/wire.ts';
import './aipicker.css';

/** The AI a chat is answered by: the player's choice where it is offered, else the backend's usual one. */
export function aiOf(ais: Ai[] | undefined, usual: string | undefined, picked: string | null): Ai | null {
  if (!ais?.length) return null;
  return ais.find((one) => one.id === picked) || ais.find((one) => one.id === usual) || ais[0];
}

/** The name in the chat's head, and the menu it opens. Nothing where there is one AI or none: no choice to make. */
export function AiPicker({ ais, now, onChoose }: { ais: Ai[]; now: Ai; onChoose: (id: string) => void }) {
  const [at, setAt] = useState<{ right: number; top?: number; bottom?: number } | null>(null);       // where the menu is: open
  const holder = useRef<HTMLDivElement>(null);
  const open = at !== null;
  // The menu is placed on the window, not in the chat's pane (which is as tall as what is said in it, and cuts off
  // what is past its edge): under the name where there is room for it, over it where there is not.
  const place = () => {
    const box = holder.current?.getBoundingClientRect();
    if (!box) return null;
    const tall = ais.length * 46 + 44, under = window.innerHeight - box.bottom - 12;
    const right = Math.max(8, Math.round(window.innerWidth - box.right));
    return under >= tall || under >= box.top ? { right, top: Math.round(box.bottom + 6) } : { right, bottom: Math.round(window.innerHeight - box.top + 6) };
  };
  // (and it stays by the name while the pane is still coming in, or grows with what is said: opened in the pane's
  // first moment, it would be left where the name was then)
  useEffect(() => {
    if (!open) return undefined;
    let frame = 0;
    const follow = () => {
      const now = place();
      if (now) setAt((was) => (was && was.right === now.right && was.top === now.top && was.bottom === now.bottom ? was : now));
      frame = requestAnimationFrame(follow);
    };
    frame = requestAnimationFrame(follow);
    return () => cancelAnimationFrame(frame);
  });
  useEffect(() => {                                    // (closed by a press elsewhere, Escape, or the window changing)
    if (!open) return undefined;
    const away = (event: Event) => { if (!holder.current?.contains(event.target as Node)) setAt(null); };
    // (Escape closes the menu alone: it is taken before the page's own Escape, which puts the chat away)
    const key = (event: KeyboardEvent) => { if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); setAt(null); } };
    const shut = () => setAt(null);
    document.addEventListener('pointerdown', away);
    document.addEventListener('keydown', key, true);
    window.addEventListener('resize', shut);
    return () => { document.removeEventListener('pointerdown', away); document.removeEventListener('keydown', key, true); window.removeEventListener('resize', shut); };
  }, [open]);
  if (ais.length < 2) return null;
  const toggle = () => setAt(open ? null : place());
  return (
    <div className="aipick" ref={holder}>
      <button type="button" className="aipick-button aipick-plain" aria-haspopup="menu" aria-expanded={open} onClick={toggle}
        aria-label={`The AI: ${now.name}${now.note === 'free' ? ', free' : ''}. Change it`} title="The AI your lamp thinks with">
        <span className="aipick-name">{now.name}</span>
      </button>
      {at && (
        <div className="aipick-list" role="menu" aria-label="The AI your lamp thinks with" style={at}>
          {ais.map((one) => (
            <button key={one.id} type="button" role="menuitemradio" aria-checked={one.id === now.id} className={one.id === now.id ? 'on' : ''}
              onClick={() => { setAt(null); if (one.id !== now.id) onChoose(one.id); }}>
              <b>{one.name}</b><span>{one.note}</span>{one.id === now.id && <Icon name="check" size={14} />}
            </button>
          ))}
          <p className="aipick-fine">It answers from your next message.</p>
        </div>
      )}
    </div>
  );
}
