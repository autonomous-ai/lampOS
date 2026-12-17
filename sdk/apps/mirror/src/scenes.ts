// Simulator-only controls. The bridge owns time, captions and verdicts.
// Every command is gated on this connection's simulator identity and services.
import type { Person } from './people.ts';
import type { Link } from './link.ts';
import type { LiveLamp } from './lamp.ts';
import { places } from './office.ts';
import { SHOTS, type Shot } from '../../lamp-school/src/lamp/stage.ts';

type Goal = { say: string; status?: string };
type Moment = { example?: string; name: string; title: string; promise?: string; scene?: string; lasts?: number; duration_s?: number;
  steps?: { at: number; shot?: Shot }[]; goals?: Goal[] };
type Stage = { scene?: string; moment?: string; elapsed_s?: number; duration_s?: number; playing?: boolean;
  paused?: boolean; speed?: number; goals?: Goal[]; caption?: string; shot?: string; people?: Person[] };
type File = { name?: string; moments?: Moment[] };
const text = (value: unknown) => typeof value === 'string' ? value.slice(0, 240) : '';
const list = <T>(value: T[] | undefined): T[] => Array.isArray(value) ? value.slice(0, 200).filter(Boolean) : [];
const seconds = (value?: number) => Math.min(86400, Math.max(0, Number(value) || 0));
const time = (value: number) => Math.floor(value / 60) + ':' + String(Math.floor(value % 60)).padStart(2, '0');
const canonical = (id: string) => id.replace(/^home-(morning|night)$/, 'home-office-$1');
const byId = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

export function scenePlayer(link: Link, lamp: LiveLamp | null, ready: Promise<boolean>) {
  const strip = byId('places'), toggle = byId('strip'), dock = byId('dock'), player = byId('moment');
  const select = byId<HTMLSelectElement>('moments'), speed = byId<HTMLSelectElement>('speed');
  const example = byId<HTMLInputElement>('example'), choice = byId('example-choice');
  const play = byId<HTMLButtonElement>('play'), progress = byId<HTMLProgressElement>('progress');
  const note = byId('scene-error'), heard = byId('heard'), goals = byId('goals');
  const narrow = matchMedia('(max-width: 759px)');
  const stops: (() => void)[] = [];
  let active = false, generation = 0, loaded = false, legacy = false;
  let current = '', moments: Moment[] = [], state: Stage = {}, shot = '';
  let fold = 0, previousGoals = '';
  const offered = (name: string) => [...link.services.values()].some(s => s.name === name);
  const report = (error?: unknown) => {
    note.hidden = !error;
    note.textContent = error instanceof Error ? error.message : text(error);
  };
  function cue(name: string) {
    if (shot === name || !(name === 'hero' || Object.hasOwn(SHOTS, name))) return;
    shot = name;
    lamp?.stage.shot(name as Shot);
  }
  function mark(id: string) {
    const name = canonical(id);
    if (current === name) return;
    current = name;
    lamp?.office.people.update([],0,0);
    lamp?.stage.setPlace(name);
    cue('hero');
    for (const button of cards) button.setAttribute('aria-pressed', String(button.dataset.place === name));
    toggle.textContent = narrow.matches ? 'Places' : 'Places · ' + (places.find(p => p.id === name)?.label ?? name);
    heard.textContent = '';
    moments = [];
    player.hidden = true;
    state = {};
  }
  function backdrop() {
    if (active) return;
    const h = new Date().getHours();
    mark(h >= 6 && h < 18 ? 'home-office-morning' : 'home-office-night');
  }
  function render() {
    const selected = moments.find(m => m.name === select.value);
    player.hidden = !active || !selected || !offered('sim/play');
    if (!selected) return;
    const same = state.moment === selected.name;
    const duration = seconds(selected.lasts ?? selected.duration_s ?? (same ? state.duration_s : 0));
    const elapsed = same ? seconds(state.elapsed_s) : 0;
    progress.max = duration || 1;
    progress.value = elapsed;
    byId('elapsed').textContent = time(elapsed);
    byId('duration').textContent = time(duration);
    byId('promise').textContent = text(selected.promise);
    const running = same && (state.playing || state.paused);
    play.textContent = running ? legacy ? 'Playing' : state.paused ? 'Resume' : 'Pause' : 'Play';
    play.disabled = !!running && legacy;
    choice.hidden = legacy || !text(selected.example);
    speed.title = running ? 'Choose the speed for Restart' : 'Choose the playback speed';
    const marks = list(same && state.goals?.length ? state.goals : selected.goals);
    const key = JSON.stringify([selected.name, marks, selected.steps, duration]);
    if (key === previousGoals) return;
    previousGoals = key;
    goals.replaceChildren(...marks.map(goal => {
      const item = document.createElement('span');
      const status = goal.status === 'met' || goal.status === 'missed' ? goal.status : 'pending';
      item.dataset.status = status;
      item.textContent = (status === 'met' ? '✓ ' : status === 'missed' ? '✕ ' : '… ') + text(goal.say);
      item.setAttribute('aria-label', status + ' ' + text(goal.say));
      return item;
    }));
    byId('ticks').replaceChildren(...list(selected.steps).map(step => {
      const tick = document.createElement('i');
      tick.style.left = Math.min(100, seconds(step.at) / (duration || 1) * 100) + '%';
      return tick;
    }));
  }
  function choices(items?: Moment[]) {
    const was = select.value;
    moments = list(items).filter(m => text(m.name) && (!m.scene || canonical(text(m.scene)) === current));
    select.replaceChildren(...moments.map(m => new Option(text(m.title) || text(m.name), text(m.name))));
    const chosen = state.moment || was;
    if (moments.some(m => m.name === chosen)) select.value = chosen;
    render();
  }
  function update(next: Stage) {
    if (!active || !next || typeof next !== 'object') return;
    if (text(next.scene)) mark(text(next.scene));
    if (next.moment && next.moment !== state.moment && moments.some(m => m.name === next.moment)) select.value = next.moment;
    if ((next.moment !== state.moment || state.speed !== next.speed) && [1, 2, 4].includes(next.speed ?? 0)) {
      speed.value = String(next.speed);
    }
    state = next;
    if (Array.isArray(next.people)) {
      byId('people').textContent = 'People ' + next.people.length;
      const rate = next.paused || !next.playing ? 0 : Math.min(4, seconds(next.speed ?? 1));
      lamp?.office.people.update(next.people, seconds(next.elapsed_s), rate);
    }
    if (text(next.caption)) {
      heard.textContent = text(next.caption);
      document.querySelector('#sim-speech p code')?.parentElement?.replaceChildren();
    }
    if (next.shot) cue(text(next.shot));
    else if (!next.playing && !next.paused) cue('hero');
    render();
  }
  async function command(name: string, request: object, receive: (reply: Stage & File) => void) {
    if (!active || !offered(name)) return;
    const epoch = generation;
    report();
    try {
      const response = await link.call(name, request);
      if (epoch === generation && response && typeof response === 'object') receive(response);
    } catch (error) { if (epoch === generation) report(error); }
  }
  function choose(id: string) {
    if (!active) return;
    if (!offered('sim/scene')) mark(id);
    else void command('sim/scene', legacy ? { name: id.replace('home-office-', 'home-') } : { scene: id }, next => {
      if (text(next.scene)) update(next);
      if (legacy) catalogue();
    });
    show(false);
  }
  const cards = places.map(place => {
    const button = document.createElement('button');
    button.dataset.place = place.id;
    button.style.backgroundColor = place.sky;
    const picture = document.createElement('canvas');
    picture.width = 128;
    picture.height = 72;
    button.append(picture, place.label);
    button.onclick = () => choose(place.id);
    strip.append(button);
    return button;
  });
  let pictures = false;
  function show(open: boolean) {
    clearTimeout(fold);
    strip.hidden = !open;
    toggle.setAttribute('aria-expanded', String(open));
    if (!open) return;
    fold = window.setTimeout(() => show(false), 4000);
    if (pictures || !lamp) return;
    pictures = true;
    void ready.then(ok => {
      if (ok && active) {
        lamp.office.thumbnails(cards);
        if (!strip.hidden) show(true);
      } else pictures = false;
    });
  }
  narrow.addEventListener('change', () => {
    show(false);
    toggle.textContent = narrow.matches ? 'Places' : 'Places · ' + (places.find(p => p.id === current)?.label ?? current);
  });
  toggle.onclick = () => show(strip.hidden);
  strip.onpointermove = () => show(true);
  strip.addEventListener('focusin', () => show(true));
  const restart = () => {
    if (!select.value) return;
    const request = legacy ? { name: select.value } :
      { moment: select.value, ...(!choice.hidden && example.checked ? { example: true } : {}) };
    void command('sim/play', { ...request, speed: Number(speed.value) }, update);
  };
  select.onchange = render;
  play.onclick = () => {
    if (state.moment === select.value && (state.playing || state.paused)) {
      void command('sim/play', { pause: !state.paused }, update);
    } else restart();
  };
  byId('restart').onclick = restart;
  function catalogue() {
    const before = current;
    void command(legacy ? 'sim/scenes' : 'sim/play', {}, file => {
      if (current === before && !moments.length) choices(file.moments);
    });
  }
  function services() {
    if (!active || loaded || !offered('sim/play')) return;
    loaded = true;
    legacy = offered('sim/scenes') && !link.channelOf('sim/stage');
    catalogue();
    render();
  }
  function connect(on: boolean) {
    byId('backdrop').hidden = on || link.state.phase !== 'open';
    if (on === active) return;
    generation++;
    active = on;
    loaded = legacy = false;
    for (const stop of stops.splice(0)) stop();
    dock.hidden = byId('chips').hidden = !on;
    current = '';
    report();
    if (!on) {
      for (const id of ['people','level','air']) byId(id).textContent = '';
      show(false);
      backdrop();
      return;
    }
    mark(places[0].id);
    show(!narrow.matches);
    stops.push(link.subscribe('sim/scene', message => {
      const file = message as File & Stage;
      if (!file) return;
      if (text(file.name)) {
        mark(text(file.name));
        choices(file.moments);
      } else if (text(file.scene)) {
        const changed = current !== canonical(text(file.scene));
        update(file);
        if (changed && legacy) catalogue();
      }
    }), link.subscribe('sim/stage', message => update(message as Stage)),
    link.subscribe('room/presence', m => { if (!state.people) byId('people').textContent = (m as {someone?:boolean})?.someone ? 'Present' : 'Away'; }),
    link.subscribe('ears/level', m => { byId('level').textContent = Math.round((m as {level_db:number}).level_db) + ' dB'; }),
    link.subscribe('air/state', m => { byId('air').textContent = 'CO₂ ' + Number((m as {co2_ppm:number}).co2_ppm); }));
    services();
  }
  function key(event: KeyboardEvent) {
    const k = event.key;
    if (k === ' ' && (event.target as Element)?.closest?.('button,summary')) return;
    if (k === ' ' && !player.hidden) play.click();
    else if (k.toLowerCase() === 'r' && !player.hidden) restart();
    else if (/^[0-9]$/.test(k)) cards[(Number(k) + 9) % 10]?.click();
    else if (k === 'ArrowLeft' || k === 'ArrowRight') {
      const i = places.findIndex(place => place.id === current);
      cards[(i + (k === 'ArrowLeft' ? -1 : 1) + cards.length) % cards.length].click();
    } else return;
    event.preventDefault();
  }
  backdrop();
  window.setInterval(backdrop, 60_000);
  return { connect, key, services };
}
