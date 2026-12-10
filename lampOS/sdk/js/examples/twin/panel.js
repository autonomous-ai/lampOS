// The try-it panel (served only with --stim-dir), drawn from the table in controls.js (the server sends it as
// /try.json): one row per SDK call (a button and its fields), one row per thing that happens in the room, and the
// lamp's own events. Nothing here is written per feature: a new SDK call is a new entry in controls.js.
const send = (message) => window.twinSend?.(message);
let counter = 0;
let movesAllowed = false;
// On a real lamp, the one yes to "this moves the real lamp" per page load (a row that moves the body, or a joint slider); the
// server holds every move until it has been told.
const movesOk = () => {
  if (table.mode !== 'real' || movesAllowed) return true;
  if (!window.confirm('This moves the real lamp. Go on?')) return false;
  movesAllowed = true;
  send({ type: 'moves_ok' });
  return true;
};
// The row each press came from, for a picture it asks to show (answered to this page only, under that row).
const rowOf = new Map();
const el = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  for (const child of children) node.append(child);
  return node;
};
document.head.append(el('style', { textContent: `
  :is(#panel, #tryit) { margin-top: 10px; font-size: 13px; }
  :is(#panel, #tryit) h2 { font-size: 13px; margin: 12px 0 6px; color: var(--soft); text-transform: uppercase; letter-spacing: .04em; }
  :is(#panel, #tryit) h3 { font-size: 12px; margin: 8px 0 2px; color: var(--soft); font-weight: 600; }
  /* A row in a column of about 170 px: its button first, its inputs under it at the column's width, its marks under those; every label wraps. */
  :is(#panel, #tryit) .row { display: flex; flex-direction: column; gap: 4px; margin: 8px 0; align-items: stretch; }
  :is(#panel, #tryit) .row > button { text-align: left; white-space: normal; overflow-wrap: anywhere; height: auto; }
  :is(#panel, #tryit) .fields { display: flex; flex-direction: column; gap: 4px; }
  :is(#panel, #tryit) .row label { display: flex; flex-direction: column; gap: 2px; align-items: stretch; color: var(--soft); overflow-wrap: anywhere; }
  :is(#panel, #tryit) button { cursor: pointer; }
  :is(#panel, #tryit) input[type=text], :is(#panel, #tryit) select { width: 100%; min-width: 0; }
  :is(#panel, #tryit) input[type=number] { width: 100%; min-width: 0; }
  :is(#panel, #tryit) .marks { display: flex; flex-wrap: wrap; gap: 4px; align-items: center; }
  :is(#panel, #tryit) .marks .note { flex: 1 1 80px; min-width: 0; }
  :is(#panel, #tryit) .mark { font-size: 11px; padding: 1px 6px; opacity: .7; } :is(#panel, #tryit) .on-pass { background: #2e7d32; color: #fff; opacity: 1; } :is(#panel, #tryit) .on-fail { background: #c62828; color: #fff; opacity: 1; }
  :is(#panel, #tryit) .note { font-size: 11px; }
  :is(#panel, #tryit) .world button { border-style: dashed; }
  :is(#panel, #tryit) .why { font-size: 11px; color: #b26a00; overflow-wrap: anywhere; }
  :is(#panel, #tryit) button:disabled { opacity: .5; cursor: not-allowed; }
  #realbanner { grid-column: 1 / -1; position: sticky; top: 0; z-index: 10; background: #b71c1c; color: #fff; padding: 6px 10px; font: 600 13px system-ui, sans-serif; display: flex; gap: 10px; align-items: center; flex-wrap: wrap; }
  #realbanner small { font-weight: 400; flex-basis: 100%; }
  #realbanner button { background: #fff; color: #b71c1c; border: 0; border-radius: 4px; padding: 4px 12px; font-weight: 700; cursor: pointer; }
  :is(#panel, #tryit) .hint { font-size: 11px; color: var(--soft); overflow-wrap: anywhere; }
  :is(#panel, #tryit) img.shot { width: 100%; max-width: 100%; height: auto; border-radius: 6px; border: 1px solid var(--line); }
  #events { height: 40vh; min-height: 160px; overflow-y: auto; overflow-x: hidden; font: 12px/1.35 ui-monospace, monospace; border: 1px solid var(--line); border-radius: 6px; padding: 6px; white-space: pre-wrap; overflow-wrap: anywhere; }
  #col-log h2 { font-size: 13px; margin: 12px 0 6px; color: var(--soft); text-transform: uppercase; letter-spacing: .04em; }
  #events .ok { color: var(--accent); } #events .no { color: #d9534f; } #events .ev { color: var(--soft); }
` }));

// The lamp's own names and the table of buttons, from the server.
const table = await (await fetch(`/try.json${location.search}`)).json();
// The plain page: a virtual lamp shows the few buttons a team needs; the checklist is a closed fold; STOP stays only on a real lamp.
const plain = table.mode !== 'real';
if (plain) document.body.classList.add('plain');
// The checklist (checklist.js, asked for with the page's own query: the token), kept in this origin's localStorage.
const { keyFor, openChecklist, exportChecklist, rowsOf, tickable } = await import(`/checklist.js${location.search}`);
const rows = rowsOf(table);
const checklist = openChecklist({ storage: (() => { try { return window.localStorage; } catch { return null; } })(), key: keyFor(table.lamp.id, table.mode), rowIds: tickable(rows) });
const ticked = el('span', { id: 'ticked' });
const refresh = [];
const showCount = () => { const { ticked: n, of } = checklist.count(); ticked.textContent = `${n} of ${of} ticked`; };

// One input for a field, with its limits and default.
function input(field) {
  if (field.type === 'select') {
    const node = el('select');
    for (const option of field.options) node.append(el('option', { value: option, textContent: option === '' ? '(none)' : option }));
    node.value = field.default ?? field.options[0];
    return node;
  }
  if (field.type === 'number') return el('input', { type: 'number', min: field.min, max: field.max, value: field.default ?? field.min, step: field.integer ? 1 : 'any' });
  return el('input', { type: 'text', value: field.default ?? '' });
}

// The checklist's controls of one row: PASS, FAIL (pressing the one set clears it) and a note.
function marks(id) {
  const pass = el('button', { textContent: 'PASS', className: 'mark' });
  const fail = el('button', { textContent: 'FAIL', className: 'mark' });
  const note = el('input', { type: 'text', placeholder: 'note', className: 'note', maxLength: 500 });
  const draw = () => {
    const mark = checklist.get(id);
    pass.className = `mark${mark?.result === 'pass' ? ' on-pass' : ''}`;
    fail.className = `mark${mark?.result === 'fail' ? ' on-fail' : ''}`;
    note.value = mark?.note ?? '';
    showCount();
  };
  const set = (result) => { checklist.set(id, { result: checklist.get(id)?.result === result ? null : result, note: note.value }); draw(); };
  pass.onclick = () => set('pass');
  fail.onclick = () => set('fail');
  note.onchange = () => { checklist.set(id, { result: checklist.get(id)?.result ?? null, note: note.value }); draw(); };
  refresh.push(draw);
  draw();
  return [pass, fail, note];
}

// The download of the record: JSON and a markdown table, made here from the rows and the marks, nothing else.
function download(name, type, text) {
  const link = el('a', { href: URL.createObjectURL(new Blob([text], { type })), download: name });
  // In the document while it is clicked: some browsers ignore a click on a link that is not.
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}
const exportBar = el('div', { className: 'row' }, ticked,
  el('button', { textContent: 'Export JSON', onclick: () => download('try-checklist.json', 'application/json', exportChecklist({ lamp: table.lamp, mode: table.mode, rows, marks: checklist.marks() }).json) }),
  el('button', { textContent: 'Export table', onclick: () => download('try-checklist.md', 'text/markdown', exportChecklist({ lamp: table.lamp, mode: table.mode, rows, marks: checklist.marks() }).markdown) }),
  el('button', { textContent: 'Clear ticks', onclick: () => { if (window.confirm('Clear every tick and note for this lamp?')) { checklist.clear(); refresh.forEach((draw) => draw()); } } }));

// The plain page's buttons: id -> the fields it shows (the others keep their defaults), and a plain label.
const PLAIN = { gesture: ['name'], express: ['feeling'], look: ['yaw', 'pitch'], light: ['colour', 'level'], say: ['text'], volume_to: ['to'], hear: ['text'], touch: ['kind'] };
const PLAIN_LABEL = { gesture: 'Play a gesture', express: 'Show a feeling', look: 'Look here', light: 'Light the lamp', say: 'Say this', volume_to: 'Set the volume', arrive: 'A person walks in', leave: 'The person leaves', hear: 'The lamp hears this', touch: 'Touch the lamp' };
// A row: the fields (named), then the button, which sends the entry's id and the values.
function row(entry, kind, simple = false) {
  const inputs = entry.fields.map((field) => [field, input(field)]);
  const values = () => Object.fromEntries(inputs.map(([field, node]) => [field.name, field.type === 'number' ? Number(node.value) : node.value]));
  const shown = simple ? (PLAIN[entry.id] ?? null) : null;
  const fields = el('div', { className: 'fields' }, ...inputs.filter(([field]) => !shown || shown.includes(field.name)).map(([field, node]) => (field.type === 'text' ? el('label', {}, field.label ?? field.name, node) : el('label', {}, field.label ?? field.name, node))));
  const node = el('div', { className: 'row' });
  const children = [el('button', {
    textContent: simple ? (PLAIN_LABEL[entry.id] ?? entry.label) : entry.label,
    disabled: Boolean(entry.disabled),
    onclick: () => {
      // A row that moves the body asks once per page load on a real lamp.
      if (entry.moves && !movesOk()) return;
      rowOf.set(counter + 1, node);
      send({ type: kind, id: ++counter, name: entry.id, args: values() });
    },
  }), ...(inputs.length ? [fields] : [])];
  // What the row does that its label does not say, under it (textContent: never markup).
  if (!simple && typeof entry.hint === 'string') children.push(el('div', { className: 'hint', textContent: entry.hint }));
  // A row the lamp or the run cannot do: drawn, off, with its reason, and no PASS/FAIL (it is n/a in the export).
  if (entry.disabled) {
    node.append(...children, el('div', { className: 'why', textContent: `n/a: ${entry.disabled}` }));
    return node;
  }
  if (simple) { node.append(...children); return node; }
  node.append(...children, el('div', { className: 'marks' }, ...marks(`${kind === 'stim' ? 'stim' : 'call'}:${entry.id}`)));
  return node;
}

// The entries of one list, under a small heading for each group in the order they first appear.
function section(entries, kind) {
  const nodes = [];
  let group;
  for (const entry of entries) {
    if (entry.group !== group) { group = entry.group; nodes.push(el('h3', { textContent: group })); }
    nodes.push(row(entry, kind));
  }
  return nodes;
}

const events = el('div', { id: 'events' });
const say = (cls, text) => {
  const into = plain && cls === 'ev' ? document.getElementById('rawlog') : events;
  if (into !== events) { into.prepend(el('div', { className: cls, textContent: `${new Date().toLocaleTimeString()} ${text}` })); while (into.childElementCount > 200) into.lastElementChild.remove(); return; }
  events.prepend(el('div', { className: cls, textContent: `${new Date().toLocaleTimeString()} ${text}` }));
  while (events.childElementCount > 200) events.lastElementChild.remove();
};

// On a real lamp a strip that stays on every load: whose lamp this is, what it granted, and a STOP that is always there.
if (table.mode === 'real') {
  // The banner is a row of its own above the three columns (index.html: body.real).
  document.body.classList.add('real');
  document.body.prepend(el('div', { id: 'realbanner' },
    `REAL LAMP: ${table.lamp.name || table.lamp.id} (${table.lamp.id}) at ${table.host}`,
    el('button', { id: 'realstop', textContent: 'STOP', onclick: () => send({ type: 'call', id: ++counter, name: 'stop', args: {} }) }),
    el('small', { textContent: `granted: ${(table.grants ?? []).join(', ') || 'nothing'}` })));
}

// The columns of the try-it page (index.html's body.try): the view, then the events with the camera and the twin's log, then the buttons.
document.body.classList.add('try');
const side = document.getElementById('side');
const logColumn = el('aside', { id: 'col-log' });
side.before(logColumn);

const panel = el('section', { id: 'panel' },
  el('h2', { textContent: 'The lamp, through the SDK' }),
  el('p', { className: 'sub', textContent: `Checklist for ${table.lamp.name || table.lamp.id} (${table.mode}): PASS or FAIL each row, add a note, then export. Ticks stay in this browser for this lamp; the export is the record.` }),
  exportBar,
  ...section(table.controls, 'call'),
  el('div', { className: 'world' },
    el('h2', { textContent: 'The room (not the SDK)' }),
    el('p', { className: 'sub', textContent: 'The room starts empty. The lamp calls someone an arrival only after 5 s with nobody there.' }),
    ...section(table.stimuli, 'stim')),
);
// The events, the camera and the twin's own log in the middle column.
logColumn.append(
  el('h2', { textContent: 'What the lamp says' }),
  el('p', { className: 'sub', textContent: table.camera || table.microphone
    ? `${[table.camera && 'Camera', table.microphone && 'Microphone'].filter(Boolean).join(' and ')} ON for this run${['localhost', '127.0.0.1', '[::1]'].includes(location.hostname) ? '.' : ': the page can show the room to anyone on your network with this link (plain HTTP).'} The lamp sees the room only while it stands up (press a gesture first); folded down its picture is black.`
    : 'Camera and microphone are off: the lamp sees and hears only what the buttons make. The log shows each line the lamp says out loud (lamp.said, the speech grant).' }),
  events,
  ...(plain ? [] : [document.getElementById('sees'), document.getElementById('log')].filter(Boolean)),
);
// The plain page: the raw lines, what the lamp sees and the twin's log sit in one closed fold.
const rawLog = el('div', { id: 'rawlog' });
if (plain) {
  const logFold = el('details', {}, el('summary', { textContent: 'Log' }), rawLog, ...[document.getElementById('sees'), document.getElementById('log')].filter(Boolean));
  logColumn.append(logFold);
}
// The buttons first in the right-hand column, the joint sliders (still there) folded away below them.
const joints = document.getElementById('joints');
const fold = el('details', {}, el('summary', { textContent: 'Joints (drag a slider to move the body)' }));
joints.before(panel);
panel.after(fold);
fold.append(joints);
if (plain) {
  // The few buttons a team needs, plain labels, no marks; the whole checklist is one closed fold (open it with ?dev=all).
  const ids = (list, kind) => list.filter((entry) => (kind === 'call' ? ['gesture', 'express', 'look', 'light', 'say', 'volume_to'] : ['arrive', 'leave', 'hear', 'touch']).includes(entry.id) && !entry.disabled);
  const tryit = el('section', { id: 'tryit' },
    el('h2', { textContent: 'Try it' }),
    ...ids(table.controls, 'call').map((entry) => row(entry, 'call', true)),
    el('div', { className: 'world' }, el('h2', { textContent: 'The room' }), ...ids(table.stimuli, 'stim').map((entry) => row(entry, 'stim', true))));
  const checklistFold = el('details', { open: new URLSearchParams(location.search).get('dev') === 'all' }, el('summary', { textContent: 'Test checklist' }));
  panel.before(tryit);
  tryit.after(checklistFold);
  checklistFold.append(panel);
}
// A slider drag asks the same yes first on a real lamp (in the capture phase, before the slider's own handler sends it): a
// refused drag puts the slider back, an accepted one is sent by the drag that follows.
for (const type of ['input', 'change']) {
  joints.addEventListener(type, (event) => {
    if (table.mode !== 'real' || movesAllowed) return;
    event.stopPropagation();
    // Only the `input` asks; the `change` that ends the same drag finds the slider already put back.
    if (event.type === 'input' && !movesOk() && event.target instanceof HTMLInputElement) event.target.value = event.target.defaultValue;
  }, true);
}

// A picture the lamp gave for a press: under its row, replacing the last, in memory only (a blob URL), never logged.
function showPicture({ id, jpeg }) {
  const node = rowOf.get(id);
  if (!node || typeof jpeg !== 'string') return;
  let image = node.querySelector('img.shot');
  if (!image) { image = el('img', { className: 'shot', alt: 'what the lamp sent' }); node.append(image); }
  const bytes = Uint8Array.from(atob(jpeg), (c) => c.charCodeAt(0));
  const old = image.src;
  image.src = URL.createObjectURL(new Blob([bytes], { type: 'image/jpeg' }));
  if (old.startsWith('blob:')) URL.revokeObjectURL(old);
}

// Sound (F3, "Hear the lamp in this page"): starts on and is never remembered; the first click, tap or key anywhere (or the button) makes the
// page's one AudioContext (a browser needs one before any sound), plays a 100 ms test blip and tells the server. What it plays is made by this
// app: a hum that is a stand-in, a clip's own audio, and the lamp's own words spoken by the browser's voice. A reconnect of an unlocked page
// puts it back to off.
const hearing = (() => {
  const available = table.mode !== 'real';
  // Sound starts ON. A browser lets a page make sound only after a click or a key, so until the first one anywhere in the page the button says so
  // (`unlocked` false) and nothing is played or spoken; the first click or key anywhere then does what pressing the button does.
  let on = available;
  let unlocked = false;
  let context = null;
  let language = 'en';
  const button = el('button', { id: 'hear', disabled: !available });
  // The lamp's own voice (lamp.say -> the real voice -> the relay's speech) plays in this page whenever the page is the lamp's speaker (audio.js:
  // speaker-only, or a started microphone); then the browser's own voice stays quiet, so a line is spoken once, by one of the two. Where there is
  // no page audio to attach (no voice key, or not started with --page-audio) the lamp has no voice of its own here and this browser speaks its lines.
  let lampVoice = false; // a real voice runs behind the page's speaker (the twin says so with `page_audio`); without one the lamp has none to play here
  window.addEventListener('twin-message', (event) => { const d = event.detail; if (d?.type !== 'page_audio') return; if (typeof d.voice === 'boolean') lampVoice = d.voice; queueMicrotask(draw); });  // redrawn after audio.js has taken a refusal too
  window.twinSend?.({ type: 'page_audio', ask: true }); // the panel may load after the twin's first word: ask again, the answer says whether a voice runs
  window.addEventListener('twin-open', () => window.twinSend?.({ type: 'page_audio', ask: true }));
  const lampPlays = () => lampVoice && Boolean(window.twinAudio) && (window.twinAudio.speakerOnly?.() === true || ['listening', 'muted'].includes(window.twinAudio.state?.()));
  const note = el('div', { className: 'hint', textContent: available
    ? "The lamp's own voice plays here when it has one; with no voice key this browser speaks its lines. The microphone is never played."
    : 'A real lamp speaks through its own speaker.' });
  const draw = () => { button.textContent = available ? `Sound: ${on ? (unlocked ? `on (${lampPlays() ? "the lamp's own voice" : "this browser's voice, no lamp voice here"})` : 'on, click anywhere to hear the lamp') : 'off'}` : 'Hear the lamp in this page: a real lamp speaks through its own speaker'; };
  const set = (value) => { on = value && available; if (!on) window.speechSynthesis?.cancel(); draw(); };
  const blip = () => {
    const oscillator = context.createOscillator();
    const gain = context.createGain();
    gain.gain.value = 0.03;
    oscillator.frequency.value = 880;
    oscillator.connect(gain).connect(context.destination);
    oscillator.start();
    oscillator.stop(context.currentTime + 0.1);
  };
  // What pressing the button on does (and what the first click, tap or key anywhere does): the audio context runs, the page speaks once silently so a
  // phone's browser lets it speak later, and the page becomes the lamp's speaker (no microphone, no prompt) where a real voice runs behind it.
  // Each start or Off takes a number; a slower start gives way to a later Off. Says whether it worked: the page says "on" only when the browser
  // really started its audio.
  let turn = 0;
  const enable = async () => {
    const mine = ++turn;
    unlocked = true; // set at once: a second gesture while this runs does not start it again
    try {
      const Context = window.AudioContext ?? window.webkitAudioContext;
      if (!Context) throw new Error('this browser has no audio');
      context ??= new Context();
      await context.resume();
      if (context.state !== 'running') throw new Error('the browser did not start the audio; tap or press a key once more');
      blip();
      if (typeof window.SpeechSynthesisUtterance === 'function' && window.speechSynthesis) {
        const unlock = new window.SpeechSynthesisUtterance(' ');
        unlock.volume = 0;
        window.speechSynthesis.speak(unlock);
      }
    } catch (error) {
      if (mine === turn) { unlocked = false; say('no', `no sound in this page: ${error?.message ?? error}`); draw(); }
      return false;
    }
    if (mine !== turn) return false;
    if (lampVoice && window.twinAudio?.speaker) {
      const attached = await window.twinAudio.speaker();
      if (!attached.ok && !attached.cancelled) say('no', `the lamp's voice cannot play in this page: ${attached.why}; this browser's voice is used`);
      if (mine !== turn) { if (window.twinAudio.speakerOnly?.() && window.twinAudio.state?.() === 'off') window.twinAudio.stop(); return false; } // an Off came in meanwhile
    }
    set(true);
    send({ type: 'hear', on: true });
    return true;
  };
  button.onclick = async () => {
    if (!available) return;
    if (on && unlocked) {
      // Off ends the page's place as the lamp's speaker too (page_audio off), so its voice stops here and another page can ask for the audio; a started microphone stays.
      turn += 1;
      if (window.twinAudio?.speakerOnly?.() && window.twinAudio.state?.() === 'off') window.twinAudio.stop();
      window.twinAudio?.cancelSpeaker?.(); // one still starting must not take the lamp's voice after this Off
      unlocked = false; set(false); send({ type: 'hear', on: false }); return;
    }
    on = true;
    await enable();
  };
  // The first click, tap or key anywhere in the page unlocks the sound that starts on (the button itself does it in its own click). A touch's
  // `pointerdown` is not a user activation (the spec counts `pointerup` for touch and pen, and a mouse press counts at `pointerdown`, so `pointerup`
  // covers all three); Escape is not one either and is left alone. The listeners stay until the browser really started its audio.
  if (available) {
    const first = async (event) => {
      if (event.target === button || (event.type === 'keydown' && event.key === 'Escape')) return;
      if (!on || unlocked) return;
      if (await enable()) {
        window.removeEventListener('pointerup', first, true);
        window.removeEventListener('keydown', first, true);
      }
    };
    window.addEventListener('pointerup', first, true);
    window.addEventListener('keydown', first, true);
  }
  draw();
  return {
    node: el('div', { className: 'row', id: 'hear-box' }, button, note),
    get on() { return on; },
    // Before the first unlock the server was never told yes, so a (re)connect has nothing to turn off: the sound that starts on stays on.
    off: () => { if (unlocked) set(false); },
    // The lamp's language (a code like en, vi or pt-BR), said in the server's answer to the switch.
    language: (value) => { if (typeof value === 'string' && /^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$/.test(value)) language = value; },
    // A WAV the server made for this page, played once (the bytes stay in memory only).
    async play({ what, wav }) {
      if (!on || !unlocked || !context || typeof wav !== 'string') return;
      if (lampPlays()) return;   // the lamp's own sound plays through the page's speaker: the twin's stand-in sound stays quiet, so it is heard once
      try {
        const bytes = Uint8Array.from(atob(wav), (c) => c.charCodeAt(0));
        // Decoding takes the bytes' buffer from us: the size is read first.
        const size = bytes.length;
        const buffer = await context.decodeAudioData(bytes.buffer);
        const source = context.createBufferSource();
        source.buffer = buffer;
        source.connect(context.destination);
        source.start();
        say('ev', `playing ${what} here (${size.toLocaleString('en-US')} bytes)`);
      } catch (error) {
        say('no', `could not play ${what} here: ${error?.message ?? error}`);
      }
    },
    // The lamp's own words, in the browser's voice and the lamp's language.
    speak(text) {
      if (!on || !unlocked || typeof text !== 'string' || !text) return;
      if (lampPlays()) return;   // the lamp's own voice says it in this page: not the browser's as well
      const synth = window.speechSynthesis;
      if (!synth || typeof window.SpeechSynthesisUtterance !== 'function') { say('no', "this browser has no speech voice: the line is only in the log"); return; }
      const utterance = new window.SpeechSynthesisUtterance(text);
      utterance.lang = language;
      synth.speak(utterance);
    },
  };
})();
// Above the log it controls (the page has one column here).
events.before(hearing.node);
// A new connection is a new page to the server, which has not been told yes: the panel asks again (it was refusing silently).
window.addEventListener('twin-open', () => { movesAllowed = false; hearing.off(); });

window.addEventListener('twin-message', ({ detail }) => {
  if (detail.type === 'picture') showPicture(detail);
  if (detail.type === 'audio') hearing.play(detail);
  if (detail.type === 'hear') hearing.language(detail.language);
  if (detail.type === 'hear' && !detail.on) { hearing.off(); if (detail.why) say('no', `no sound here: ${detail.why}`); }
  if (detail.type === 'event' && detail.event === 'lamp.said') hearing.speak(detail.frame?.text);
  if (plain && detail.type === 'event' && detail.event === 'lamp.said' && typeof detail.frame?.text === 'string') say('ok', `the lamp says: ${detail.frame.text}`);
  if (detail.type === 'result') say(detail.ok ? 'ok' : 'no', `${detail.call} -> ${detail.answer}`);
  if (detail.type === 'event') say('ev', `event ${detail.event} ${JSON.stringify(detail.frame)}`);
});
