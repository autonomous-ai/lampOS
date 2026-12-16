// The lamp's corner, on the lamp-only view: a slim log strip (what the lamp heard, what it said, what touched it, what an agent asked of it)
// that keeps a few lines and fades the old ones, and, when the page was started with the camera, a small tile with the lamp's own newest picture.
// Plain DOM in the view's corner; it sends nothing but the camera ask the "What the lamp sees" panel already sends. The wording and the fading are
// pure functions (below), so the tests run them with no page.

// Events that say nothing a person reads (or arrive many times a second): not shown.
const QUIET = new Set(['body.state', 'time', 'lease', 'done', 'light.shows.pixels', 'light.shows', 'speaker.stream']);

/** The pairing line of the app templates (docs/develop.md, sdk/GUIDE.md): the code and the lamp's pin are the ones the lamp shows. */
export const PAIR_LINE = 'lamp pair 12345678 --pin 3f9a… --host lamp-xxxx.local';

/** The pairing hint for this page's lamp, `{ lead, line }`: a virtual lamp with its own door (`/try.json`'s `doorPort`) says its own host and
 *  port, as "add a computer" prints them (a program reaches the door on this computer's loopback); any other lamp, the app templates' line. */
export function pairHint(table) {
  const port = Number(table?.doorPort);
  if (Number.isInteger(port) && port > 0 && port < 65536) {
    return { lead: 'No program paired yet? Press "add a computer" for a code and a pin, then in its folder:', line: `lamp pair CODE --pin PIN --host 127.0.0.1 --port ${port}` };
  }
  return { lead: 'No app paired yet? In its folder, with the code and pin the lamp shows:', line: PAIR_LINE };
}

/** What a code from "add a computer" gives, said next to it: its grants (the twin's answer), and how to ask for the camera, the microphone or the
 *  speaker, which a code from the page never gives (a terminal's `pair --grants`, as with a real lamp's app). */
export function grantsNote(grants) {
  const names = String(grants ?? '').split(',').map((name) => name.trim()).filter(Boolean);
  const gives = names.length ? `It gives ${names.join(', ')}.` : 'It gives the default grants.';
  return `${gives} No camera, microphone or speaker: for those, in a terminal, the launcher that started this lamp: pair --grants body,light,camera (tools/virtual-lamp-docker.sh or tools/virtual-lamp.sh).`;
}

const clip = (text, size = 90) => (text.length > size ? `${text.slice(0, size - 1)}…` : text);

/** A message from the twin's link (`twin-message`) in a plain line: `{ kind, text }`, or null when it is not for the strip. */
export function wordsOf(message) {
  if (!message || typeof message !== 'object') return null;
  if (message.type === 'result') return { kind: message.ok ? 'ok' : 'no', text: clip(`${message.call}: ${message.answer ?? (message.ok ? 'done' : 'no answer')}`) };
  if (message.type !== 'event') return null;
  const frame = message.frame ?? {};
  if (QUIET.has(message.event)) return null;
  if (message.event === 'lamp.said') return frame.text ? { kind: 'said', text: clip(`said: ${frame.text}`) } : null;
  if (message.event === 'phrase.heard') return frame.phrase ? { kind: 'heard', text: clip(`heard: "${frame.phrase}"`) } : null;
  if (message.event === 'touch') return { kind: 'ev', text: `touched${frame.kind ? `: ${frame.kind}` : ''}` };
  if (message.event === 'button') return { kind: 'ev', text: `button${frame.press ? `: ${frame.press}` : ''}` };
  return { kind: 'ev', text: clip(message.event) };
}

/** The lines to draw now, newest first, at most `max`, each with an opacity: full for `fadeFrom` ms, then fading to nothing by `gone` ms. */
export function visible(lines, now, { max = 5, fadeFrom = 10_000, gone = 30_000 } = {}) {
  return lines
    .map((line) => ({ ...line, age: now - line.at }))
    .filter((line) => line.age < gone)
    .sort((a, b) => a.at - b.at)
    .reverse()
    .slice(0, max)
    .map((line) => ({ kind: line.kind, text: line.text, opacity: line.age <= fadeFrom ? 1 : Math.max(0, 1 - (line.age - fadeFrom) / (gone - fadeFrom)) }));
}

const STYLE = `
  #lampcorner { position: absolute; right: 10px; bottom: 10px; width: min(300px, 46%); z-index: 20; font: 12px/1.35 system-ui, sans-serif; color: #e9e4dc; pointer-events: none; display: flex; flex-direction: column; align-items: flex-end; gap: 6px; }
  #lampcorner > * { pointer-events: auto; }
  #lampcorner .bar { display: flex; gap: 6px; }
  #lampcorner button { background: rgba(20,22,30,.72); color: #cfc8bd; border: 1px solid rgba(255,255,255,.14); border-radius: 8px; font: 11px system-ui, sans-serif; padding: 3px 8px; cursor: pointer; }
  #lampcorner button:hover, #lampcorner button:focus-visible { color: #fff; }
  #lampcorner img { display: block; width: 100%; max-height: 190px; object-fit: cover; border-radius: 8px; border: 1px solid rgba(255,255,255,.14); background: #111; }
  #lampcorner .lines { width: 100%; background: rgba(14,16,24,.55); border-radius: 8px; padding: 4px 8px; min-height: 1.35em; }
  #lampcorner .line { transition: opacity .6s; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  #lampcorner .line.said { color: #ffd9a8; } #lampcorner .line.heard { color: #bfe6ff; } #lampcorner .line.agent { color: #c9f0b8; } #lampcorner .line.no { color: #ff9a8a; }
  #lampcorner [hidden] { display: none !important; }
  #lampcorner.shut .lines, #lampcorner.shut img { display: none; }
  #lampcorner .pair { width: 100%; font-size: 11px; color: #b9b2a6; background: rgba(14,16,24,.55); border-radius: 8px; padding: 4px 8px; }
  #lampcorner .pair code { display: block; margin-top: 2px; color: #ffe2b8; font: 11px ui-monospace, monospace; white-space: normal; word-break: break-all; user-select: all; }
  #lampcorner .note { font-size: 11px; color: #b9b2a6; }
`;

/** Builds the corner in `view` (the element the canvas is in). `table` is the try-it table (`/try.json`: `camera` says the picture may show).
 *  `ask()` fetches the camera's newest picture as `{ blob }` or `{ reason }`; the strip is fed by `add(kind, text)` and by `twin-message`. */
export function createCorner({ view, table, ask, doc = globalThis.document, win = globalThis, now = () => Date.now() }) {
  if (!view || !table) return null;
  const style = Object.assign(doc.createElement('style'), { textContent: STYLE });
  doc.head.append(style);
  const root = Object.assign(doc.createElement('div'), { id: 'lampcorner' });
  const img = Object.assign(doc.createElement('img'), { alt: "what the lamp's camera sees", hidden: true }); // (put in the corner only with the camera)
  const note = Object.assign(doc.createElement('div'), { className: 'note', hidden: true });
  const list = Object.assign(doc.createElement('div'), { className: 'lines', role: 'log', ariaLive: 'polite' });
  const pair = Object.assign(doc.createElement('div'), { className: 'pair' });
  const hint = pairHint(table);
  pair.append(hint.lead, Object.assign(doc.createElement('code'), { textContent: hint.line }));
  const bar = Object.assign(doc.createElement('div'), { className: 'bar' });
  const shut = Object.assign(doc.createElement('button'), { type: 'button', textContent: 'log ▾', title: 'Fold the corner away or open it' });
  const cam = table.camera ? Object.assign(doc.createElement('button'), { type: 'button', textContent: 'camera', title: "Show the lamp's own newest picture (asking lights the lamp's camera mark)" }) : null;
  const addBtn = table.addComputer ? Object.assign(doc.createElement('button'), { type: 'button', textContent: 'add a computer', title: 'Make a pairing code, the same as the app does for a real lamp: for a program of yours on this computer' }) : null;
  bar.append(...(cam ? [cam] : []), ...(addBtn ? [addBtn] : []), shut);
  root.append(...(cam ? [img] : []), note, pair, list, bar);
  view.append(root);

  // "Add a computer": the code is asked of the twin, comes back to THIS page only, shows here for the five minutes it lives and is then gone. It is not put in the log strip.
  const codeBox = Object.assign(doc.createElement('div'), { className: 'pair', hidden: true });
  const codeLine = Object.assign(doc.createElement('code'), { textContent: '' });
  const codeNote = Object.assign(doc.createElement('div'), { className: 'note' });
  const codeGrants = Object.assign(doc.createElement('div'), { className: 'note', hidden: true });
  codeBox.append(codeLine, codeNote, codeGrants);
  root.insertBefore(codeBox, pair);
  let codeTimer = null;
  const clearCode = () => { clearInterval(codeTimer); codeTimer = null; codeLine.textContent = ''; codeGrants.hidden = true; codeBox.hidden = true; };
  win.addEventListener('twin-pairing', (event) => {
    const { line, error, valid_ms: valid, grants } = event.detail ?? {};
    clearCode();
    codeBox.hidden = false;
    if (!line) { codeNote.textContent = error ?? 'no code'; return; }
    const until = now() + (Number(valid) || 300_000);
    codeLine.textContent = line;
    codeGrants.textContent = grantsNote(grants); codeGrants.hidden = false;
    const tick = () => { const left = until - now(); if (left <= 0) return clearCode(); codeNote.textContent = `the same command as for a real lamp; run it where your program is (${Math.ceil(left / 60000)} min left, once)`; };
    tick(); codeTimer = setInterval(tick, 5000);
  });
  if (addBtn) addBtn.addEventListener('click', () => {
    codeBox.hidden = false; codeLine.textContent = ''; codeNote.textContent = 'asking the lamp…';
    win.twinSend?.({ type: 'add_computer' });
    // (an answer that never comes is said, not left as "asking")
    const asked = codeNote.textContent;
    setTimeout(() => { if (codeNote.textContent === asked && !codeLine.textContent) codeNote.textContent = 'no answer from the lamp: press again'; }, 6000);
  });

  const lines = [];
  list.hidden = true;
  const draw = () => {
    const shown = visible(lines, now());
    list.replaceChildren(...shown.map((line) => Object.assign(doc.createElement('div'), { className: `line ${line.kind}`, textContent: line.text, style: `opacity:${line.opacity.toFixed(2)}` })));
    list.hidden = shown.length === 0;
    pair.hidden = lines.length > 0;   // the pairing line shows until the lamp has anything to log (nothing has talked to it)
  };
  const add = (kind, text) => { lines.push({ kind, text, at: now() }); if (lines.length > 40) lines.splice(0, lines.length - 40); draw(); };
  const heard = (event) => { const words = wordsOf(event.detail); if (words) add(words.kind, words.text); };
  win.addEventListener('twin-message', heard);
  win.addEventListener('twin-agent', (event) => { const text = String(event.detail?.text ?? '').trim(); if (text) add('agent', clip(text)); });
  const fade = setInterval(() => { if (lines.length) draw(); }, 2000);

  shut.addEventListener('click', () => { const folded = root.classList.toggle('shut'); shut.textContent = folded ? 'log ▸' : 'log ▾'; });
  let timer = null;
  if (cam) {
    const look = async () => {
      const got = await ask().catch(() => ({ reason: 'no answer' }));
      // 'camera off' while this ask was away: the picture stays off.
      if (!timer) return;
      if (got?.blob) { const old = img.src; img.src = URL.createObjectURL(got.blob); if (old.startsWith('blob:')) URL.revokeObjectURL(old); img.hidden = false; note.hidden = true; }
      else { img.hidden = true; note.hidden = false; note.textContent = got?.reason ?? 'no picture'; }
    };
    cam.addEventListener('click', () => {
      if (timer) { clearInterval(timer); timer = null; img.hidden = true; note.hidden = true; cam.textContent = 'camera'; return; }
      cam.textContent = 'camera off';
      timer = setInterval(look, 1000);
      look();
    });
  }
  win.twinCorner = { add };
  return { root, add, stop() { clearCode(); clearInterval(fade); if (timer) clearInterval(timer); timer = null; root.remove(); style.remove(); } };
}
