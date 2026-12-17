import { devices, type Device } from '../devices.ts';
import './learn.css';
import type { Link, Service } from '../link.ts';
import { openPanel } from '../panels.ts';
import { actions, catalog, connections, demo, descriptions, program, reading, simulations, type Part } from './catalog.ts';
import { picking } from './model.ts';
import { lessonCard, lessonList, type Lesson } from './lessons.ts';
import { liveMap, rows as mapRows } from './map.ts';
import { button, el, example, list, tour, word } from './ui.ts';

export function mountLearn(link: Link, id: string, discoverTools = true) {
  const profile = descriptions(id);
  const box = document.getElementById('learn-body')!;
  const pane = box.closest('details')!;
  const panels = document.getElementById('panels')!;
  const rows = document.getElementById('topics')!;
  let tools: Service | undefined;
  let names: string[] = [];
  let services: string[] = [];
  let advertisedTopics = new Set<string>();
  const about = { ...profile.topics, ...profile.services };
  let graph = catalog({ topics: [], services, actions: [] }, profile);
  let selected: Part | string | undefined;
  let map = false;
  let lessons = false;
  let lesson: Lesson | undefined;
  let query = '';
  const stops: (() => void)[] = [];
  const lines = new Map<string, HTMLElement>();
  const highlight = picking(document.querySelector('#stage')!, part => show(false, part));

  function show(network: boolean, item?: Part | string) {
    if (!network) query = '';
    lessons = false;
    map = network;
    selected = item;
    navigate();
    reveal();
  }

  // Bring the pane into view. When it is taller than the panels' scroll area (a phone), keep its
  // header and tabs in view rather than its bottom.
  function reveal() {
    let area = pane.parentElement;
    while (area && area.scrollHeight <= area.clientHeight) area = area.parentElement;
    pane.scrollIntoView({ block: area && pane.offsetHeight > area.clientHeight ? 'start' : 'nearest' });
  }

  // The new view replaces the button that opened it. Keep keyboard users in Learn,
  // without taking focus on a model click or a background update.
  function navigate() {
    const keyboard = box.querySelector('button:focus-visible');
    draw();
    box.scrollTop = 0;
    if (keyboard) {
      const back = box.querySelector<HTMLButtonElement>('.learn-nav + button');
      const active = box.querySelector<HTMLButtonElement>('.learn-nav [aria-pressed=true]');
      (back ?? active)?.focus({ preventScroll: true });
    }
  }

  function draw() {
    for (const stop of stops.splice(0)) stop();
    lines.clear();
    const visible = !panels.hidden && !pane.hidden && pane.open;
    const part = typeof selected === 'object' && graph.parts.includes(selected) ? selected : undefined;
    highlight(visible && !map ? graph.parts : [], part);
    if (!visible) return;
    const row = el('div', '', 'learn-row learn-nav');
    const taught = profile.lessons ?? [];
    const learn = (item?: Lesson) => { lessons = true; map = false; selected = undefined; lesson = item; navigate(); };
    row.append(button('Parts', () => show(false)), button('How it works', () => show(true)),
      ...(taught.length ? [button('Lessons', () => learn())] : []));
    row.children[lessons ? 2 : Number(map)].setAttribute('aria-pressed', 'true');
    box.replaceChildren(row);
    if (lessons) {
      highlight([], undefined);
      if (lesson) {
        const at = taught.indexOf(lesson);
        box.append(button('← All lessons', () => learn()));
        const simulated = link.info?.name === 'simulated lamp-bridge' && services.includes('sim/sense');
        stops.push(lessonCard(box, link, lesson, simulated, at + 1 < taught.length ? () => learn(taught[at + 1]) : undefined));
      } else {
        lessonList(box, taught, learn);
      }
      return;
    }
    if (!graph.programs.size) {
      box.append(el('p', 'Waiting for the robot…'));
      return;
    }
    if (part) {
      const ports = connections(graph.programs, part.programs);
      box.append(el('h3', part.title), el('p', part.about));
      const attempt = demo(part, ports, services, profile);
      const changes = simulations(part, link.info?.name, services);
      const blocked = part.device && !devices[part.device] ? part.device : undefined;
      for (const topic of part.readings ?? []) {
        if (!advertisedTopics.has(topic) || !profile.fields[topic]) continue;
        if (!ports.topics.includes(topic)) ports.topics.push(topic);
        if (blocked) continue;
        const line = el('div', '', 'learn-reading');
        line.title = topic;
        line.hidden = true;
        box.append(line);
        stops.push(link.subscribe(topic, message => {
          const text = reading(profile.fields[topic], message);
          if (text && text !== line.textContent) {
            line.textContent = text;
            line.hidden = false;
          }
        }));
      }
      if (changes.length) box.append(el('h4', 'Simulator'));
      const tries = [...changes, ...(attempt ? [attempt] : [])];
      if (tries.length) stops.push(example(box, link, tries, blocked));
      if (changes.length) ports.services.push('sim/sense');
      box.append(list(ports, about));
    } else if (!map) {
      box.append(el('p', graph.parts.length ? 'Click a part on the robot or choose one here.' : 'See How it works for available programs.'));
      const choices = el('div', '', 'learn-row');
      for (const item of graph.parts) choices.append(button(item.title, () => show(false, item)));
      box.append(choices);
      // The room's own events, one click each. A part's card shows the reading they change.
      const changes = graph.parts.flatMap(item => simulations(item, link.info?.name, services,
        item.device && !devices[item.device] ? item.device : undefined));
      if (changes.length) {
        box.append(el('h4', 'Try in the simulator'));
        stops.push(example(box, link, changes, undefined, false));
      }
    } else if (typeof selected === 'string' && graph.programs.has(selected)) {
      // Its plain name from the map, the parts that use it, then how it talks, each name in plain words.
      const name = selected;
      const found = mapRows(graph.programs, profile);
      const plain = found.senses[name] ?? found.thinks[name] ?? found.does[name];
      const title = el('h3', plain ?? selected);
      if (plain) title.append(el('small', selected, 'learn-program-name'));
      box.append(button('← All programs', () => { query = ''; show(true); }), title);
      const users = graph.parts.filter(part => part.programs.includes(name));
      if (users.length) {
        const row = el('div', '', 'learn-row');
        for (const part of users) row.append(button(part.title, () => show(false, part)));
        box.append(el('p', users.length > 1 ? 'Parts that use it:' : 'The part that uses it:', 'learn-users'), row);
      }
      box.append(list(graph.programs.get(selected)!, about));
    } else {
      box.append(el('p', 'Small programs run your robot. Each glows when its news arrives; click one to see how it talks.'));
      stops.push(liveMap(box, link, graph.programs, profile, name => show(true, name)));
      const every = el('details', '', 'learn-every');
      every.open = !!query;
      every.append(el('summary', `Every program (${graph.programs.size})`));
      const search = el('input');
      search.type = 'search';
      search.placeholder = 'Find a program';
      search.setAttribute('aria-label', 'Find a program or what it listens to, asks or does');
      search.value = query;
      const empty = el('p', 'No matching programs.');
      const groups = new Map<HTMLElement, string>();
      const filter = () => {
        query = search.value;
        const words = query.trim().toLowerCase();
        empty.hidden = false;
        for (const [group, keys] of groups) {
          group.hidden = !keys.includes(words);
          if (!group.hidden) empty.hidden = true;
        }
      };
      every.append(search, empty);
      const open = (name: string) => button(name, () => show(true, name));
      for (const [name, ports] of graph.programs) {
        const group = el('section', '', 'learn-group');
        group.append(open(name));
        for (const topic of ports.topics) {
          const edge = el('div', '', 'learn-edge');
          const target = profile.readers[topic];
          const line = el('span', topic);
          edge.append(word('topics'), line);
          if (target && graph.programs.has(target)) edge.append(open(target));
          lines.set(topic, line);
          group.append(edge);
        }
        for (const kind of ['services', 'actions'] as const) {
          for (const call of ports[kind]) {
            const edge = el('div', '', 'learn-edge');
            edge.append(word(kind), el('span', call));
            group.append(edge);
          }
        }
        groups.set(group, [name, ...ports.topics, ...ports.services, ...ports.actions].join(' ').toLowerCase());
        every.append(group);
      }
      box.append(every);
      search.oninput = filter;
      filter();
      stops.push(...Object.entries(profile.watch)
        .filter(([topic, key]) => lines.has(topic) && (!key || devices[key as Device]))
        .map(([topic]) => link.subscribe(topic, () => {})));
    }
  }

  const message = link.onMessage;
  link.onMessage = (topic, time) => {
    message(topic, time);
    const line = lines.get(topic);
    if (!line || line.closest('[hidden]') || line.getAnimations().length || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const flash = [{ color: '#ffbd65', borderColor: '#ffbd65' }, {}];
    line.animate(flash, 350);
    line.closest('section')!.firstElementChild!.animate(flash, 350);
  };

  function refresh() {
    services = [...link.services.values()].map(service => service.name);
    const topics = [...link.channels.values()].map(channel => channel.topic).sort();
    advertisedTopics = new Set(topics);
    graph = catalog({ topics, services, actions: names }, profile);
    draw();
  }
  const channels = link.onChannels;
  link.onChannels = () => {
    channels();
    // Keep the original rows, watches and filter. A heading belongs to the first visible row.
    for (const row of rows.querySelectorAll<HTMLElement>('.topic')) {
      const topic = row.dataset.topic!;
      if (row.querySelector('.learn-description')) continue;
      const words = topic.split('/').slice(1).join(' ').replaceAll('_', ' ');
      const summary = profile.topics[topic] ?? [program(topic), words].join(' · ');
      row.querySelector('.topic-head')!.append(el('small', summary, 'learn-description'));
    }
    headings();
    refresh();
  };
  function headings() {
    let previous = '';
    for (const row of rows.querySelectorAll<HTMLElement>('.topic')) {
      const group = program(row.dataset.topic!);
      if (!row.hidden && group !== previous) row.dataset.program = group;
      else delete row.dataset.program;
      if (!row.hidden) previous = group;
    }
  }
  document.getElementById('filter')!.addEventListener('input', headings);
  const advertised = link.onServices;
  link.onServices = () => {
    advertised();
    const current = [...link.services.values()].find(service => service.name === 'actions/tools');
    if (tools !== current) {
      tools = current;
      names = [];
      if (current && discoverTools) void link.call(current.name, {}).then(reply => {
        if (current !== tools) return;
        names = actions(reply);
        refresh();
      }).catch(() => { /* topics and services remain usable */ });
    }
    refresh();
  };
  const observer = new MutationObserver(draw);
  for (const node of [pane, panels]) observer.observe(node, { attributeFilter: ['hidden', 'open'] });
  // The room's moments can arrive after the lesson list: redraw the list (not a lesson under way) to offer them.
  const moments = document.getElementById('moments');
  if (moments) new MutationObserver(() => { if (lessons && !lesson) redraw(); }).observe(moments, { attributeFilter: ['hidden'] });

  // A redraw nobody asked for keeps a keyboard user's place: the same button, found again by its text.
  function redraw() {
    const focused = box.contains(document.activeElement) ? document.activeElement?.textContent : undefined;
    draw();
    if (focused) [...box.querySelectorAll<HTMLButtonElement>('button')].find(node => node.textContent === focused)?.focus({ preventScroll: true });
  }
  // The tour sits in Learn's header, so the views keep one row even in a narrow pane.
  const again = button('?', () => window.dispatchEvent(new Event('mirror:tour')));
  again.setAttribute('aria-label', 'Tour');
  again.title = 'Take the tour';
  again.className = 'learn-tour-button';
  // A click on it must not fold the pane, and a press must not start dragging it.
  again.addEventListener('click', event => { event.preventDefault(); event.stopPropagation(); });
  again.addEventListener('pointerdown', event => event.stopPropagation());
  pane.querySelector('summary')?.append(again);
  const taught = profile.lessons ?? [];
  tour(() => {
    openPanel('learn');
    if (taught.length) { lessons = true; map = false; selected = undefined; lesson = undefined; draw(); } else show(false);
  }, () => document.getElementById('lamp-name')?.textContent?.trim() || 'your robot', taught.length);
  draw();
  return (key: Device) => {
    if (map || !selected || (typeof selected === 'object' && selected.device === key)) draw();
  };
}
