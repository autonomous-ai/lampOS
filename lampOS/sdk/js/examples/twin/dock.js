// The room's controls in place on the lamp's page: someone arrives, a hand waves, a line is said near the lamp, a sound, the air.
// Plain HTML over the view (dock.css; the scene's look restyles it, and may draw its own hotspots instead). Every control calls the
// scene-free door `window.twinHotspots` (hotspots.js) and shows the lamp's answer, or its refusal in its own words, in one line above
// the bar. It sends nothing itself: no lamp-sim verb is named here.
//
// A control whose stimulus the lamp's grants do not allow (a phrase needs `hear`) is disabled with the reason as its title, from the
// try-it table (`/try.json`, controls.js `describe`). On a real lamp there are no stimuli at all: the dock is not made.

export const SOUNDS = [['door', 'Door'], ['footsteps', 'Footsteps'], ['music', 'Music'], ['laughter', 'Laughter']];
export const AIRS = [['stuffy', 'Stuffy air'], ['clear', 'Clear air']];

/** The words for an answer: what the lamp said, or what happened, never silence. */
export function wordsFor(result) {
  const answer = String(result?.answer ?? '').trim();
  if (result?.ok) return { text: answer && answer !== 'done' && answer !== 'taken' ? answer : 'sent to the lamp', ok: true };
  return { text: answer || 'the lamp did not answer', ok: false };
}

/** Which stimuli the table lets through: `{ id: reason | undefined }` (reason = why it is off). */
export function availability(table, ids) {
  const out = {};
  for (const id of ids) {
    const row = table?.stimuli?.find((s) => s.id === id);
    out[id] = row ? row.disabled : 'this lamp has no such stimulus';
  }
  return out;
}

const el = (tag, props = {}, ...kids) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...kids);
  return node;
};

/**
 * The dock's keydown handler. The page presses STOP on Escape (a listener on `document`, index.html): an Escape that closes a dock
 * menu, or is pressed in the Say box, is the dock's own and must not reach it, or closing a menu would halt the lamp.
 */
export function escapeInDock(closeMenus) {
  return (event) => {
    if (event.key !== 'Escape') return;
    closeMenus();
    event.stopPropagation();
  };
}

/** Builds the dock in `view`. `hot` is `window.twinHotspots`; `table` is `/try.json`. Returns the dock's element, or null (real lamp). */
export function createDock({ view, hot, table, document: doc = globalThis.document }) {
  if (!table?.stimuli?.length || !hot) return null;
  const off = availability(table, ['arrive', 'leave', 'hand', 'hear', 'sound', 'air']);
  const word = el('div', { id: 'dockword', hidden: true, role: 'status' });
  let hide;
  const say = (result) => {
    const { text, ok } = wordsFor(result);
    word.textContent = text;
    word.className = ok ? '' : 'no';
    word.hidden = false;
    clearTimeout(hide);
    hide = setTimeout(() => { word.hidden = true; }, 4000);
  };
  // Says the answer and returns whether the lamp took it.
  const run = (promise) => promise.then((result) => { say(result); return Boolean(result?.ok); }, (error) => { say({ ok: false, answer: String(error?.message ?? error) }); return false; });
  const button = (label, reason, onclick, extra = {}) => {
    const node = el('button', { type: 'button', textContent: label, disabled: Boolean(reason), title: reason ?? '', ...extra });
    node.addEventListener('click', onclick);
    return node;
  };

  // Someone is here: a toggle (the lamp's own 3 s arrival and 5 s leaving debounces stay: the answer says "sent", the event comes later).
  let present = false;
  const drawPresence = () => {
    person.setAttribute('aria-pressed', String(present));
    person.textContent = present ? 'Someone is here' : 'Nobody here';
  };
  const person = button('Someone is here', off.arrive || off.leave, () => {
    present = !present;
    drawPresence();
    // A refused arrive or leave puts the toggle back: it shows what the lamp was told, not what it refused.
    const asked = present;
    run(hot.person(asked)).then((took) => { if (!took && present === asked) { present = !asked; drawPresence(); } });
  }, { ariaPressed: 'false' });
  person.textContent = 'Nobody here';
  person.setAttribute('aria-pressed', 'false');

  const hand = button('Wave a hand', off.hand, () => run(hot.hand()));

  // A line said near the lamp: a small form (a phrase the lamp listens for, or any words).
  const input = el('input', { type: 'text', maxLength: 120, placeholder: 'Say something to the lamp', ariaLabel: 'what is said near the lamp', disabled: Boolean(off.hear), title: off.hear ?? '' });
  const form = el('form', {}, input, button('Say', off.hear, () => {}, { type: 'submit' }));
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    const line = input.value.trim();
    if (!line) return say({ ok: false, answer: 'say something first' });
    input.value = '';
    run(hot.hear(line));
  });

  const menu = (label, entries, reason, call) => {
    const list = el('div', { className: 'menu', hidden: true }, ...entries.map(([id, text]) => button(text, undefined, () => { list.hidden = true; open.setAttribute('aria-expanded', 'false'); run(call(id)); })));
    const open = button(`${label} ▾`, reason, () => { list.hidden = !list.hidden; open.setAttribute('aria-expanded', String(!list.hidden)); }, { ariaHasPopup: 'true', ariaExpanded: 'false' });
    return el('div', { className: 'group' }, open, list);
  };

  const dock = el('div', { id: 'dock', role: 'group', ariaLabel: "what happens in the lamp's room" }, word, person, hand, form,
    menu('Sound', SOUNDS, off.sound, (id) => hot.sound(id)), menu('Air', AIRS, off.air, (id) => hot.air(id)));
  // Escape inside the dock closes an open menu and goes no further; a click elsewhere closes it too.
  const closeMenus = () => {
    dock.querySelectorAll('.menu').forEach((m) => { m.hidden = true; });
    dock.querySelectorAll('[aria-expanded]').forEach((b) => b.setAttribute('aria-expanded', 'false'));
  };
  dock.addEventListener('keydown', escapeInDock(closeMenus));
  doc.addEventListener('click', (event) => { if (!dock.contains(event.target)) closeMenus(); });
  view.append(dock);
  return dock;
}

/** In the page: waits for the hotspots and the table, then makes the dock. */
export async function install({ view, fetchTable, hot }) {
  const table = await fetchTable();
  return createDock({ view, hot, table });
}
