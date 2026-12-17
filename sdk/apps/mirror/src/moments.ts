import { devices } from './devices.ts';
import type { Link } from './link.ts';
import { checklist, momentCaption, score, spokenWords, voiceFor, type Item, type Rule, type Status } from './moment-text.ts';
import './moments.css';

// One player for every room: before a run a card with the story, at most three goals and
// three ways in; while it plays the story as a caption and a live checklist; after it the
// result, one hint per miss, Try again and Clip.
type Stage = {
  scene: string; moment: string | null; run: number; step: number;
  playing: boolean; paused: boolean; speed: number; elapsed_s: number; duration_s: number;
  caption: string; people?: { id?: string; name?: string; speaking: boolean }[];
  goals: { say: string; status: Status }[];
};
type Moment = { name: string; title: string; lasts?: number; story?: string; promise?: string;
  example?: string; starter?: string[]; goals?: Rule[] };
type Scene = { name: string; moments: Moment[] };
type Mode = 'example' | 'program';

const time = (s: number) => Math.floor(s / 60) + ':' + String(Math.floor(s % 60)).padStart(2, '0');

function button(label: string, action: () => void, className = '') {
  const b = document.createElement('button');
  b.type = 'button';
  b.textContent = label;
  b.className = className;
  b.onclick = action;
  return b;
}

export function mountMoments(link: Link) {
  const root = document.createElement('section');
  root.id = 'moments';
  root.hidden = true;
  root.setAttribute('aria-label', 'Moments');
  root.innerHTML = `
    <p class="caption" role="status"></p>
    <button class="pill" type="button" aria-expanded="false">▶  Moments</button>
    <div class="player" hidden>
      <article class="card" aria-live="polite">
        <h2></h2>
        <p class="story"></p>
        <p class="lead"></p>
        <ul class="goals"></ul>
        <div class="actions"></div>
        <p class="note"></p>
        <div class="starter" hidden>
          <pre tabindex="0" aria-label="Starter code"><code></code></pre>
          <p class="note" role="status"></p>
        </div>
      </article>
      <fieldset class="bar">
        <div>
          <button class="play" type="button" aria-label="Play">▶</button>
          <select aria-label="Moment"></select>
          <label class="timeline">
            <progress aria-label="Moment progress"></progress>
            <span class="clock"></span>
          </label>
          <span class="room-time" title="Time in the room"></span>
          <select aria-label="Playback speed" title="Start from the beginning at this speed">
            <option value="1">1×</option><option value="2">2×</option><option value="4">4×</option>
          </select>
          <button type="button" aria-label="Restart" title="Restart">↺</button>
          <button type="button" aria-label="Fold moments" title="Fold moments">−</button>
        </div>
        <ul class="live" aria-label="Goals"></ul>
      </fieldset>
    </div>`;
  document.body.append(root);
  const $ = <T extends Element>(selector: string) => root.querySelector<T>(selector)!;
  const pill = $<HTMLButtonElement>('.pill');
  const player = $<HTMLDivElement>('.player');
  const card = $<HTMLElement>('.card');
  const bar = $<HTMLFieldSetElement>('.bar');
  const [play, restart, fold] = bar.querySelectorAll('button');
  const [choice, speed] = bar.querySelectorAll('select');
  const progress = $<HTMLProgressElement>('progress');
  const clock = $<HTMLSpanElement>('.clock');
  const roomTime = $<HTMLSpanElement>('.room-time');
  const live = $<HTMLUListElement>('.live');
  const caption = $<HTMLParagraphElement>('.caption');
  const starter = $<HTMLDivElement>('.starter');
  let scene: Scene | undefined;
  let stage: Stage | undefined;
  let chosen = '';
  let error = '';
  let story = '';
  // A person's own words show in the heard blue, as in the Sound pane.
  let heard = false;
  let lastCard = '';
  let lastLive = '';
  const modes = new Map<number, Mode>();
  let lastMode: Mode = 'program';
  const runs = new Map<number, { since: number; until?: number }>();
  const uncaptured = new Set<number>();
  let stop: (() => void) | undefined;
  let speaking: SpeechSynthesisUtterance | undefined;

  const moment = () => scene?.moments.find(m => m.name === chosen);
  const mine = () => !!stage && stage.scene === scene?.name && !!chosen && stage.moment === chosen;

  function expand(open: boolean) {
    pill.hidden = open;
    pill.setAttribute('aria-expanded', String(open));
    player.hidden = !open;
  }
  pill.onclick = () => { expand(true); choice.focus(); };
  fold.onclick = () => { expand(false); pill.focus(); };

  function phase(): 'before' | 'playing' | 'after' {
    if (!mine() || !stage) return 'before';
    if (stage.playing) return 'playing';
    return stage.elapsed_s >= stage.duration_s && stage.run ? 'after' : 'before';
  }

  function items(): Item[] {
    const m = moment();
    const rules = m?.goals ?? [];
    const results = mine() ? stage!.goals : [];
    return checklist(rules, results, m?.lasts ?? stage?.duration_s ?? 0);
  }

  async function copyStarter() {
    const m = moment();
    if (!m?.starter) return;
    const code = m.starter.join('\n') + '\n';
    starter.hidden = false;
    starter.querySelector('code')!.textContent = code;
    const note = starter.querySelector('.note')!;
    try {
      await navigator.clipboard.writeText(code);
      note.textContent = `Copied. Save it as ${m.name.replace(/-/g, '_')}.py, run it, then press Try my program.`;
    } catch {
      note.textContent = 'Select the code to copy it. Run it, then press Try my program.';
    }
  }

  function clip() {
    const m = moment();
    const run = stage && runs.get(stage.run);
    const { met, total } = score(items());
    const detail = { moment: chosen, title: m?.title ?? chosen, score: `${met}/${total}`,
      since: run?.since, until: run?.until ?? performance.now() };
    const event = new CustomEvent('mirror:clip', { cancelable: true, detail });
    // The replay module claims the event when it captured this run, and opens its clip panel.
    if (window.dispatchEvent(event) && stage) {
      uncaptured.add(stage.run);
      lastCard = '';
      render();
    }
  }

  function renderCard() {
    const m = moment();
    const now = phase();
    const list = items();
    const { met, total, all } = score(list);
    const mode = mine() ? modes.get(stage!.run) ?? 'program' : lastMode;
    const missing = mine() && uncaptured.has(stage!.run);
    const key = JSON.stringify([chosen, now, list, mode, missing, scene?.name]);
    card.hidden = !m || now === 'playing';
    if (key === lastCard) return;
    lastCard = key;
    if (!m) return;
    card.dataset.phase = now;
    card.querySelector('h2')!.textContent = m.title;
    card.querySelector('.story')!.textContent = m.story || m.promise || '';
    const lead = card.querySelector('.lead')!;
    const goals = card.querySelector('.goals')!;
    const actions = card.querySelector('.actions')!;
    const note = card.querySelector('.note')!;
    const example = !!m.example;
    if (now === 'after') {
      lead.textContent = (mode === 'example' ? 'The example: ' : '') + `${met} of ${total} ✓` + (all ? ' Nice!' : '');
      goals.replaceChildren(...list.map(item => {
        const li = document.createElement('li');
        li.dataset.status = item.status;
        li.textContent = (item.status === 'met' ? '✓ ' : '○ ') + item.say;
        if (item.status !== 'met' && item.hint) {
          const hint = document.createElement('small');
          hint.textContent = item.hint;
          li.append(hint);
        }
        return li;
      }));
      const buttons = mode === 'example'
        ? [button('▶ Try my program', () => start('program'), 'primary'), button('↺ Watch again', () => start('example'))]
        : [button('↺ Try again', () => start('program'), 'primary'),
          ...example && !all ? [button('▶ Watch the example', () => start('example'))] : []];
      if (!missing) buttons.push(button('🎬 Clip', clip));
      if (m.starter && (mode === 'example' || !all)) buttons.push(button('</> Starter code', () => void copyStarter()));
      actions.replaceChildren(...buttons);
      note.textContent = missing ? 'This run was not captured, so there is no clip of it.'
        : mode === 'example' ? 'Now run your own program and try it.' : '';
    } else {
      lead.textContent = list.length ? 'Your robot should:' : '';
      goals.replaceChildren(...list.map(item => {
        const li = document.createElement('li');
        li.textContent = item.say;
        return li;
      }));
      actions.replaceChildren(
        ...example ? [button('▶ Watch the example', () => start('example'))] : [],
        button('▶ Try my program', () => start('program'), 'primary'),
        ...m.starter ? [button('</> Starter code', () => void copyStarter())] : []);
      note.textContent = 'Start your program first, so it is listening when the moment begins.';
    }
  }

  function renderLive() {
    const list = phase() === 'playing' ? items() : [];
    const key = JSON.stringify(list.map(item => item.status === 'met'));
    if (key === lastLive) return;
    lastLive = key;
    // While playing only ticks show: a miss stays open until the result card explains it.
    live.replaceChildren(...list.map(item => {
      const li = document.createElement('li');
      const met = item.status === 'met';
      li.dataset.status = met ? 'met' : 'open';
      li.textContent = (met ? '✓ ' : '○ ') + item.say;
      li.ariaLabel = item.say + (met ? ', done' : ', not yet');
      return li;
    }));
  }

  function render() {
    root.hidden = !scene?.moments.length || !stage || stage.scene !== scene.name;
    if (root.hidden) return;
    if (chosen && !moment()) chosen = '';
    if (choice.value !== chosen) choice.value = chosen;
    const now = phase();
    const active = mine() ? stage! : undefined;
    const running = active?.playing && !active.paused;
    play.textContent = running ? 'Ⅱ' : '▶';
    play.ariaLabel = play.title = running ? 'Pause' : active?.paused ? 'Resume' : chosen ? 'Try my program' : 'Play';
    restart.disabled = !active;
    const duration = active?.duration_s ?? moment()?.lasts ?? 0;
    const elapsed = active?.elapsed_s ?? 0;
    progress.max = duration || 1;
    progress.value = elapsed;
    clock.textContent = time(elapsed) + ' / ' + time(duration);
    roomTime.hidden = now !== 'playing';
    player.dataset.phase = now;
    const tag = now === 'playing' && modes.get(active!.run) === 'example' ? 'Example · ' : '';
    const line = error || (now === 'playing' ? tag + story : '');
    if (caption.textContent !== line) caption.textContent = line;
    caption.classList.toggle('heard', heard && !error && now === 'playing');
    renderCard();
    renderLive();
  }

  function silence() {
    if (speaking) window.speechSynthesis.cancel();
    speaking = undefined;
  }

  function update(next: Stage) {
    const changed = stage?.run !== next.run || stage?.scene !== next.scene;
    const step = changed || stage?.step !== next.step;
    const was = stage;
    stage = next;
    if (changed) {
      silence();
      error = '';
      starter.hidden = true;
      // A run started elsewhere (another tab, the CLI) brings its moment here.
      if (next.moment) {
        chosen = next.moment;
        expand(true);
      }
      story = moment()?.story ?? '';
      heard = false;
      if (next.playing) runs.set(next.run, { since: performance.now() });
    }
    if (was?.playing && !next.playing && !changed) {
      const run = runs.get(next.run);
      if (run) run.until = performance.now();
    }
    if (step && next.caption) {
      const line = momentCaption(next.caption);
      if (line) {
        story = line;
        heard = !!spokenWords(next.caption);
      }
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
    if (!devices.speaker || root.hidden || !mine() || !next.playing || next.paused) return silence();
    // A say step carries the whole sentence before voice/heard begins sending partial words.
    if (!step || !next.people?.some(person => person.speaking) || !window.speechSynthesis) return;
    const words = spokenWords(next.caption ?? '');
    if (!words) return;
    silence();
    const voice = new SpeechSynthesisUtterance(words);
    const who = next.people.find(person => person.speaking);
    const chosenVoice = voiceFor(who?.id ?? who?.name ?? 'you', window.speechSynthesis.getVoices());
    if (chosenVoice) {
      voice.voice = chosenVoice;
      voice.lang = chosenVoice.lang;
    }
    voice.rate = Math.min(2, next.speed);
    voice.onend = voice.onerror = () => { if (speaking === voice) speaking = undefined; };
    speaking = voice;
    window.speechSynthesis.speak(voice);
  }

  async function command(request: Record<string, unknown>) {
    if (bar.disabled) return;
    const session = stop;
    bar.disabled = true;
    card.inert = true;
    error = '';
    try {
      // The kept stage also reaches other tabs and clients. Use just that stream for playback.
      const result = await link.call('sim/play', request) as Partial<Stage> | undefined;
      if (typeof result?.run === 'number' && 'moment' in request) {
        modes.set(result.run, request.example ? 'example' : 'program');
      }
    } catch (reason) {
      if (session === stop) error = reason instanceof Error ? reason.message : String(reason);
    } finally {
      if (session === stop) {
        bar.disabled = false;
        card.inert = false;
        lastCard = '';
        render();
      }
    }
  }
  function start(mode: Mode = lastMode) {
    const name = chosen || scene?.moments[0]?.name;
    if (!name) return;
    chosen = name;
    lastMode = mode;
    const request: Record<string, unknown> = { moment: name, speed: Number(speed.value) || 1 };
    if (mode === 'example') request.example = true;
    void command(request);
  }
  choice.onchange = () => {
    chosen = choice.value;
    starter.hidden = true;
    lastMode = 'program';
    // Choosing only opens the card. Stop a run in progress so the room is calm while reading.
    if (!chosen || stage?.playing) void command({ stop: true });
    if (!chosen) expand(false);
    lastCard = '';
    render();
  };
  play.onclick = () => mine() && stage?.playing ? void command({ pause: !stage.paused }) : start();
  restart.onclick = () => start(mine() ? modes.get(stage!.run) ?? 'program' : lastMode);
  // #11335 sets speed at the start of a run. Don't simulate a different clock locally.
  speed.onchange = () => { if (mine() && stage?.playing) start(modes.get(stage.run) ?? 'program'); };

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
      stage = scene = undefined;
      bar.disabled = false;
      card.inert = false;
      root.hidden = true;
      return;
    }
    const sceneOff = link.subscribe('sim/scene', message => {
      const next = message as Scene;
      scene = typeof next?.name === 'string' && Array.isArray(next.moments) ? next : undefined;
      choice.replaceChildren(new Option('None: just the room', ''),
        ...(scene?.moments ?? []).map(m => new Option(m.title, m.name)));
      lastCard = '';
      render();
    });
    const stageOff = link.subscribe('sim/stage', message => {
      const next = message as Stage;
      if (typeof next?.scene === 'string' && Array.isArray(next.goals)) update(next);
    });
    const clockOff = link.subscribe('sim/clock', message => {
      const { time: at, rate } = message as { time?: string; rate?: number };
      if (typeof at !== 'string') return;
      // Show the room's own speed-ups (the run's 2× or 4× is already on the speed control).
      const fast = typeof rate === 'number' && stage?.speed ? Math.round(rate / stage.speed) : 1;
      roomTime.textContent = at.replace(/^0/, '') + (fast > 1 ? ` ⏩ ×${fast}` : '');
    });
    stop = () => { sceneOff(); stageOff(); clockOff(); };
  };
}
