import { devices } from './devices.ts';
import type { Link } from './link.ts';
import './moments.css';

const room = 'home-office-morning';
const names = ['focus-timer', 'build-light', 'rubber-duck'];
const marks = { pending: '…', met: '✓', missed: '×' };
type Stage = {
  scene: string; moment: string | null; run: number; step: number;
  playing: boolean; paused: boolean; speed: number; elapsed_s: number; duration_s: number;
  caption: string; people: { speaking: boolean }[];
  goals: { say: string; status: keyof typeof marks }[];
};
type Scene = { name: string; moments: { name: string; title: string }[] };

const time = (s: number) => Math.floor(s / 60) + ':' + String(Math.floor(s % 60)).padStart(2, '0');

export function mountMoments(link: Link) {
  const root = document.createElement('section');
  root.id = 'moments';
  root.hidden = true;
  root.setAttribute('aria-label', 'Moments');
  root.innerHTML = `
    <p role="status"></p>
    <button class="pill" aria-expanded="false">▶  Moments</button>
    <fieldset hidden>
      <div>
        <button class="play" aria-label="Play">▶</button>
        <select aria-label="Moment"></select>
        <label class="timeline">
          <progress aria-label="Moment progress"></progress>
          <span></span>
        </label>
        <select aria-label="Playback speed" title="Start from the beginning at this speed">
          <option value="1">1×</option><option value="2">2×</option><option value="4">4×</option>
        </select>
        <button aria-label="Restart" title="Restart">↺</button>
        <button aria-label="Fold moments" title="Fold moments">−</button>
      </div>
      <ul aria-label="Goals" aria-live="polite"></ul>
    </fieldset>`;
  document.body.append(root);
  const pill = root.querySelector('button')!;
  const controls = root.querySelector('fieldset')!;
  const [play, restart, fold] = controls.querySelectorAll('button');
  const [choice, speed] = controls.querySelectorAll('select');
  const progress = controls.querySelector('progress')!;
  const clock = controls.querySelector('span')!;
  const goals = controls.querySelector('ul')!;
  const caption = root.querySelector('p')!;
  let stage: Stage | undefined;
  let available: string[] = [];
  let error = '';
  let lastGoals = '';
  let stop: (() => void) | undefined;
  let speaking: SpeechSynthesisUtterance | undefined;

  function expand(open: boolean) {
    pill.hidden = open;
    pill.setAttribute('aria-expanded', String(open));
    controls.hidden = !open;
  }
  pill.onclick = () => { expand(true); choice.focus(); };
  fold.onclick = () => { expand(false); pill.focus(); };

  function render() {
    root.hidden = !available.length || stage?.scene !== room;
    if (!stage || root.hidden) return;
    const active = stage.moment && available.includes(stage.moment) ? stage : undefined;
    const running = active?.playing && !active.paused;
    choice.value = active?.moment ?? '';
    play.textContent = running ? 'Ⅱ' : '▶';
    play.ariaLabel = play.title = running ? 'Pause' : active?.paused ? 'Resume' : 'Play';
    restart.disabled = !active;
    const elapsed = active?.elapsed_s ?? 0;
    const duration = active?.duration_s ?? 0;
    progress.max = duration || 1;
    progress.value = elapsed;
    clock.textContent = time(elapsed) + ' / ' + time(duration);
    const line = error || active?.caption?.replace(/^You says: /, 'You · ') || '';
    if (caption.textContent !== line) caption.textContent = line;
    const results = active?.goals ?? [];
    const key = JSON.stringify(results);
    if (key === lastGoals) return;
    lastGoals = key;
    goals.replaceChildren(...results.map(({ say, status }) => {
      const item = document.createElement('li');
      item.dataset.status = status;
      item.textContent = marks[status] + ' ' + say;
      item.ariaLabel = say + ', ' + status;
      return item;
    }));
  }

  function silence() {
    if (speaking) window.speechSynthesis.cancel();
    speaking = undefined;
  }

  function update(next: Stage) {
    const changed = stage?.run !== next.run || stage?.scene !== next.scene;
    const step = changed || stage?.step !== next.step;
    stage = next;
    if (changed) {
      silence();
      error = '';
      expand(!!next.moment);
    }
    if (next.moment && speed.value !== String(next.speed)) {
      speed.querySelector('[data-external]')?.remove();
      if (![1, 2, 4].includes(next.speed)) {
        const rate = new Option(next.speed + '×', String(next.speed));
        rate.dataset.external = '';
        speed.add(rate);
      }
      speed.value = String(next.speed);
    }
    render();
    if (!devices.speaker || root.hidden || !available.includes(next.moment ?? '') || !next.playing || next.paused) return silence();
    // A say step carries the whole sentence before voice/heard begins sending partial words.
    if (!step || !next.people?.some(person => person.speaking) || !window.speechSynthesis) return;
    const words = next.caption?.split(' says: ')[1];
    if (!words) return;
    silence();
    const voice = new SpeechSynthesisUtterance(words);
    voice.rate = Math.min(2, next.speed);
    voice.onend = voice.onerror = () => { if (speaking === voice) speaking = undefined; };
    speaking = voice;
    window.speechSynthesis.speak(voice);
  }

  async function command(request: object) {
    if (controls.disabled) return;
    const session = stop;
    controls.disabled = true;
    error = '';
    try {
      // The kept stage also reaches other tabs and clients. Use just that stream for playback.
      await link.call('sim/play', request);
    } catch (reason) {
      if (session === stop) error = reason instanceof Error ? reason.message : String(reason);
    } finally {
      if (session === stop) {
        controls.disabled = false;
        render();
      }
    }
  }
  const start = () => command({ moment: choice.value || available[0], speed: Number(speed.value) || 1 });
  choice.onchange = () => choice.value ? start() : command({ stop: true });
  play.onclick = () => stage?.playing ? command({ pause: !stage.paused }) : start();
  restart.onclick = start;
  // #11335 sets speed at the start of a run. Don't simulate a different clock locally.
  speed.onchange = () => { if (choice.value) void start(); };

  return (live = false) => {
    if (live && stage?.moment && link.state.phase === 'open') {
      void link.call('sim/play', {stop:true}).catch(() => {});
    }
    const enabled = !live && [...link.services.values()].some(service => service.name === 'sim/play');
    if (enabled === !!stop) return;
    if (!enabled) {
      stop?.();
      stop = undefined;
      silence();
      stage = undefined;
      available = [];
      controls.disabled = false;
      root.hidden = true;
      return;
    }
    const sceneOff = link.subscribe('sim/scene', message => {
      const scene = message as Scene;
      const titles = new Map(scene?.name === room && Array.isArray(scene.moments) ? scene.moments.map(m => [m.name, m.title]) : []);
      available = names.filter(name => titles.has(name));
      choice.replaceChildren(new Option('None: just the room', ''),
        ...available.map(name => new Option(titles.get(name), name)));
      render();
    });
    const stageOff = link.subscribe('sim/stage', message => {
      const next = message as Stage;
      if (typeof next?.scene === 'string' && Array.isArray(next.goals)) update(next);
    });
    stop = () => { sceneOff(); stageOff(); };
  };
}
