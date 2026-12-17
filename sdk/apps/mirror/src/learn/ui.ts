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

export function example(box: HTMLElement, link: Link, demos: Demo[], blocked?: string) {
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
    for (const option of choices.querySelectorAll('button')) option.disabled = value;
  }
  function finish(value: unknown) {
    status.textContent = value instanceof Error ? value.message : (JSON.stringify(value) ?? 'Done').slice(0, 180);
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
  for (const item of demos) choices.append(button('Try · ' + item.label, () => run(item)));
  if (blocked) {
    busy(true);
    status.textContent = 'Turn on the ' + blocked + ' above to try this.';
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

const steps = [
  ['Your robot', 'Drag the room to look around. Open Learn and pick a part to see what it does.'],
  ['Its senses', 'Camera shows the view. Sound shows what the robot hears and says. Dots mark parts inside.'],
  ['Its programs', 'Open How it works to follow messages. Select a program to see its connections.'],
  ['Topics and services', 'A topic carries messages. A service answers a request. An action asks the robot to do something.'],
  ['Try it', 'Choose a part, then press Try. Copy the same example into your terminal or program.'],
];

export function tour(start: () => void) {
  const key = 'mirror.tour.1';
  const box = el('aside');
  box.id = 'learn-tour';
  box.setAttribute('aria-label', 'Robot tour');
  box.setAttribute('aria-live', 'polite');
  document.body.append(box);
  function step(i: number) {
    box.hidden = false;
    const [title, text] = steps[i];
    const row = el('div', '', 'learn-row');
    const close = () => { box.hidden = true; };
    row.append(button('Skip', close), el('span', '', 'grow'));
    if (i) row.append(button('Back', () => step(i-1)));
    row.append(i === steps.length-1 ? button('Explore', () => { close(); start(); }) : button('Next', () => step(i+1)));
    box.replaceChildren(el('h4', `${i+1} / 5 · ${title}`), el('p', text), row);
  }
  window.addEventListener('mirror:tour', () => step(0));
  box.hidden = true;
  try {
    if (localStorage.getItem(key)) return;
    localStorage.setItem(key, 'seen');
  } catch { /* storage blocked: the tour still works for this page */ }
  step(0);
}
