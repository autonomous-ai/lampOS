// Hotspots: what a hand on the lamp in the picture means to the lamp. The scene (scene.js: the look, the meshes, the
// feedback) only says "the pointer went down / up on <spot>"; this file turns that into the room's stimuli, as the real
// inputs make them, and sends them through the page's one link (`window.twinSend`, a `stim` message), and hands the
// lamp's answer back. It draws nothing and owns no scene object, so the look can change without touching what a touch does.
//
//   spot      gesture                   stimulus (controls.js STIMULI -> `lamp-sim <verb>`)   the lamp's side
//   head      click / hold >= 0.6 s     touch tap / touch pet                                 controls/touch, controls/pet
//   button    click / hold >= 2 s       button press / button long_press                      controls/gesture (tap = stop intent, 2 s = mute intent; the real voice's mute is not simulated)
//   person    toggle                    arrive / leave                                        humans/faces/tracked
//   hand      click                     hand                                                  humans/hands/tracked (1.5 s wave)
//   voice     a line of text            hear                                                  voice/heard (a registered phrase fires)
//   sound     door, footsteps, ...      sound                                                 ears/classes (1.5 s)
//   air       stuffy / clear            air                                                   air/state, said every 5 s
//
// The thresholds are the real inputs': a head contact let go within 0.6 s is a tap, a longer one without moving is a pet
// (physical-controls.md); the base button's long press is 2 s or more (control.md: `ControlGesture` `long_press` is
// `duration_us >= 2 s`, a shorter press is the tap). The page's existing rule stays: never two touches of a spot within
// 0.8 s (the server's `gapMs` says the same on its side).
//
// `window.twinHotspot(name, args)` is the one door for the scene: it returns a promise with the lamp's answer, or the
// refusal in the lamp's own words (never a silent drop). `window.twinEvents` is an EventTarget that re-sends the lamp's
// events (`twin-message` of type `event`, `result` and `agent` (what a program asked of the lamp, with its caption `text`)) as `event` / `result` / `agent` events with the frame as `detail`.

export const HEAD_PET_MS = 600;
export const BUTTON_LONG_MS = 2000;
export const SAME_SPOT_MS = 800;
export const MOVE_SLOP_PX = 6;
export const SOUNDS = ['music', 'laughter', 'door', 'footsteps'];
export const AIR = ['stuffy', 'clear'];

// What each spot's gesture asks for: the stimulus name and its arguments. The one table the page, the tests and the plan
// share; a name here must be a STIMULI id in controls.js (a test says so).
export const SPOTS = {
  head: { tap: ['touch', { kind: 'tap' }], hold: ['touch', { kind: 'pet' }] },
  button: { tap: ['button', { press: 'press' }], hold: ['button', { press: 'long_press' }] },
};

/**
 * `deps.send(message)` puts a message on the page's link (false when it is down), `deps.now()` is milliseconds,
 * `deps.after(fn, ms)` / `deps.cancel(handle)` are the timers. `deps.listen(fn)` calls `fn(detail)` for each
 * `twin-message` the server sends. All four have defaults for a browser.
 */
export function createHotspots(deps = {}) {
  const send = deps.send ?? ((message) => window.twinSend?.(message));
  const now = deps.now ?? (() => Date.now());
  const after = deps.after ?? ((fn, ms) => setTimeout(fn, ms));
  const cancel = deps.cancel ?? ((handle) => clearTimeout(handle));
  const waiting = new Map();
  // The server answers every page with every result, by `id`; the panel counts 1, 2, 3 and so does another page. So a hotspot's id is
  // `h-NONCE-N` (the nonce chosen at random once per page): no other caller's or connection's answer can carry it.
  const nonce = deps.nonce ?? (globalThis.crypto?.randomUUID?.() ?? `${Math.random().toString(36).slice(2)}${Date.now().toString(36)}`);
  let nextId = 1;
  const lastAt = new Map();

  // The lamp's answer to one stimulus, by its id.
  const onMessage = (detail) => {
    if (detail?.type !== 'result' || !waiting.has(detail.id)) return;
    const { resolve } = waiting.get(detail.id);
    waiting.delete(detail.id);
    resolve({ ok: detail.ok === true, answer: String(detail.answer ?? '') });
  };

  // One stimulus: resolved with the lamp's answer, or `{ ok: false, answer }` saying why nothing was sent. Never throws.
  const hotspot = (name, args = {}) => new Promise((resolve) => {
    const id = `h-${nonce}-${nextId++}`;
    waiting.set(id, { resolve });
    let sent = false;
    try { sent = send({ type: 'stim', id, name, args }) !== false; } catch { sent = false; }
    if (!sent) { waiting.delete(id); resolve({ ok: false, answer: 'the page is not connected to the lamp' }); return; }
    // The server always answers a stim (taken, done, ignored or a refusal); a link that drops leaves this as a refusal.
    after(() => { if (waiting.delete(id)) resolve({ ok: false, answer: 'the lamp did not answer in 12 s' }); }, 12_000);
  });

  // The press-and-hold spots (the head, the button): `press(spot, pointerId, x, y)` starts, `release(pointerId)` ends,
  // `move(pointerId, x, y)` past the slop turns a hold into a drag (the view's), `cancel(pointerId)` drops it. Returns
  // what the spot did as `{ gesture: 'tap'|'hold'|null, answer }` through `onGesture(spot, gesture)` as soon as it is
  // known (a hold the moment its time passes, a tap at release), so the scene can answer at once, before the lamp does.
  let held = null; // { spot, pointer, x, y, at, timer, holdDone }

  const fire = (spot, gesture) => {
    const at = now();
    // A hold is judged by its own press, but two touches of one spot within 0.8 s are one (a browser repeating a press).
    if (at - (lastAt.get(spot) ?? -Infinity) < SAME_SPOT_MS) return Promise.resolve({ ok: true, answer: 'ignored: the same touch' });
    lastAt.set(spot, at);
    const [name, args] = SPOTS[spot][gesture];
    deps.onGesture?.(spot, gesture);
    return hotspot(name, args);
  };

  const press = (spot, pointer, x = 0, y = 0) => {
    if (held || !SPOTS[spot]) return false; // one contact at a time: another finger adds nothing
    const holdMs = spot === 'button' ? BUTTON_LONG_MS : HEAD_PET_MS;
    held = { spot, pointer, x, y, at: now(), holdDone: false, timer: null };
    deps.onPress?.(spot);
    const mine = held;
    // The head's pet is told the moment 0.6 s pass (the stroke is on), as the real pad does; the button's long press is
    // told on its 2 s too, while the finger is still down (a mute needs no release).
    mine.timer = after(() => { if (held === mine) { mine.holdDone = true; fire(spot, 'hold'); } }, holdMs);
    return true;
  };
  const release = (pointer) => {
    if (!held || held.pointer !== pointer) return null;
    const { spot, holdDone, timer } = held;
    cancel(timer);
    held = null;
    deps.onRelease?.(spot);
    if (holdDone) return Promise.resolve({ ok: true, answer: 'held' });
    return fire(spot, 'tap');
  };
  const move = (pointer, x, y) => {
    if (!held || held.pointer !== pointer) return false;
    if (Math.hypot(x - held.x, y - held.y) <= MOVE_SLOP_PX) return false;
    cancel(held.timer);
    held = null; // a drag turns the view; it is no touch
    deps.onRelease?.(null);
    return true;
  };
  const abort = (pointer) => {
    if (!held || (pointer !== undefined && held.pointer !== pointer)) return;
    cancel(held.timer);
    held = null;
    deps.onRelease?.(null);
  };

  // The others are one call each.
  const person = (present) => hotspot(present ? 'arrive' : 'leave');
  const hand = () => hotspot('hand');
  const hear = (text) => {
    const line = String(text ?? '').trim().slice(0, 120);
    return line ? hotspot('hear', { text: line }) : Promise.resolve({ ok: false, answer: 'say something first' });
  };
  const sound = (kind) => (SOUNDS.includes(kind) ? hotspot('sound', { kind }) : Promise.resolve({ ok: false, answer: `not a sound: ${kind}` }));
  const air = (kind) => (AIR.includes(kind) ? hotspot('air', { kind }) : Promise.resolve({ ok: false, answer: `not an air: ${kind}` }));

  return { hotspot, onMessage, press, release, move, abort, person, hand, hear, sound, air, held: () => held?.spot ?? null };
}

// In the page: one instance on `window`, fed by the server's messages.
export function install(target = globalThis, deps = {}) {
  const hot = createHotspots(deps);
  const events = new EventTarget();
  target.addEventListener('twin-message', (event) => {
    const detail = event.detail;
    hot.onMessage(detail);
    if (detail?.type === 'event' || detail?.type === 'result' || detail?.type === 'agent') events.dispatchEvent(new CustomEvent(detail.type, { detail }));
  });
  target.addEventListener('blur', () => hot.abort());
  target.twinHotspots = hot;
  target.twinHotspot = hot.hotspot;
  target.twinEvents = events;
  return hot;
}
