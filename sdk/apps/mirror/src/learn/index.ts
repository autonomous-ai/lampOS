import type { Link } from '../link.ts';
import { openPanel } from '../panels.ts';
import { actionsFrom, catalog, example, type Action, type Card } from './catalog.ts';
import { programMap } from './map.ts';
import { modelGuide } from './model.ts';
import { startTour } from './tour.ts';
import { preview, tryExample } from './try.ts';
import { button, el } from './ui.ts';
import './learn.css';

export function mountLearn(link: Link, profile: string) {
  const root = document.getElementById('learn-body')!;
  const fold = document.getElementById('fold-learn') as HTMLDetailsElement;
  const panels = document.getElementById('panels')!;
  const active = () => !panels.hidden && !fold.hidden && fold.open;
  const guide = modelGuide(document.querySelector('#stage')!, card => {
    part = card.title;
    group = '';
    draw();
    root.scrollIntoView({block: 'nearest'});
  });
  let part = '', group = '', page = 'Parts';
  let actions: Action[] = [];
  let lookup: number | undefined;
  let generation = 0;
  let toolsError = '';
  let pulse: (name: string, call?: boolean) => void = () => {};
  const cleanup: (() => void)[] = [];
  const tabs = el('div', '', 'learn-tabs');
  const content = el('div', '', 'learn-content');
  const tour = startTour(index => {
    if (index === 0) return;
    openPanel('learn');
    page = ['','Parts','Map','Topics','Parts'][index];
    part = group = '';
    draw();
    if (index === 4) {
      const first = data().parts.find(card => example(card)?.name === 'voice/say') ?? data().parts.find(example);
      if (first) { part = first.title; draw(); }
    }
    root.scrollIntoView({block: 'nearest'});
  });
  function navigate(next: string) {
    part = group = '';
    page = next;
    draw();
  }
  for (const name of ['Parts','Map','Topics']) tabs.append(button(name, () => navigate(name)));
  root.append(tabs, content, button('Replay tour', tour, 'learn-replay'));
  const menu = document.getElementById('panel-menu')!;
  menu.append(button('Robot tour', () => { menu.hidePopover(); tour(); }),
    button('Program map', () => { openPanel('learn'); navigate('Map'); }));
  function data() {
    const channels = new Map([...link.channels.values()].map(c => [c.topic, c.schemaName]));
    const services = new Set([...link.services.values()].map(s => s.name));
    return catalog(profile, channels, services, actions);
  }
  function loadActions() {
    const id = [...link.services.values()].find(s => s.name === 'actions/tools')?.id;
    if (id === lookup) return;
    lookup = id;
    actions = [];
    toolsError = '';
    const token = ++generation;
    if (id === undefined) return;
    link.call('actions/tools', {}).then(reply => {
      if (generation !== token) return;
      actions = actionsFrom(reply);
      draw();
    }, () => {
      if (generation !== token) return;
      toolsError = 'Actions unavailable.';
      draw();
    });
  }

  function entryList(card: Card) {
    for (const kind of ['topic', 'service', 'action'] as const) {
      const entries = card.entries.filter(e => e.kind === kind);
      if (!entries.length) continue;
      content.append(el('h4', kind + 's'));
      for (const entry of entries) {
        const {name, description} = entry;
        const row = el('div', '', 'learn-entry');
        row.append(el('code', name), el('small', description));
        if (kind === 'topic') {
          const value = el('output', link.reading(name) ? 'Listening…' : 'Read');
          const read = button('', () => {
            if (stop) {
              stop();
              stop = undefined;
              value.textContent = link.reading(name) ? 'Listening…' : 'Read';
            } else {
              stop = link.subscribe(name, () => {});
              value.textContent = 'Listening…';
            }
            read.setAttribute('aria-pressed', String(!!stop));
          }, 'learn-value');
          read.setAttribute('aria-label', 'Watch ' + name);
          read.append(value);
          row.append(read);
          let stop: (() => void) | undefined;
          let last = -Infinity;
          cleanup.push(link.overhear(name, (message, bytes) => {
            const now = performance.now();
            if (now-last < 125) return;
            last = now;
            value.textContent = bytes > 4096 ? bytes.toLocaleString() + ' bytes' : preview(message);
          }), () => stop?.());
        }
        content.append(row);
      }
    }
  }

  function draw() {
    for (const stop of cleanup.splice(0)) stop();
    pulse = () => {};
    content.replaceChildren();
    content.scrollTop = 0;
    guide([]);
    if (!active()) return;
    loadActions();
    const { parts, groups } = data();
    for (const tab of tabs.children) tab.setAttribute('aria-pressed', String(tab.textContent === page));
    if (!groups.size) {
      content.append(el('p', 'Waiting for the robot’s topics and services…'));
      return;
    }
    const selected = parts.find(c => c.title === part) ?? groups.get(group);
    if (page === 'Parts') guide(parts, selected);
    if (selected) {
      content.append(button('‹ ' + page, () => navigate(page), 'learn-back'),
        el('h3', selected.title), el('p', selected.description));
      if (selected.part?.joint) content.append(el('code', selected.part.joint));
      const sample = example(selected);
      if (sample) content.append(tryExample(link, sample, cleanup));
      entryList(selected);
    } else if (page === 'Parts') {
      content.append(el('p', parts.length ? 'Pick a part on the robot or choose one here.' : 'Explore this robot through its program map.'));
      const list = el('div', '', 'learn-parts');
      for (const card of parts) list.append(button(card.title, () => { part = card.title; draw(); }));
      content.append(list);
    } else if (page === 'Map') {
      const map = programMap(groups, name => { group = name; draw(); });
      pulse = map.pulse;
      content.append(el('p', 'Programs share a message bus. Lines flash on live topics and calls from Mirror.'), map.box);
      // Listen for low-rate signals on the map. Media remains controlled by its own pane.
      for (const name of ['ears/sudden', 'controls/touch', 'air/state', 'room/presence', 'body/gesture']) {
        if (link.channelOf(name)) cleanup.push(link.subscribe(name, () => {}));
      }
    } else {
      const filter = el('input');
      filter.placeholder = 'Find a topic';
      filter.type = 'search';
      filter.setAttribute('aria-label', filter.placeholder);
      content.append(filter);
      for (const [key, card] of groups) {
        const n = card.entries.filter(e => e.kind === 'topic').length;
        if (!n) continue;
        const row = button(card.title, () => { group = key; draw(); }, 'learn-group');
        row.append(el('span', String(n)));
        content.append(row);
      }
      filter.oninput = () => {
        const query = filter.value.trim().toLowerCase();
        for (const row of content.querySelectorAll<HTMLElement>('.learn-group')) {
          const card = [...groups.values()].find(c => c.title === row.firstChild?.textContent);
          row.hidden = !card?.entries.some(e => e.kind === 'topic' && e.name.toLowerCase().includes(query));
        }
      };
    }
    if (toolsError) content.append(el('small', toolsError));
  }

  const observer = new MutationObserver(draw);
  for (const element of [panels, fold]) observer.observe(element, {attributes: true, attributeFilter: ['open', 'hidden']});
  draw();
  return {
    refresh() {
      if (![...link.services.values()].some(s => s.name === 'actions/tools')) {
        generation++;
        lookup = undefined;
        actions = [];
        toolsError = '';
      }
      draw();
    },
    pulse: (name: string, call = false) => pulse(name, call),
  };
}
