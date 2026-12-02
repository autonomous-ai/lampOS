// Lamp School's one screen, as the owner asked for it (30 November 2026): the lamp in the middle, on a desk; its moves
// at the foot, as a game keeps its hotbar; a press on a move and the lamp does it; a search that shows every move,
// to drag into the row; and a plus beside it, which opens a new chat to teach a new move.
// The lamp on its desk fills the window (lamp/stage.ts); the row of moves is at the foot (moverow.tsx);
// the plus opens a chat with the lamp (chat.tsx), which tries what it is told right there and keeps what is liked.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { aiOf } from './aipicker.tsx';
import { api } from './api.ts';
import { ChatPane, useChat, type Kept } from './chat.tsx';
import { Icon } from './lib.tsx';
import { TODAY } from './lamp/body.ts';
import { fitted, lampMove, type Motion } from './lamp/motion.ts';
import { lampsOwn, shortName, wordOf, type Move } from './lamp/moves.ts';
import { LampStage } from './lamp/stage.ts';
import type { Health } from './lamp/wire.ts';
import { MoveRow } from './moverow.tsx';
import { LEARN, store, useStore } from './store.ts';

const narrow = () => window.matchMedia('(max-width: 900px)').matches;

export default function App() {
  const { own, sound, ai: picked } = useStore();
  const canvas = useRef<HTMLCanvasElement>(null);
  const stage = useRef<LampStage | null>(null);
  const box = useRef<HTMLTextAreaElement>(null);
  const [up, setUp] = useState(false);                         // the lamp is on its desk
  const [failed, setFailed] = useState('');
  const [playing, setPlaying] = useState<string | null>(null);  // what the lamp is doing now: a move's id, or "try:<n>"
  const [chatKey, setChatKey] = useState(0);                    // which chat this is: none yet at 0
  const [chatOpen, setChatOpen] = useState(false);
  const [unread, setUnread] = useState(false);                  // the lamp said something while the chat was put away
  const [health, setHealth] = useState<Health | null>(null);

  // The lamp, once: drawn on the canvas for as long as the page is open.
  useEffect(() => {
    if (!canvas.current) return undefined;
    let gone = false;
    const one = new LampStage(canvas.current, { onPlaying: (id) => { if (!gone) setPlaying(id); }, onError: (message) => { if (!gone) setFailed(message); } });
    stage.current = one;
    one.setSound(store.get().sound);
    one.load().then(() => { if (!gone) setUp(true); }).catch((error: unknown) => { if (!gone) setFailed(error instanceof Error ? error.message : String(error)); });
    return () => { gone = true; stage.current = null; one.dispose(); };
  }, []);
  useEffect(() => { stage.current?.setSound(sound); }, [sound]);
  useEffect(() => { void api.health().then(setHealth); }, [chatKey]);

  const moves = useMemo(() => new Map<string, Move>([...lampsOwn(), ...own].map((one) => [one.id, one])), [own]);
  // A move played here is played on the lamp beside the page too, where the backend has one (health.lamp: LAMP_SCHOOL_LAMP): the page is its controller.
  const beside = health?.lamp === true;
  const play = useCallback((motion: Motion, id: string) => {
    void stage.current?.play(motion, id);
    if (beside) void api.play(lampMove(fitted(motion, TODAY).motion, id.startsWith('try:') ? 'try' : id)).then((why) => { if (why) console.info('[lamp]', why); });
  }, [beside]);
  const onTry = useCallback((n: number, motion: Motion) => play(motion, `try:${n}`), [play]);
  const onKept = useCallback((kept: Kept): number => {
    const label = shortName(kept.label || kept.name || 'Move');
    return store.keep({ id: `own:${Date.now().toString(36)}`, name: wordOf(kept.name || label), label, title: kept.title || label, mark: kept.mark, own: true,
      motion: kept.motion, made: new Date().toISOString() });
  }, []);
  // The AI the lamp thinks with: the player's choice where the backend offers it, else the backend's usual one. Why no
  // chat can be had now: the one chosen is not ready (not signed in), or the backend is not there.
  const ai = aiOf(health?.ais, health?.ai, picked);
  const problem = ai ? (ai.ready ? '' : ai.why || 'This AI cannot answer just now. Pick another in the menu above.') : health && !health.ready ? health.why || 'The chat is not ready.' : '';
  const chat = useChat(chatKey, onTry, onKept, ai?.id ?? null);
  // (the move being taught has its slot in the row for as long as the chat has a try that is not kept)
  useEffect(() => { store.learning(Boolean(chat.trying)); }, [chat.trying]);
  useEffect(() => { if (!chatOpen && chat.lines.length) setUnread(true); }, [chat.lines.length]);      // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { if (chatOpen) setUnread(false); }, [chatOpen]);

  const press = (key: string) => {
    if (key === LEARN) { if (chat.trying) play(chat.trying.motion, `try:${chat.trying.n}`); return; }
    const move = moves.get(key);
    if (move) play(move.motion, move.id);
  };
  const toBox = () => window.setTimeout(() => box.current?.focus({ preventScroll: true }), 40);
  const newChat = () => { setChatKey((was) => was + 1); setChatOpen(true); toBox(); };
  const talk = () => { if (chatKey === 0) newChat(); else { setChatOpen(true); toBox(); } };
  const away = useCallback(() => { setChatOpen(false); (document.activeElement as HTMLElement | null)?.blur?.(); }, []);
  // (Esc puts the chat away, from its box too)
  useEffect(() => {
    if (!chatOpen) return undefined;
    const key = (event: KeyboardEvent) => { if (event.key === 'Escape' && !event.defaultPrevented) away(); };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, [chatOpen, away]);

  // What the page's panels cover of the world, so that the lamp stands in the middle of what is free: the chat on the
  // right of a wide screen (over the foot of a narrow one), and the row at the foot.
  useEffect(() => {
    const room = () => {
      const small = narrow(), wide = window.innerWidth <= 1180 ? 340 : 400;
      stage.current?.setRoom({ left: 0, top: 0, right: chatOpen && !small ? wide + 32 : 0,
        bottom: chatOpen && small ? Math.min(window.innerHeight * 0.58, 560) : small ? 128 : 150 });
    };
    room();
    window.addEventListener('resize', room);
    return () => window.removeEventListener('resize', room);
  }, [chatOpen, up]);

  // A move as a file the lamp takes (a skill's moves/NAME.json: crates/body/src/moves.rs), fitted to what any
  // lamp takes today (motion.ts fitted). Where that made it smaller, the file's name says how much of its size it kept.
  const download = (move: Move) => {
    const { motion, factor } = fitted(move.motion, TODAY);
    const file = lampMove(motion, move.name);
    const link = document.createElement('a');
    link.href = URL.createObjectURL(new Blob([`${JSON.stringify(file)}\n`], { type: 'application/json' }));
    link.download = `${file.name}${factor < 1 ? `-${Math.max(1, Math.round(factor * 100))}-percent` : ''}.json`;
    link.click();
    window.setTimeout(() => URL.revokeObjectURL(link.href), 2000);
  };

  const trying = chat.trying?.n ?? null;
  const lit = playing?.startsWith('try:') ? (Number(playing.slice(4)) === trying ? LEARN : null) : playing;
  return (
    <div className={`cpage${up ? ' cpage-up' : ''}${chatOpen ? ' cpage-over' : ''}`}>
      <header className="cpage-top">
        <span className="cpage-mark" aria-hidden="true">
          <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
            <path d="M7 20h10M12 20v-3.500L8 11l3.500-5" /><path d="M10 4.200l7.500 2.500-1.800 4.800z" fill="var(--accent)" stroke="var(--accent-strong)" strokeWidth="1.2" />
          </svg>
        </span>
        <div className="cpage-title"><h1>Lamp School</h1></div>
      </header>
      <div className="cpage-right">
        <button type="button" className="c3d-round" aria-pressed={sound} aria-label={sound ? 'Sound is on' : 'Sound is off'} title={sound ? 'Sound is on' : 'Sound is off'}
          onClick={() => store.sound(!sound)}><Icon name={sound ? 'speaker' : 'quiet'} size={20} /></button>
      </div>
      <div className="cpage-world">
        <canvas ref={canvas} tabIndex={-1} aria-label="Your lamp on its desk. Drag to look round." role="img" />
        {failed && <div className="cpage-says" role="alert"><b>The lamp could not be drawn</b>{failed}</div>}
      </div>
      <div className="c3d-dock">
        {up && <span className="c3d-tip"><span className="c3d-tip-keys">Drag to look round · 1 to 9 play a move</span><span className="c3d-tip-touch">Drag to look round · tap a move</span></span>}
        <MoveRow playing={lit} trying={trying} teaching={chatOpen} onPress={press} onNew={newChat} onTalk={talk} onDownload={download} />
      </div>
      {chatKey > 0 && chatOpen && <div className="cpage-veil" aria-hidden="true" onClick={away} />}
      {chatKey > 0 && (
        <ChatPane key={chatKey} chat={chat} ais={health?.ais ?? []} ai={ai} onAi={store.ai} problem={problem} boxRef={box} onAway={away} away={!chatOpen}
          playing={playing?.startsWith('try:') ? Number(playing.slice(4)) : null} onPlay={(n, motion) => play(motion, `try:${n}`)} />
      )}
      {chatKey > 0 && !chatOpen && (
        <button type="button" className="cpage-chat-icon" aria-expanded={false} aria-label="Open the chat (T)" title="Open the chat (T)" onClick={talk}>
          <Icon name="chat" size={20} />{(unread || chat.busy) && <i aria-hidden="true" />}
        </button>
      )}
    </div>
  );
}
