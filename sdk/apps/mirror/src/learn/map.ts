import { type Card, program } from './catalog.ts';
import { button, el } from './ui.ts';

// The bridge advertises names but no subscriber graph. Draw a common bus
// instead of guessing which programs consume each other's messages.
export function programMap(groups: Map<string, Card>, select: (name: string) => void) {
  const box = el('div', '', 'learn-map');
  const paths = new Map<string, { row: HTMLElement; label: HTMLElement; last: number }>();
  for (const [name, card] of groups) {
    const node = button('', () => select(name), 'learn-node');
    const label = el('span', card.entries[0].name);
    const calls = card.entries.filter(e => e.kind !== 'topic').length;
    const topics = card.entries.length - calls;
    const counts = [topics && topics + (topics === 1 ? ' topic' : ' topics'),
      calls && calls + (calls === 1 ? ' call' : ' calls')].filter(Boolean).join(' · ');
    const title = el('strong', card.title);
    title.append(el('small', counts));
    node.append(title, label);
    node.dataset.program = name;
    box.append(node);
    paths.set(name, { row: node, label, last: -Infinity });
  }
  function pulse(name: string, call = false) {
    const path = paths.get(program(name));
    if (!path) return;
    const now = performance.now();
    if (!call && now - path.last < 440) return;
    path.last = now;
    path.label.textContent = (call ? 'Call · ' : '') + name;
    path.row.classList.toggle('calling', call);
    path.row.classList.remove('flowing');
    requestAnimationFrame(() => path.row.classList.add('flowing'));
  }
  return {box, pulse};
}
