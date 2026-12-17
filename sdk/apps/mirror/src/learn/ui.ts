import type { Link } from '../link.ts';
import { snippets, type Demo, type Ports } from './catalog.ts';
import { paintCode } from './code.ts';

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, text = '', cls = '') {
  const node = document.createElement(tag);
  node.textContent = text;
  node.className = cls;
  return node;
}

export function button(text: string, click: () => void) {
  const node = el('button', text);
  node.onclick = click;
  return node;
}

/** The three plain words for how programs talk, each with its technical name in small print. */
export const WORDS: [keyof Ports, string, string, string][] = [
  ['topics', 'Listen', 'topic', 'News anyone can hear, like someone arriving.'],
  ['services', 'Ask', 'service', 'A quick question with one answer.'],
  ['actions', 'Do', 'action', 'A job that takes time, like saying a sentence.'],
];

export function word(kind: keyof Ports) {
  const [, plain, technical] = WORDS.find(([key]) => key === kind)!;
  const tag = el('span', plain, 'learn-word');
  tag.dataset.kind = kind;
  tag.append(el('small', technical));
  return tag;
}

export function list(ports: Ports, about: Record<string, string> = {}) {
  const box = el('div');
  for (const [kind] of WORDS) {
    if (!ports[kind].length) continue;
    const head = el('h4');
    head.append(word(kind));
    box.append(head);
    // Names with a plain meaning get a line each; the rest stay a short run of names.
    const plain = ports[kind].filter(name => about[name]);
    const rest = ports[kind].filter(name => !about[name]);
    for (const name of plain) {
      const row = el('div', '', 'learn-port');
      row.append(el('code', name), el('span', about[name]));
      box.append(row);
    }
    if (rest.length) {
      const names = el('div', rest.join(' · '), 'learn-names');
      if (plain.length) names.prepend(el('span', 'Also ', 'learn-also'));
      box.append(names);
    }
  }
  if (!box.childElementCount) box.append(el('p', 'Nothing to Listen to, Ask or Do yet.'));
  return box;
}

/** A JPEG carried as base64 in a message's `data` (a camera's picture), as a data URL. */
export function picture(value: unknown) {
  const data = value && typeof value === 'object' ? (value as { data?: unknown }).data : undefined;
  return typeof data === 'string' && data.startsWith('/9j/') ? `data:image/jpeg;base64,${data}` : undefined;
}

export function example(box: HTMLElement, link: Link, demos: Demo[], blocked?: string, code = true) {
  const status = el('output');
  const sample = el('pre');
  const languages = el('div', '', 'learn-row');
  const choices = el('div', '', 'learn-row');
  let active = demos[0];
  let language: keyof ReturnType<typeof snippets> = 'CLI';
  let cancel = () => {};

  function display() {
    paintCode(sample, snippets(active)[language], language);
    for (const tab of languages.children) tab.setAttribute('aria-pressed', String(tab.textContent === language));
    for (const [i, choice] of [...choices.children].entries()) choice.setAttribute('aria-pressed', String(demos[i] === active));
  }
  function busy(value: boolean) {
    for (const [i, option] of [...choices.querySelectorAll('button')].entries()) {
      option.disabled = value || !!demos[i].off;
      option.title = demos[i].off ? 'Turn on the ' + demos[i].off + ' above to try this.' : '';
    }
  }
  function finish(value: unknown) {
    busy(false);
    // A picture is shown as one, not as its base64 text.
    const src = picture(value);
    if (src && code) {
      const image = el('img') as HTMLImageElement;
      image.src = src;
      image.alt = `The picture ${active.name} sent`;
      status.replaceChildren(image, el('small', `A picture from ${active.name}, ${Math.round(src.length * 0.75 / 1024)} KB`));
      return;
    }
    // The overview speaks plainly; a part's card shows the raw reply next to its code.
    status.textContent = value instanceof Error ? value.message
      : !code ? '✓ ' + active.label + (active.part ? ' · see ' + active.part : '')
      : (JSON.stringify(value) ?? 'Done').slice(0, 180);
  }
  async function run(demo: Demo) {
    active = demo;
    display();
    busy(true);
    status.textContent = demo.request ? 'Calling…' : 'Waiting for one message…';
    if (demo.request) {
      try { finish(await link.call(demo.name, demo.request)); }
      catch (error) { finish(error); }
    } else {
      const stop = link.subscribe(demo.name, value => { cancel(); finish(value); });
      const timer = setTimeout(() => { stop(); finish(new Error('No message in 10 seconds')); }, 10000);
      cancel = () => { stop(); clearTimeout(timer); };
    }
  }
  for (const item of demos) choices.append(button((code ? 'Try · ' : '') + item.label, () => run(item)));
  busy(!!blocked);
  if (blocked) status.textContent = 'Turn on the ' + blocked + ' above to try this.';
  if (!code) {
    box.append(choices, status);
    return () => cancel();
  }
  for (const name of ['CLI', 'Python', 'JavaScript'] as const) {
    languages.append(button(name, () => { language = name; display(); }));
  }
  display();
  const copy = button('Copy', async () => {
    try { await navigator.clipboard.writeText(sample.textContent ?? ''); copy.textContent = 'Copied'; }
    catch { window.getSelection()?.selectAllChildren(sample); copy.textContent = 'Select & copy'; }
    setTimeout(() => { copy.textContent = 'Copy'; }, 1800);
  });
  box.append(choices, status, languages, sample, copy);
  return () => cancel();
}

// {name} becomes the robot's own name.
const base: [string, string, string?][] = [
  ['This is your robot', 'This is {name}, live. It moves and lights up as the real one does. Drag to look around.'],
  ['It senses', 'It sees, hears and feels. Click a part of it to see what that part senses.'],
  ['It runs programs', 'Small programs each do one job, like seeing or moving. How it works shows them at work.'],
  ['Listen, Ask, Do', 'Programs talk three ways: Listen to news, Ask a quick question, or Do a job that takes time.', 'topic · service · action'],
  ['Now try it', 'Press Try on any part to make it act, then copy the same line into your own program.'],
];
// The last step for a robot with lessons: write a program of your own.
const lessonStep: [string, string] = ['Write your first program', 'Lessons has {lessons} short programs, a few lines each, that tick off when your robot does them. Or press Try on any part to make it act.'];

// A dark card at the bottom: a title, one line, dots and arrows.
export function tour(start: () => void, name: () => string, lessons = 0) {
  const steps = lessons ? [...base.slice(0, -1), lessonStep] : base;
  const key = 'mirror.tour.1';
  const box = el('aside');
  box.id = 'learn-tour';
  box.setAttribute('aria-label', 'Robot tour');
  box.setAttribute('aria-live', 'polite');
  document.body.append(box);
  let at = 0;
  const close = () => { box.hidden = true; };
  function step(i: number) {
    at = i;
    box.hidden = false;
    const [title, text, small] = steps[i];
    const arrow = (label: string, glyph: string, to: number) => {
      const node = button(glyph, () => step(to));
      node.className = 'tour-arrow';
      node.setAttribute('aria-label', label);
      node.disabled = to < 0 || to >= steps.length;
      return node;
    };
    const dots = el('div', '', 'tour-dots');
    steps.forEach(([label], n) => {
      const dot = button('', () => step(n));
      dot.setAttribute('aria-label', `Step ${n+1} of ${steps.length}: ${label}`);
      if (n === i) dot.setAttribute('aria-current', 'step');
      dots.append(dot);
    });
    const skip = button('Skip', close);
    skip.className = 'tour-skip';
    const row = el('div', '', 'tour-row');
    const back = arrow('Back', '‹', i-1);
    const next = i === steps.length-1
      ? button(lessons ? 'Start a lesson' : 'Start exploring', () => { close(); start(); })
      : arrow('Next', '›', i+1);
    row.append(back, dots, next);
    const head = el('div', '', 'tour-head');
    head.append(el('h4', title), skip);
    const line = el('p', text.replace('{name}', name()).replace('{lessons}', String(lessons)));
    if (small) line.append(el('small', small, 'tour-small'));
    // Replacing a focused button sends subsequent keystrokes to the page.
    // Keep the same control when possible, without taking focus on first load.
    const focused = box.querySelector(':focus');
    const onDot = focused?.closest('.tour-dots');
    box.replaceChildren(head, line, row);
    if (focused) {
      let target = next;
      if (focused.matches('.tour-skip')) target = skip;
      else if (focused.matches('.tour-arrow:first-child') && !back.disabled) target = back;
      else if (onDot) {
        target = dots.querySelector<HTMLButtonElement>('[aria-current=step]')!;
      }
      target.focus({ preventScroll: true });
    }
  }
  box.addEventListener('keydown', event => {
    // The tour's own Escape: it closes the card and leaves the panes as they are.
    if (event.key === 'Escape') { event.stopPropagation(); close(); }
    if (event.key === 'ArrowRight' && at < steps.length-1) step(at+1);
    if (event.key === 'ArrowLeft' && at > 0) step(at-1);
  });
  // Asked for again: the keys go to the card, so Escape and the arrows work at once.
  window.addEventListener('mirror:tour', () => { step(0); box.querySelector<HTMLButtonElement>('.tour-arrow:not(:disabled)')?.focus(); });
  box.hidden = true;
  try {
    if (localStorage.getItem(key)) return;
    localStorage.setItem(key, 'seen');
  } catch { /* storage blocked: the tour still works for this page */ }
  step(0);
}
