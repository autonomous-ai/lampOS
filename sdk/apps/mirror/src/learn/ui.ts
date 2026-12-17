import type { Link } from '../link.ts';
import { snippets, type Demo, type Ports } from './catalog.ts';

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

export function list(ports: Ports) {
  const box = el('div');
  for (const [kind, names] of Object.entries(ports)) {
    box.append(el('h4', kind), el('div', names.join(' · ') || 'None advertised'));
  }
  return box;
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
    sample.textContent = snippets(active)[language];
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
    // The overview speaks plainly; a part's card shows the raw reply next to its code.
    status.textContent = value instanceof Error ? value.message
      : !code ? '✓ ' + active.label + (active.part ? ' · see ' + active.part : '')
      : (JSON.stringify(value) ?? 'Done').slice(0, 180);
    busy(false);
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
const steps = [
  ['This is your robot', 'This is {name}, live. It moves and lights up as the real one does. Drag to look around.'],
  ['It senses', 'It sees, hears and feels. Click a part of it to see what that part senses.'],
  ['It runs programs', 'Small programs each do one job, like seeing or moving. How it works shows them at work.'],
  ['Topics and services', 'A topic is a stream of messages anyone can read. A service is a question with an answer.'],
  ['Now try it', 'Press Try on any part to make it act, then copy the same line into your own program.'],
];

// A dark card at the bottom: a title, one line, dots and arrows.
export function tour(start: () => void, name: () => string) {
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
    const [title, text] = steps[i];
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
    row.append(arrow('Back', '‹', i-1), dots,
      i === steps.length-1 ? button('Start exploring', () => { close(); start(); }) : arrow('Next', '›', i+1));
    const head = el('div', '', 'tour-head');
    head.append(el('h4', title), skip);
    box.replaceChildren(head, el('p', text.replace('{name}', name())), row);
  }
  box.addEventListener('keydown', event => {
    if (event.key === 'Escape') close();
    if (event.key === 'ArrowRight' && at < steps.length-1) step(at+1);
    if (event.key === 'ArrowLeft' && at > 0) step(at-1);
  });
  window.addEventListener('mirror:tour', () => step(0));
  box.hidden = true;
  try {
    if (localStorage.getItem(key)) return;
    localStorage.setItem(key, 'seen');
  } catch { /* storage blocked: the tour still works for this page */ }
  step(0);
}
