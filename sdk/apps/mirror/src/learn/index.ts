import { devices, type Device } from '../devices.ts';
import './learn.css';
import type { Link, Service } from '../link.ts';
import { openPanel } from '../panels.ts';
import { actions, catalog, connections, demo, descriptions, program, simulations, type Part } from './catalog.ts';
import { picking } from './model.ts';
import { button, el, example, list, tour } from './ui.ts';

export function mountLearn(link: Link, id: string) {
  const profile = descriptions(id);
  const box = document.getElementById('learn-body')!;
  const pane = box.closest('details')!;
  const panels = document.getElementById('panels')!;
  const rows = document.getElementById('topics')!;
  let tools: Service | undefined;
  let names: string[] = [];
  let services: string[] = [];
  let graph = catalog({ topics: [], services, actions: [] }, profile);
  let selected: Part | string | undefined;
  let map = false;
  let stop = () => {};
  const lines = new Map<string, HTMLElement>();
  const highlight = picking(document.querySelector('#stage')!, part => show(false, part));

  function show(network: boolean, item?: Part | string) {
    map = network;
    selected = item;
    draw();
    box.scrollTop = 0;
    pane.scrollIntoView({ block: 'nearest' });
  }

  function draw() {
    stop();
    lines.clear();
    const visible = !panels.hidden && !pane.hidden && pane.open;
    const part = typeof selected === 'object' && graph.parts.includes(selected) ? selected : undefined;
    highlight(visible && !map ? graph.parts : [], part);
    if (!visible) return;
    const row = el('div', '', 'learn-row');
    row.append(button('Parts', () => show(false)), button('How it works', () => show(true)),
      button('Tour', () => window.dispatchEvent(new Event('mirror:tour'))));
    row.children[Number(map)].setAttribute('aria-pressed', 'true');
    box.replaceChildren(row);
    if (!graph.programs.size) {
      box.append(el('p', 'Waiting for robot declarations…'));
      return;
    }
    if (part) {
      const ports = connections(graph.programs, part.programs);
      box.append(el('h3', part.title), el('p', part.about));
      const attempt = demo(part, ports, services, profile);
      const changes = simulations(part, link.info?.name, services);
      const blocked = part.device && !devices[part.device] ? part.device : undefined;
      if (changes.length) box.append(el('h4', 'Simulator'));
      const tries = [...changes, ...(attempt ? [attempt] : [])];
      if (tries.length) stop = example(box, link, tries, blocked);
      if (changes.length) ports.services.push('sim/sense');
      box.append(list(ports));
    } else if (!map) {
      box.append(el('p', graph.parts.length ? 'Pick a part on the robot or choose one here.' : 'See How it works for available programs.'));
      const choices = el('div', '', 'learn-row');
      for (const item of graph.parts) choices.append(button(item.title, () => show(false, item)));
      box.append(choices);
    } else if (typeof selected === 'string' && graph.programs.has(selected)) {
      box.append(el('h3', selected), list(graph.programs.get(selected)!));
    } else {
      box.append(el('p', 'Lines flash on messages Mirror receives. Select a program for details.'));
      const open = (name: string) => button(name, () => show(true, name));
      for (const [name, ports] of graph.programs) {
        const group = el('section', '', 'learn-group');
        const source = open(name);
        group.append(source);
        for (const topic of ports.topics) {
          const edge = el('div', '', 'learn-edge');
          const target = profile.readers[topic];
          const line = el('span', topic);
          edge.append(line, target && graph.programs.has(target) ? open(target) : el('small', 'Mirror'));
          lines.set(topic, line);
          group.append(edge);
        }
        for (const call of [...ports.services, ...ports.actions]) group.append(el('small', '↳ ' + call + '()'));
        box.append(group);
      }
      const watches = Object.entries(profile.watch)
        .filter(([topic, key]) => lines.has(topic) && (!key || devices[key as Device]))
        .map(([topic]) => link.subscribe(topic, () => {}));
      stop = () => watches.forEach(cancel => cancel());
    }
  }

  const message = link.onMessage;
  link.onMessage = (topic, time) => {
    message(topic, time);
    const line = lines.get(topic);
    if (!line || line.getAnimations().length || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const flash = [{ color: '#ffbd65', borderColor: '#ffbd65' }, {}];
    line.animate(flash, 350);
    line.closest('section')!.firstElementChild!.animate(flash, 350);
  };

  function refresh() {
    services = [...link.services.values()].map(service => service.name);
    const topics = [...link.channels.values()].map(channel => channel.topic).sort();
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
      if (current) void link.call(current.name, {}).then(reply => {
        if (current !== tools) return;
        names = actions(reply);
        refresh();
      }).catch(() => { /* topics and services remain usable */ });
    }
    refresh();
  };
  const observer = new MutationObserver(draw);
  for (const node of [pane, panels]) observer.observe(node, { attributeFilter: ['hidden', 'open'] });
  tour(() => { openPanel('learn'); show(false); });
  draw();
  return (key: Device) => {
    if (map || (typeof selected === 'object' && selected.device === key)) draw();
  };
}
