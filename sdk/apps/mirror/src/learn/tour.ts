import { tour } from './descriptions.ts';
import { button, el } from './ui.ts';

export function startTour(show: (step: number) => void) {
  const key = 'mirror.tour.1';
  const panel = el('section', '', 'learn-tour');
  panel.setAttribute('aria-label', 'Robot tour');
  panel.hidden = true;
  document.body.append(panel);
  function close() { panel.hidden = true; }
  function step(index: number) {
    if (index === tour.length) return close();
    const [title, detail] = tour[index];
    const progress = el('span', (index + 1) + ' / ' + tour.length);
    const footer = el('div');
    footer.append(button('Skip', close));
    if (index) footer.append(button('Back', () => step(index-1)));
    footer.append(button(index === tour.length-1 ? 'Done' : 'Next', () => step(index+1), 'learn-try'));
    panel.replaceChildren(progress, el('strong', title), el('p', detail), footer);
    panel.hidden = false;
    show(index);
    try { localStorage.setItem(key, 'seen'); } catch { /* storage disabled */ }
  }
  const replay = () => step(0);
  window.addEventListener('mirror:tour', replay);
  window.addEventListener('keydown', e => { if (e.key === 'Escape') close(); });
  try { if (!localStorage.getItem(key)) replay(); } catch { replay(); }
  return replay;
}
