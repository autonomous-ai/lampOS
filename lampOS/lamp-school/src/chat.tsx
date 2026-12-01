// The chat a skill is taught in, with the lamp. The plus opens a new one (App.tsx). It reads as a session, a
// conversation between the person and the lamp: the person's words in a soft bubble on the right; the lamp's
// plain on the panel with a quiet dot; each try a line of the thread with a dot that breathes while the lamp plays it
// and is green once played, a press on it playing it again; what was kept, a line with its slot. No buttons to choose
// from: the conversation is the way on.

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { AiPicker } from './aipicker.tsx';
import { Refused, api } from './api.ts';
import { Button, Icon, Words } from './lib.tsx';
import { seconds, type Move } from './lamp/moves.ts';
import { wordOf, type Mark, type Skill } from './lamp/skills.ts';
import type { Ai, ChatEvent } from './lamp/wire.ts';
import { SendToLamp } from './mylamp.tsx';
import './chat.css';

export type Line =
  | { kind: 'you'; id: number; text: string }
  | { kind: 'lamp'; id: number; text: string; error?: boolean }
  | { kind: 'try'; id: number; n: number; move: Move }
  | { kind: 'refused'; id: number; problems: string[] }
  | { kind: 'kept'; id: number; n: number; label: string; slot: number; skill: Skill };
export type Kept = { n: number; name: string; label: string; title: string; mark: Mark; move: Move };

export type Chat = {
  /** Nothing said yet in it. */
  fresh: boolean;
  lines: Line[];
  /** The lamp's turn is under way. */
  busy: boolean;
  /** Its words as they come, before the whole of them is there. */
  typing: string;
  /** What it is doing while it has not spoken. */
  doing: string;
  /** The newest try, the skill being taught: none yet, or kept already. */
  trying: { n: number; move: Move } | null;
  send: (text: string) => void;
};

/** One chat, from its first word to its last: a new one each time `key` changes. onTry: a try has come, to be played.
    onKept: a try is kept as a skill, and the slot it went to is answered (0: the row had no place). `ai`: the AI the
    person chose for the lamp to think with (it holds from their next message), or none chosen. */
export function useChat(key: number, onTry: (n: number, move: Move) => void, onKept: (kept: Kept) => number, ai: string | null = null): Chat {
  const [lines, setLines] = useState<Line[]>([]);
  const [busy, setBusy] = useState(false);
  const [typing, setTyping] = useState('');
  const [doing, setDoing] = useState('');
  const [trying, setTrying] = useState<{ n: number; move: Move } | null>(null);
  const chat = useRef<string | null>(null), stop = useRef<AbortController | null>(null), count = useRef(0);
  const tries = useRef(new Map<number, Move>());
  const tried = useRef(onTry), kept = useRef(onKept), using = useRef(ai);
  tried.current = onTry;
  kept.current = onKept;
  using.current = ai;
  // A new chat: the one before it is hung up on (which ends the lamp's turn there), and nothing of it is carried over.
  useEffect(() => {
    setLines([]); setBusy(false); setTyping(''); setDoing(''); setTrying(null);
    chat.current = null;
    tries.current = new Map();
    return () => { stop.current?.abort(); stop.current = null; };
  }, [key]);
  const add = (line: Record<string, unknown>) => setLines((was) => [...was, { ...line, id: (count.current += 1) } as Line]);
  const send = useCallback((said: string) => {
    const text = said.trim();
    if (!text || stop.current) return;
    const mine = new AbortController();
    stop.current = mine;
    add({ kind: 'you', text });
    setBusy(true); setTyping(''); setDoing('');
    const heard = (event: ChatEvent) => {
      if (mine.signal.aborted) return;
      if (event.type === 'delta') setTyping((was) => was + event.text);
      else if (event.type === 'text') { setTyping(''); setDoing(''); add({ kind: 'lamp', text: event.text }); }
      else if (event.type === 'doing') setDoing(event.what);
      else if (event.type === 'attempt') {
        tries.current.set(event.n, event.move);
        setTyping(''); setDoing('');
        // (what its checks changed is the lamp's to say, in its own words, where it changes what is seen: the page
        // puts none of the report under a try)
        add({ kind: 'try', n: event.n, move: event.move });
        setTrying({ n: event.n, move: event.move });
        tried.current(event.n, event.move);
      } else if (event.type === 'refused') add({ kind: 'refused', problems: event.problems });
      else if (event.type === 'kept') {
        const move = tries.current.get(event.n);
        if (!move) return;
        const slot = kept.current({ n: event.n, name: event.name, label: event.label, title: event.title, mark: event.mark, move });
        setTrying(null);
        // (the skill as it was kept, for the line's own "Send to my lamp")
        add({ kind: 'kept', n: event.n, label: event.label, slot,
          skill: { id: `own:try${event.n}`, name: event.name || wordOf(event.label), label: event.label, title: event.title, mark: event.mark, own: true, move } });
      } else if (event.type === 'error') { setTyping(''); add({ kind: 'lamp', text: event.message, error: true }); }
    };
    (async () => {
      try {
        chat.current ??= await api.newChat();
        await api.say(chat.current, text, heard, mine.signal, using.current);
      } catch (error) {
        // (a chat the backend no longer has: the next words begin a new one, in this pane)
        if (error instanceof Refused && error.gone) chat.current = null;
        if (!mine.signal.aborted) add({ kind: 'lamp', text: error instanceof Error && error.message ? error.message : 'The lamp did not answer. Try again in a moment.', error: true });
      } finally {
        if (stop.current === mine) {
          stop.current = null;
          setBusy(false); setTyping(''); setDoing('');
        }
      }
    })();
  }, []);
  return { fresh: lines.length === 0, lines, busy, typing, doing, trying, send };
}

const OPENING = 'What should I learn? Tell me a move or a feeling and I will try it right here.';

/** The chat's pane. playing: the try the lamp is playing now, by its number. onPlay: a try pressed, to be played again.
    ais, ai, onAi: the AIs offered, the one that answers, and another chosen. problem: why no chat can be had now. */
export function ChatPane({ chat, ais, ai, onAi, problem, playing, onPlay, onAway, boxRef, away }: {
  chat: Chat; ais: Ai[]; ai: Ai | null; onAi: (id: string) => void; problem: string;
  playing: number | null; onPlay: (n: number, move: Move) => void; onAway: () => void;
  boxRef: React.RefObject<HTMLTextAreaElement | null>;
  away: boolean;                              // put away: not on the screen, what is written in its box kept
}) {
  const [draft, setDraft] = useState('');
  const thread = useRef<HTMLDivElement>(null), inner = useRef<HTMLDivElement>(null);
  const stuck = useRef(true);
  // (the thread follows what is new unless the reader has scrolled up)
  const toEnd = useCallback(() => { const el = thread.current; if (el) el.scrollTop = el.scrollHeight; }, []);
  useLayoutEffect(() => { if (stuck.current) toEnd(); }, [chat.lines, chat.typing, chat.busy, away, toEnd]);
  useEffect(() => {
    if (!inner.current || typeof ResizeObserver === 'undefined') return undefined;
    const watch = new ResizeObserver(() => { if (stuck.current) toEnd(); });
    watch.observe(inner.current);
    return () => watch.disconnect();
  }, [toEnd]);
  const send = () => {
    if (!draft.trim() || chat.busy) return;
    stuck.current = true;
    chat.send(draft);
    setDraft('');
  };
  const ready = !problem;
  const live = chat.busy && !chat.typing ? chat.doing || 'thinking' : '';
  return (
    <aside className="cpage-panel cpage-chat" aria-label="Teach your lamp a skill" hidden={away}>
      <div className="cpage-chat-head">
        <span className="cpage-who">Your lamp</span>
        {ai && <AiPicker ais={ais} now={ai} onChoose={onAi} />}
        <button type="button" className="icon-button" aria-label="Put the chat away (Esc)" title="Put the chat away (Esc)" onClick={onAway}><Icon name="chevron" size={18} /></button>
      </div>
      <div className="cpage-talk cchat">
        <div className="cpage-thread" ref={thread} aria-live="polite"
          onScroll={() => { const el = thread.current; if (el) stuck.current = el.scrollHeight - el.scrollTop - el.clientHeight < 80; }}>
          <div className="cpage-thread-inner" ref={inner}>
            <div className="msg msg-trainer cchat-robot"><Words text={OPENING} /></div>
            {chat.lines.map((line) => {
              if (line.kind === 'you') return <div key={line.id} className="msg msg-you">{line.text}</div>;
              if (line.kind === 'lamp') return <div key={line.id} className={`msg msg-trainer cchat-robot${line.error ? ' cchat-error' : ''}`}><Words text={line.text} /></div>;
              if (line.kind === 'refused') {
                return <p key={line.id} className="cchat-note">That one would not have worked on a real lamp, so I did not play it. Trying another way.</p>;
              }
              if (line.kind === 'kept') {
                return (
                  <div key={line.id} className="cchat-step cchat-tone-good cchat-kept">
                    <div className="cchat-step-head"><i className="cchat-glyph" aria-hidden="true" />
                      <b>Kept as {line.label}</b>
                      <span className="cchat-since">{line.slot ? `slot ${line.slot}` : 'in your skills (E)'}</span>
                    </div>
                    <SendToLamp skill={line.skill} quiet />
                  </div>
                );
              }
              const on = playing === line.n;
              return (
                <div key={line.id} className={`cchat-step cchat-step-run cchat-tone-${on ? 'run' : 'good'}`} data-try={line.n}>
                  <div className="cchat-step-head"><i className="cchat-glyph" aria-hidden="true" />
                    <b>Try {line.n}</b>
                    <span className="cchat-since">{Math.round(seconds(line.move) * 10) / 10} s</span>
                    <button type="button" className="cchat-play" aria-pressed={on} onClick={() => onPlay(line.n, line.move)}>
                      <Icon name="play" size={13} /><span>{on ? 'Playing' : 'Play'}</span>
                    </button>
                  </div>
                </div>
              );
            })}
            {chat.typing && <div className="msg msg-trainer cchat-robot"><Words text={chat.typing} /></div>}
          </div>
        </div>
        <div className="cpage-say">
          {live && <p className="cchat-live" role="status"><i aria-hidden="true" />{live}</p>}
          {!ready && <div className="banner" role="alert"><Icon name="warn" /><span>{problem}</span></div>}
          <form className="composer" onSubmit={(event) => { event.preventDefault(); send(); }}>
            <textarea ref={boxRef} value={draft} rows={1} maxLength={2000} aria-label="Tell your lamp what to try"
              placeholder={chat.trying ? 'What should change? Or say good lamp' : 'A move or a feeling to try'}
              onChange={(event) => setDraft(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) { event.preventDefault(); send(); }
              }} />
            <Button kind="primary" type="submit" icon="send" disabled={!draft.trim() || chat.busy || !ready}
              aria-label={chat.busy ? 'Your lamp is still answering' : 'Send'} title={chat.busy ? 'Your lamp is still answering' : 'Send (Enter)'} />
          </form>
        </div>
      </div>
    </aside>
  );
}
