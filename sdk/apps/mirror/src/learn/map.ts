import type { Link } from '../link.ts';
import { program, reading, type Ports, type Profile } from './catalog.ts';
import { el, word, WORDS } from './ui.ts';

// The live map: what the robot senses, what it thinks about and what it does, as three rows of programs that glow
// when their news arrives, with each row's newest news in plain words. A robot's profile names its rows; without one, parts
// with readings sense, other parts act and every described program in between thinks.

export type Rows = { senses: Record<string, string>; thinks: Record<string, string>; does: Record<string, string> };
const ROWS: [keyof Rows, string][] = [['senses', 'Senses'], ['thinks', 'Thinks'], ['does', 'Does']];
// Pictures, sound and video stay off the map: they are large and too fast to read.
const MEDIA = /audio|jpeg|image|video|frame/;

export function rows(programs: Map<string, Ports>, profile: Profile): Rows {
  const keep = (row: Record<string, string>) => Object.fromEntries(Object.entries(row).filter(([name]) => programs.has(name)));
  if (profile.map) return { senses: keep(profile.map.senses), thinks: keep(profile.map.thinks), does: keep(profile.map.does) };
  const found: Rows = { senses: {}, thinks: {}, does: {} };
  const owned = new Set<string>();
  for (const part of profile.parts) {
    for (const name of part.programs) {
      owned.add(name);
      // A program behind several parts (one body, five joints) goes by its own name.
      const shared = profile.parts.filter(other => other.programs.includes(name)).length > 1;
      if (programs.has(name)) found[part.readings?.length ? 'senses' : 'does'][name] ??= shared ? name : part.title;
    }
  }
  for (const topic of Object.keys(profile.topics)) {
    const name = program(topic);
    if (!owned.has(name) && programs.has(name)) found.thinks[name] = name;
  }
  return found;
}

// How long a row's news line stays before another topic may replace it, and how long a topic must
// be quiet for its next message to count as an event that shows at once.
const HOLD = 4000;
const QUIET = 5000;
// The shortest time between two glows of one program's chip.
const GLOW = 2000;

export function liveMap(box: HTMLElement, link: Link, programs: Map<string, Ports>, profile: Profile, open: (name: string) => void) {
  const stops: (() => void)[] = [];
  const chips = new Map<string, HTMLElement>();
  const news = new Map<string, HTMLElement>();
  const map = el('div', '', 'learn-map');
  map.setAttribute('aria-label', 'Live map of the robot\'s programs');
  const found = rows(programs, profile);
  ROWS.forEach(([key, title], i) => {
    const names = Object.entries(found[key]);
    if (!names.length) return;
    if (i && map.childElementCount) map.append(el('div', i === 1 ? 'Listen ↓' : 'Ask · Do ↓', 'learn-flow'));
    const row = el('section', '', 'learn-stage');
    row.append(el('h4', title));
    const line = el('div', '', 'learn-row');
    // The row's newest news, in plain words with its topic in small print.
    const latest = el('p', '', 'learn-news');
    latest.setAttribute('aria-live', 'polite');
    latest.hidden = true;
    for (const [name, label] of names) {
      const chip = el('button', label, 'learn-chip');
      chip.append(el('small', name));
      chip.title = `Open ${name}`;
      chip.onclick = () => open(name);
      chips.set(name, chip);
      news.set(name, latest);
      line.append(chip);
    }
    row.append(line, latest);
    map.append(row);
  });
  const key = el('dl', '', 'learn-key');
  for (const [kind, , , about] of WORDS) {
    const count = [...programs.values()].reduce((sum, ports) => sum + ports[kind].length, 0);
    const term = el('dt');
    term.append(word(kind));
    key.append(term, el('dd', `${about} ${count} here.`));
  }
  box.append(map, key);

  // Glow a program when its news arrives; news that changes slowly also shows in words under its row.
  const last = new Map<string, number>();
  const shown = new Map<HTMLElement, { topic: string; at: number }>();
  const sent = new Map<string, string>();
  const glowed = new Map<HTMLElement, number>();
  const started = performance.now();
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  for (const name of chips.keys()) {
    for (const topic of programs.get(name)!.topics) {
      if (MEDIA.test(topic)) continue;
      stops.push(link.subscribe(topic, message => {
        const now = performance.now();
        const before = last.get(topic);
        last.set(topic, now);
        const chip = chips.get(name)!;
        // Glow for news, not for a steady state said again each second: a message that changed, at
        // most once every GLOW per program, or at once after a quiet spell.
        const state = JSON.stringify(message);
        const changed = sent.get(topic) !== state;
        sent.set(topic, state);
        const event = before === undefined || now - before > QUIET;
        if (!reduced && changed && (event || now - (glowed.get(chip) ?? -Infinity) > GLOW)) {
          glowed.set(chip, now);
          chip.animate([{ boxShadow: '0 0 0 3px #ffbd65', borderColor: '#ffbd65' }, {}], 600);
        }
        // Kept topics replay their last message on subscribe; streams arrive several times a second.
        if (now - started < 1500 || (before !== undefined && now - before < 500)) return;
        const text = (profile.fields[topic] && reading(profile.fields[topic], message)) || profile.topics[topic];
        if (!text) return;
        const latest = news.get(name)!;
        // The same news again changes nothing: a line that fades in on every repeat only blinks.
        const said = `${topic} ${text}`;
        if (latest.dataset.said === said) return;
        // Several steady topics of a row arrive together each second; a row keeps its line for HOLD
        // so it can be read. A topic that was quiet for a while (a clap, someone arriving) shows at once.
        const current = shown.get(latest);
        if (current && current.topic !== topic && now - current.at < HOLD && !event) return;
        latest.dataset.said = said;
        const tail = el('small', '');
        tail.append(word('topics'), ' ' + topic);
        latest.replaceChildren(el('span', `${chip.firstChild!.textContent}: `, 'learn-who'), text, tail);
        latest.hidden = false;
        // A new value of the topic already shown changes in place; a new topic fades in.
        if (current?.topic === topic) return;
        shown.set(latest, { topic, at: now });
        if (!reduced) latest.animate([{ opacity: 0, transform: 'translateY(-3px)' }, {}], 300);
      }));
    }
  }
  return () => { for (const stop of stops) stop(); };
}
