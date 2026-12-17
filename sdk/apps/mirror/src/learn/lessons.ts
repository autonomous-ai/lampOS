import { paintCode } from './code.ts';
import type { Link } from '../link.ts';
import { button, el } from './ui.ts';

// Short lessons inside Learn: one small program each (make it nod, react to a clap, follow a face, light a mood).
// A lesson shows what the robot will do, gives the program in Python and JavaScript, and ticks itself off when the
// robot does it while the learner's own program runs. The robot's profile holds its lessons, so another robot
// brings its own.

type Match = Record<string, string | number | boolean | (string | number | boolean)[]>;
export type Lesson = {
  id: string; title: string; goal: string;
  python: string[]; js: string[];
  /** Mirror asks the robot itself, so the learner sees what the program will do. */
  show?: { label: string; service: string; request: object };
  /** What the learner does to test it: a simulator change, or words for a real robot. */
  trigger?: { label: string; service: string; request: object; real: string };
  check: {
    topic: string; kept?: boolean; is?: Match; done: string; waiting: string;
    /** A topic that repeats its state: only a message unlike the one showing when the lesson opened counts. */
    changes?: boolean;
    /** Counts only within `within` seconds after a message on this topic (the clap before the reaction). */
    after?: string; within?: number;
    /** A joint that has to turn this far, in radians, from where it was when the lesson opened. */
    turns?: { joint: string; by: number };
  };
};

const KEY = 'mirror.lessons.1';
const TUTORIALS = 'https://github.com/autonomous-ai/physical-ai/blob/main/sdk/guide/tutorials/README.md';
export function doneLessons(): Set<string> {
  try { return new Set(JSON.parse(localStorage.getItem(KEY) ?? '[]') as string[]); } catch { return new Set(); }
}
function remember(id: string) {
  const done = doneLessons();
  done.add(id);
  try { localStorage.setItem(KEY, JSON.stringify([...done])); } catch { /* the tick stays for this page */ }
}

export function matches(message: unknown, is: Match = {}) {
  if (!message || typeof message !== 'object') return false;
  const data = message as Record<string, unknown>;
  return Object.entries(is).every(([key, want]) => Array.isArray(want) ? want.includes(data[key] as never) : data[key] === want);
}

/** The list of lessons, with a tick on the ones done. */
export function lessonList(box: HTMLElement, lessons: Lesson[], open: (lesson: Lesson) => void) {
  const done = doneLessons();
  const count = lessons.filter(lesson => done.has(lesson.id)).length;
  const all = count === lessons.length;
  box.append(el('p', all ? `All ${count} lessons done. Nice work!` : `Small programs, a few lines each: ${count} of ${lessons.length} done.`));
  // One segment per lesson, filled as each is done.
  const bar = el('div', '', 'learn-progress');
  bar.setAttribute('aria-hidden', 'true');
  for (const lesson of lessons) bar.append(el('span', '', done.has(lesson.id) ? 'learn-progress-done' : ''));
  box.append(bar);
  const next = lessons.find(lesson => !done.has(lesson.id));
  const list = el('ol', '', 'learn-lessons');
  for (const lesson of lessons) {
    const item = el('li');
    const pick = button('', () => open(lesson));
    const title = el('strong', (done.has(lesson.id) ? '✓ ' : '') + lesson.title);
    if (lesson === next) title.append(el('span', count ? 'Next' : 'Start here', 'learn-next'));
    pick.append(title, el('small', lesson.goal));
    if (done.has(lesson.id)) pick.dataset.done = 'true';
    if (lesson === next) pick.dataset.next = 'true';
    item.append(pick);
    list.append(item);
  }
  box.append(list);
  // After the lessons: the room's moments, where your own program helps a person in a whole scene.
  // A room without them points to the tutorials once the lessons are done.
  const moments = momentsHere();
  if (moments) {
    const after = el('div', '', 'learn-after');
    after.append(el('p', 'Next: Moments. Someone in the room needs your robot, and your own program helps them.'),
      button('Open Moments →', moments));
    box.append(after);
  } else if (all) {
    const after = el('div', '', 'learn-after');
    const link = el('a', 'Go further: the tutorials ↗', 'learn-setup') as HTMLAnchorElement;
    link.href = TUTORIALS;
    link.target = '_blank';
    link.rel = 'noopener';
    after.append(el('p', 'Next: topics, services and your own moment, one short step at a time.'), link);
    box.append(after);
  }
}

/** Opens the Moments player when this room has moments (the simulator's rooms do); otherwise undefined. */
function momentsHere() {
  const root = document.getElementById('moments');
  if (!root || root.hidden) return undefined;
  return () => {
    // Moments opens its player and chooser on this event; a build without it still has the pill to press.
    window.dispatchEvent(new CustomEvent('mirror:moments'));
    const pill = root.querySelector<HTMLButtonElement>('.pill');
    if (pill && !pill.hidden) pill.click();
  };
}

/** One lesson. Returns a function that stops its listening. */
const SETUP = {
  Python: 'https://github.com/autonomous-ai/physical-ai#set-up-your-robot',
  JavaScript: 'https://github.com/autonomous-ai/physical-ai/blob/main/sdk/js/README.md#set-up',
};

export function lessonCard(box: HTMLElement, link: Link, lesson: Lesson, simulated: boolean, next?: () => void) {
  const stops: (() => void)[] = [];
  const done = doneLessons().has(lesson.id);
  box.append(el('h3', lesson.title), el('p', lesson.goal));
  let quietUntil = 0;
  if (lesson.show) {
    box.append(el('h4', '1. Watch it'));
    const row = el('div', '', 'learn-row');
    const note = el('small', 'Mirror asks the robot directly, so you see what your program will do.', 'learn-note');
    row.append(button(lesson.show.label, () => {
      quietUntil = performance.now() + 2500;
      void link.call(lesson.show!.service, lesson.show!.request).catch(error => { note.textContent = String(error.message ?? error); });
    }));
    box.append(row, note);
  }
  box.append(el('h4', `${lesson.show ? 2 : 1}. Your program`));
  const tabs = el('div', '', 'learn-row');
  const code = el('pre', '', 'learn-code');
  const how = el('small', '', 'learn-note');
  let language: 'Python' | 'JavaScript' = 'Python';
  const file = lesson.id.replace(/-/g, '_');
  const paint = () => {
    paintCode(code, (language === 'Python' ? lesson.python : lesson.js).join('\n'), language);
    how.textContent = language === 'Python' ? `Save it as ${file}.py and run: python ${file}.py`
      : `Save it as ${lesson.id}.mjs and run: node ${lesson.id}.mjs`;
    // A first program needs the kit: one link to setting it up, in the language on show.
    const setup = el('a', `New here? Set up ${language} ↗`, 'learn-setup') as HTMLAnchorElement;
    setup.href = SETUP[language];
    setup.target = '_blank';
    setup.rel = 'noopener';
    how.append(setup);
    for (const tab of tabs.children) tab.setAttribute('aria-pressed', String(tab.textContent === language));
  };
  for (const name of ['Python', 'JavaScript'] as const) tabs.append(button(name, () => { language = name; paint(); }));
  const copy = button('Copy', async () => {
    try { await navigator.clipboard.writeText(code.textContent ?? ''); copy.textContent = 'Copied'; }
    catch { window.getSelection()?.selectAllChildren(code); copy.textContent = 'Select & copy'; }
    setTimeout(() => { copy.textContent = 'Copy'; }, 1800);
  });
  paint();
  // Copy sits in the code's corner, as on most code sites, so the lesson's last step stays in view.
  copy.classList.add('learn-copy');
  const frame = el('div', '', 'learn-codebox');
  frame.append(code, copy);
  box.append(tabs, frame, how);

  box.append(el('h4', `${lesson.show ? 3 : 2}. Try it`));
  const status = el('output', '', 'learn-check');
  status.textContent = done ? '✓ Done. Run it again any time.' : lesson.check.waiting;
  if (done) status.dataset.done = 'true';
  if (lesson.trigger) {
    if (simulated) {
      const row = el('div', '', 'learn-row');
      row.append(button(lesson.trigger.label, () => {
        void link.call(lesson.trigger!.service, lesson.trigger!.request).catch(error => { status.textContent = String(error.message ?? error); });
      }));
      box.append(el('p', 'With your program running, press:'), row);
    } else {
      box.append(el('p', lesson.trigger.real));
    }
  }
  box.append(status);

  // Tick the lesson off when the robot does it, unless Mirror itself just asked for it.
  const check = lesson.check;
  let afterAt = -Infinity;
  if (check.after) stops.push(link.subscribe(check.after, () => { afterAt = performance.now(); }));
  let start: number | undefined;
  let before: string | undefined;
  // Joining an existing reader does not replay the retained value.
  let skipInitial = check.kept && !link.reading(check.topic);
  stops.push(link.subscribe(check.topic, message => {
    const now = performance.now();
    if (check.turns && start === undefined) {
      const data = message as { name?: string[]; position?: number[] };
      const angle = data.position?.[data.name?.indexOf(check.turns.joint) ?? -1];
      if (typeof angle === 'number') start = angle;
      return;
    }
    if (check.changes) {
      // The light was already blue, say: its own repeats are not the learner's program.
      const state = JSON.stringify(message);
      if (before === undefined) { before = state; return; }
      if (state === before) return;
    }
    if (skipInitial) { skipInitial = false; return; }
    if (now < quietUntil) return;
    if (check.after && now - afterAt > (check.within ?? 5) * 1000) return;
    if (check.turns) {
      const data = message as { name?: string[]; position?: number[] };
      const at = data.name?.indexOf(check.turns.joint) ?? -1;
      const angle = at >= 0 ? data.position?.[at] : undefined;
      if (typeof angle !== 'number' || start === undefined || Math.abs(angle - start) < check.turns.by) return;
    } else if (!matches(message, check.is)) {
      return;
    }
    if (status.dataset.done === 'true' && doneLessons().has(lesson.id) && status.textContent?.startsWith('✓ ' + check.done)) return;
    remember(lesson.id);
    status.textContent = `✓ ${check.done} Lesson done.`;
    status.dataset.done = 'true';
    const after = next ?? momentsHere();
    if (after) {
      const more = button(next ? 'Next lesson →' : 'Try a moment →', after);
      more.className = 'learn-next';
      status.after(more);
    }
  }));
  return () => { for (const stop of stops) stop(); };
}
