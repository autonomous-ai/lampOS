import { devices } from './devices.ts';
import type { Link } from './link.ts';
import { checklist, jsHint, momentCaption, pcmSamples, sayStep, score, simVoiceName, voiceFor, type Item, type Rule, type Say, type Status } from './moment-text.ts';
import { replayAudio } from './replay-audio.ts';
import './moments.css';

// One player for every room: before a run a card with the story, at most three goals and
// three ways in; while it plays the story as a caption and a live checklist; after it the
// result, one hint per miss, Try again and Clip.
type Stage = {
  scene: string; moment: string | null; run: number; step: number;
  playing: boolean; paused: boolean; speed: number; elapsed_s: number; duration_s: number;
  caption: string; people?: { id?: string; name?: string; speaking: boolean; request?: number }[];
  /** Whether this run is the bundled example (simulators since #11348); absent on older ones. */
  example?: boolean;
  goals: { say: string; status: Status }[];
};
type Level = 'easy' | 'normal' | 'expert';
type Moment = { name: string; title: string; lasts?: number; story?: string; promise?: string; level?: Level;
  example?: string; starter?: string[]; starter_js?: string[]; answer?: string[]; answer_js?: string[];
  goals?: Rule[]; steps?: Say[] };
type Scene = { name: string; moments: Moment[]; place?: { people?: { id: string; name?: string }[] } };
// A line of dialogue on the caption: a person's in the heard blue, the robot's in the said amber.
type Line = { text: string; kind: 'heard' | 'said'; until: number };
// The art direction keeps a spoken line up 2.5 s after it ends.
const LINGER_MS = 2500;
type Mode = 'example' | 'program';

const levels: Record<Level, string> = { easy: 'Easy', normal: 'Normal', expert: 'Expert' };
// Easiest first; a moment with no level keeps its place after the labelled ones.
const byLevel = (moments: Moment[]) => [...moments].sort((a, b) =>
  (a.level ? Object.keys(levels).indexOf(a.level) : 3) - (b.level ? Object.keys(levels).indexOf(b.level) : 3));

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
        <details class="did" hidden><summary></summary><ol></ol></details>
        <div class="actions"></div>
        <p class="note"></p>
        <div class="starter" hidden>
          <div class="languages" role="radiogroup" aria-label="Language">
            <button type="button" role="radio" data-language="python">Python</button>
            <button type="button" role="radio" data-language="js">JavaScript</button>
          </div>
          <div class="code">
            <pre tabindex="0" aria-label="Starter code"><code></code></pre>
            <button type="button" class="copy">Copy</button>
          </div>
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
  let dismissed = -1;
  let error = '';
  let story = '';
  let dialogue: Line[] = [];
  let lingering = 0;
  const requests = new Map<string, number>();
  let lastCard = '';
  let lastView = '';
  let waiting = false;
  let lastLive = '';
  const modes = new Map<number, Mode>();
  // Which kind of run: the simulator says, for any client and after a reload; otherwise what this
  // tab asked for. Unknown means neither can tell (an older simulator, a run started elsewhere).
  function modeOf(run: number): Mode | undefined {
    if (stage?.run === run && typeof stage.example === 'boolean') return stage.example ? 'example' : 'program';
    return modes.get(run);
  }
  let lastMode: Mode = 'program';
  const runs = new Map<number, { since: number; until?: number }>();
  // What the robot did during this run, in moment time, for the result card.
  let did: { t: number; text: string }[] = [];
  let lastLight = '';
  function record(text: string) {
    if (!mine() || !stage?.playing || did.length >= 40) return;
    did.push({ t: stage.elapsed_s, text });
  }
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
  // On a first visit the pill glows softly until it is opened once, so the way in is found.
  const seenKey = 'mirror.moments.opened';
  try { pill.classList.toggle('new', !localStorage.getItem(seenKey)); } catch { /* storage blocked: no glow */ }
  pill.onclick = () => {
    pill.classList.remove('new');
    try { localStorage.setItem(seenKey, '1'); } catch { /* storage blocked */ }
    expand(true);
    render();
    // Focus the first moment to pick (or the picker), so keys and screen readers start there.
    (card.querySelector<HTMLButtonElement>('.actions button:not([hidden])') ?? choice).focus();
  };
  fold.onclick = () => { expand(false); pill.focus(); };
  pill.title = 'Moments (M)';
  fold.title = 'Fold moments (M)';
  // Other modules (Learn's lessons) open the player with a window event instead of reaching into its markup.
  window.addEventListener('mirror:moments', () => { if (!root.hidden) pill.click(); });
  // M opens or folds the player, P pauses or resumes a run: like F, R and T, never while typing.
  document.addEventListener('keydown', event => {
    if (root.hidden || document.querySelector('dialog[open]') || event.defaultPrevented || event.isComposing || event.repeat) return;
    if (event.ctrlKey || event.metaKey || event.altKey ||
      (event.target as Element)?.closest?.('input,select,textarea,[contenteditable]')) return;
    const key = event.key.toLowerCase();
    if (key === 'm') (player.hidden ? pill : fold).click();
    else if (key === 'p' && mine() && stage?.playing) play.click();
    else return;
    event.preventDefault();
  });

  function phase(): 'before' | 'playing' | 'after' {
    // Picking a moment again opens its card, not the result of the run before.
    if (!mine() || !stage || stage.run === dismissed) return 'before';
    if (stage.playing) return 'playing';
    return stage.elapsed_s >= stage.duration_s && stage.run ? 'after' : 'before';
  }

  function items(): Item[] {
    const m = moment();
    const rules = m?.goals ?? [];
    const results = mine() ? stage!.goals : [];
    return checklist(rules, results, m?.lasts ?? stage?.duration_s ?? 0);
  }

  // Program runs that missed something, per moment. After three, the card offers the answer.
  const triesKey = () => `mirror.tries.${scene?.name}/${chosen}`;
  function tries(add?: 'miss' | 'clear') {
    try {
      if (add === 'clear') localStorage.removeItem(triesKey());
      else if (add === 'miss') localStorage.setItem(triesKey(), String(tries() + 1));
      return Number(localStorage.getItem(triesKey())) || 0;
    } catch { return 0; }
  }
  const counted = new Set<number>();
  // Moments this browser's learner has completed with their own program, as "room/moment".
  const doneKey = 'mirror.moments.done';
  function done(): Set<string> {
    try { return new Set(JSON.parse(localStorage.getItem(doneKey) ?? '[]') as string[]); } catch { return new Set(); }
  }
  const isDone = (name: string) => done().has(`${scene?.name}/${name}`);
  function markDone(name: string) {
    const all = done().add(`${scene?.name}/${name}`);
    try { localStorage.setItem(doneKey, JSON.stringify([...all])); } catch { /* storage blocked */ }
    fillPicker();
    lastCard = '';
  }
  // A complete program: the moment's answer, or a starter with nothing left to fill in.
  function answer(m: Moment, js: boolean) {
    const given = js ? m.answer_js : m.answer;
    const starterLines = js ? m.starter_js : m.starter;
    return given?.length ? given : starterLines?.length && !starterLines.some(line => line.includes('TODO')) ? starterLines : undefined;
  }
  let showing: 'starter' | 'answer' = 'starter';

  // The starter in the learner's language, remembered in this browser. Each one is run as a test.
  let language: 'python' | 'js' = (() => {
    try { return localStorage.getItem('mirror.starter') === 'js' ? 'js' : 'python'; } catch { return 'python'; }
  })();
  for (const tab of starter.querySelectorAll<HTMLButtonElement>('[data-language]')) {
    tab.onclick = () => {
      language = tab.dataset.language === 'js' ? 'js' : 'python';
      try { localStorage.setItem('mirror.starter', language); } catch { /* storage blocked: keep it for this page */ }
      void copyStarter(showing);
      render();
    };
  }

  // Copy in the code box's corner, as on code sites and in Learn: copy again any time.
  const copyButton = starter.querySelector<HTMLButtonElement>('.copy')!;
  copyButton.onclick = async () => {
    try {
      await navigator.clipboard.writeText(starter.querySelector('code')!.textContent ?? '');
      copyButton.textContent = 'Copied';
    } catch {
      copyButton.textContent = 'Select to copy';
    }
    window.setTimeout(() => { copyButton.textContent = 'Copy'; }, 1500);
  };

  async function copyStarter(kind: 'starter' | 'answer' = 'starter') {
    const m = moment();
    if (!m?.starter) return;
    showing = kind;
    const js = language === 'js' && !!m.starter_js?.length;
    const lines = kind === 'answer' ? answer(m, js) ?? answer(m, false) : js ? m.starter_js : m.starter;
    if (!lines) return;
    const code = lines.join('\n') + '\n';
    starter.hidden = false;
    const tabs = starter.querySelector<HTMLElement>('.languages')!;
    tabs.hidden = !m.starter_js?.length;
    for (const tab of tabs.querySelectorAll<HTMLButtonElement>('[data-language]')) {
      tab.setAttribute('aria-checked', String((tab.dataset.language === 'js') === js));
    }
    starter.querySelector('code')!.textContent = code;
    // On a short screen the card scrolls: bring the code into view.
    starter.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    const note = starter.querySelector('.note')!;
    const file = js ? `${m.name}.mjs` : `${m.name.replace(/-/g, '_')}.py`;
    const run = js ? `npm install @autonomous-ai/physical-ai, then node ${file}` : `python ${file}`;
    const lead = kind === 'answer' ? 'One answer that earns every goal. Read it, then make it yours. ' : '';
    try {
      await navigator.clipboard.writeText(code);
      note.textContent = `${lead}Copied. Save it as ${file}, run ${run}, then press Try my program.`;
    } catch {
      note.textContent = `${lead}Select the code to copy it. Save it as ${file}, run ${run}, then press Try my program.`;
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

  // Replay keeps its last offer until discarded and finishes a new capture after a short tail,
  // so readiness counts only when announced after this run ended. A later announcement also
  // undoes an earlier click that replay could not claim.
  let readyAt = -Infinity;
  window.addEventListener('mirror:clip-ready', event => {
    if ((event as CustomEvent<{ ready?: boolean }>).detail?.ready) {
      readyAt = performance.now();
      uncaptured.clear();
    } else readyAt = -Infinity;
    render();
  });
  function renderCard() {
    const m = moment();
    const now = phase();
    const list = items();
    const { met, total, all } = score(list);
    const mode = mine() ? modeOf(stage!.run) ?? 'program' : lastMode;
    const missing = mine() && uncaptured.has(stage!.run);
    // Replay says when its capture of the run is finished (after the recorder's tail): only then offer Clip.
    const ended = mine() ? runs.get(stage!.run)?.until : undefined;
    const ready = document.body.dataset.runClip === 'ready' && ended !== undefined && readyAt >= ended && !missing;
    const key = JSON.stringify([chosen, now, list, mode, missing, ready, waiting, scene?.name, did.length, language]);
    card.hidden = (!m && !scene?.moments.length) || now === 'playing';
    if (key === lastCard) return;
    lastCard = key;
    // A new card closes the code box; Clip becoming ready does not.
    const view = JSON.stringify([chosen, now, stage?.run]);
    if (view !== lastView) {
      starter.hidden = true;
      // A new card starts at its top: on a short screen it scrolls, and kept the last card's place.
      card.scrollTop = 0;
    }
    lastView = view;
    if (!m) return renderChooser();
    card.dataset.phase = now;
    const title = card.querySelector('h2')!;
    title.replaceChildren(m.title, ...m.level && levels[m.level] ? [' ', badge(m.level)] : []);
    card.querySelector('.story')!.textContent = m.story || m.promise || '';
    const lead = card.querySelector('.lead')!;
    // After a run: what the robot actually did, to set beside the goals and hints.
    const log = card.querySelector<HTMLDetailsElement>('.did')!;
    log.hidden = now !== 'after' || !did.length;
    if (!log.hidden) {
      log.querySelector('summary')!.textContent = `What your robot did (${did.length})`;
      log.querySelector('ol')!.replaceChildren(...did.map(({ t, text }) => {
        const li = document.createElement('li');
        const at = document.createElement('time');
        at.textContent = time(t);
        li.append(at, ' ', text);
        return li;
      }));
    }
    const goals = card.querySelector('.goals')!;
    const actions = card.querySelector('.actions')!;
    const note = card.querySelector('.note')!;
    const example = !!m.example;
    if (now === 'after') {
      lead.textContent = (mode === 'example' ? 'The example: ' : '') + `${met} of ${total} ✓` + (all ? ' Nice!' : '');
      lead.classList.toggle('perfect', all);
      goals.replaceChildren(...list.map(item => {
        const li = document.createElement('li');
        li.dataset.status = item.status;
        li.textContent = (item.status === 'met' ? '✓ ' : '○ ') + item.say;
        if (item.status !== 'met' && item.hint) {
          const hint = document.createElement('small');
          // In the learner's language: a JavaScript learner reads the JS kit's calls.
          hint.textContent = language === 'js' ? jsHint(item.hint) : item.hint;
          li.append(hint);
        }
        return li;
      }));
      const buttons = mode === 'example'
        ? [button('▶ Try my program', () => void tryProgram(), 'primary'), button('↺ Watch again', () => start('example'))]
        : [button('↺ Try again', () => void tryProgram(), all ? '' : 'primary'),
          ...example && !all ? [button('▶ Watch the example', () => start('example'))] : []];
      if (ready) buttons.push(button('🎬 Clip', clip));
      // After a perfect run of their own program, point to the next moment, easiest first.
      const order = byLevel(scene?.moments ?? []);
      const next = order[order.findIndex(item => item.name === m.name) + 1];
      if (mode !== 'example' && all && next) {
        buttons.push(button(`Next: ${next.title} →`, () => {
          choice.value = next.name;
          choice.dispatchEvent(new Event('change'));
        }, 'primary'));
      }
      if (m.starter && (mode === 'example' || !all)) buttons.push(button('</> Starter code', () => void copyStarter()));
      // Only a starter that leaves something to fill in has a separate answer to show.
      if (mode !== 'example' && !all && tries() >= 3 && m.answer?.length) {
        buttons.push(button('💡 Show me the answer', () => void copyStarter('answer')));
      }
      actions.replaceChildren(...buttons);
      // Room time runs faster than speech and gestures: at 4× a right program can miss a tight window.
      const fast = mode === 'program' && !all && (stage?.speed ?? 1) > 2;
      note.textContent = missing ? 'This run was not captured, so there is no clip of it.'
        : mode === 'example' ? 'Now run your own program and try it.'
        : fast ? `This ran at ${stage!.speed}×, but your robot speaks and moves in real time. Try 1× or 2× before changing your program.` : '';
    } else {
      lead.classList.remove('perfect');
      lead.textContent = list.length ? 'Your robot should:' : '';
      goals.replaceChildren(...list.map(item => {
        const li = document.createElement('li');
        li.textContent = item.say;
        return li;
      }));
      actions.replaceChildren(
        ...example ? [button('▶ Watch the example', () => start('example'))] : [],
        button('▶ Try my program', () => void tryProgram(), 'primary'),
        ...m.starter ? [button('</> Starter code', () => void copyStarter())] : []);
      note.textContent = 'Start your program first, so it is listening when the moment begins.';
    }
    if (waiting) {
      // Nothing but Mirror listens on the robot: a run now would score nothing. Say so before playing.
      actions.replaceChildren(
        ...example ? [button('▶ Watch the example', () => start('example'))] : [],
        button('▶ Try my program', () => void tryProgram(), 'primary'),
        button('Try anyway', () => void tryProgram(true)),
        ...m.starter ? [button('</> Starter code', () => void copyStarter())] : []);
      note.textContent = 'No program is listening yet. Start yours: it prints “Ready” when it listens. Then press Try my program.';
      note.classList.add('warn');
    } else note.classList.remove('warn');
  }

  function fillPicker() {
    choice.replaceChildren(new Option('None: just the room', ''), ...byLevel(scene?.moments ?? []).map(m =>
      new Option((m.level && levels[m.level] ? `${m.title} · ${levels[m.level]}` : m.title) + (isDone(m.name) ? ' ✓' : ''), m.name)));
    choice.value = chosen;
  }

  function badge(level: Level) {
    const span = document.createElement('span');
    span.className = 'level';
    span.dataset.level = level;
    span.textContent = levels[level];
    return span;
  }

  // With no moment chosen, the card lists this room's moments, easiest first: one click opens one.
  function renderChooser() {
    card.dataset.phase = 'choose';
    card.querySelector<HTMLElement>('.did')!.hidden = true;
    card.querySelector('h2')!.textContent = 'Moments in this room';
    card.querySelector('.story')!.textContent = 'Pick one. Each is a short scene your program responds to.';
    card.querySelector('.lead')!.textContent = '';
    card.querySelector('.goals')!.replaceChildren();
    card.querySelector('.note')!.textContent = '';
    card.querySelector('.actions')!.replaceChildren(...byLevel(scene?.moments ?? []).map(m => {
      const pick = button('', () => {
        choice.value = m.name;
        choice.dispatchEvent(new Event('change'));
      }, 'moment');
      const head = document.createElement('b');
      head.append(m.title, ...m.level && levels[m.level] ? [' ', badge(m.level)] : []);
      if (isDone(m.name)) {
        const tick = document.createElement('span');
        tick.className = 'done';
        tick.textContent = '✓ Done';
        head.append(' ', tick);
      }
      const line = document.createElement('small');
      line.textContent = m.story || m.promise || '';
      pick.append(head, line);
      return pick;
    }));
  }

  function renderLive() {
    const list = phase() === 'playing' ? items() : [];
    const key = JSON.stringify(list.map(item => item.status === 'met'));
    if (key === lastLive) return;
    const before: boolean[] = lastLive ? JSON.parse(lastLive) : [];
    lastLive = key;
    // While playing only ticks show: a miss stays open until the result card explains it.
    live.replaceChildren(...list.map((item, index) => {
      const li = document.createElement('li');
      const met = item.status === 'met';
      li.dataset.status = met ? 'met' : 'open';
      // A goal that has just been met pops once, so the learner sees the moment it happens.
      if (met && before.length === list.length && !before[index]) li.classList.add('just');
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
    play.ariaLabel = running ? 'Pause' : 'Resume';
    play.title = play.ariaLabel + ' (P)';
    restart.disabled = !active;
    const duration = active?.duration_s ?? moment()?.lasts ?? 0;
    const elapsed = active?.elapsed_s ?? 0;
    progress.max = duration || 1;
    progress.value = elapsed;
    clock.textContent = time(elapsed) + ' / ' + time(duration);
    roomTime.hidden = now !== 'playing';
    player.dataset.phase = now;
    player.toggleAttribute('data-chosen', !!chosen);
    renderCaption(now === 'playing' && modeOf(active!.run) === 'example' ? 'Example · ' : '');
    renderCard();
    renderLive();
    keepFocus();
  }

  // While playing: the last one or two spoken lines, else the story so far.
  function renderCaption(tag: string) {
    const now = performance.now();
    dialogue = dialogue.filter(line => line.until > now).slice(-2);
    const playing = phase() === 'playing';
    const lines: { text: string; kind: string }[] = error ? [{ text: error, kind: 'error' }]
      : !playing ? [] : dialogue.length ? [...dialogue] : [{ text: story, kind: '' }];
    if (lines[0] && tag) lines[0] = { ...lines[0], text: tag + lines[0].text };
    const key = JSON.stringify(lines);
    if (caption.dataset.key !== key) {
      caption.dataset.key = key;
      caption.replaceChildren(...lines.filter(line => line.text).map(line => {
        const span = document.createElement('span');
        span.textContent = line.text;
        span.className = line.kind;
        return span;
      }));
    }
    clearTimeout(lingering);
    if (playing && dialogue.length) lingering = window.setTimeout(render, Math.max(50, dialogue[0].until - now));
  }

  // Keyboard focus that was in the player stays in it when the card rebuilds or hides: during a run on
  // Pause, otherwise on the card's main action (or the first one).
  let focusHere = false;
  document.addEventListener('focusin', event => { focusHere = root.contains(event.target as Node); });
  // A click elsewhere (the room isn't focusable) means the learner left the player: never pull focus back.
  document.addEventListener('pointerdown', event => { if (!root.contains(event.target as Node)) focusHere = false; }, true);
  function keepFocus() {
    if (!focusHere || root.hidden || player.hidden) return;
    const active = document.activeElement;
    // Focus on a control that just hid (Pause when a run ends) is about to be lost, so it counts as lost.
    // checkVisibility is new (Safari 17.4): without it, an element that takes up no space counts as hidden.
    const visible = (element: Element) => element.checkVisibility?.() ?? (element as HTMLElement).offsetParent !== null;
    if (active && active !== document.body && root.contains(active) && visible(active)) return;
    const target = phase() === 'playing' ? play
      : card.querySelector<HTMLButtonElement>('.actions .primary') ?? card.querySelector<HTMLButtonElement>('.actions button');
    target?.focus({ preventScroll: true });
  }

  function silence() {
    speech++;
    if (speaking) window.speechSynthesis.cancel();
    speaking = undefined;
    for (const node of voices) node.stop();
    voices.clear();
  }

  // The person's mouth (Mirror human) follows the voice: start with its length, end with null.
  const mouth = (who: string, text: string | null, seconds = 0) =>
    window.dispatchEvent(new CustomEvent('mirror:say', { detail: { who, text, seconds } }));

  // Each person speaks in their own voice, in their line's language, while the robot hears the same words.
  // The simulator's rendering comes first: played through Web Audio, it is in a clip as what the
  // robot's microphones hear. Browser speech, which a page cannot record, is the fallback.
  async function speak(line: Say, who: string, index: number, speed: number) {
    if (!devices.speaker) return;
    // silence() moves the generation on: a reply that comes after it (a stopped, paused or replaced
    // run, or the speaker muted) speaks on neither path.
    const generation = speech;
    if (await speakFromSimulator(line, who, index, generation)) return;
    if (generation !== speech || !devices.speaker || !window.speechSynthesis || !window.SpeechSynthesisUtterance) return;
    const voice = new SpeechSynthesisUtterance(line.text);
    const chosenVoice = voiceFor(index, window.speechSynthesis.getVoices(), line.locale ?? navigator.language);
    voice.lang = line.locale ?? chosenVoice?.lang ?? navigator.language;
    try {
      if (chosenVoice) voice.voice = chosenVoice;
    } catch { /* not a voice this browser made: its default speaks */ }
    voice.rate = Math.min(2, speed);
    voice.onstart = () => mouth(who, line.text, (line.takes ?? 1) / voice.rate);
    voice.onend = voice.onerror = () => {
      mouth(who, null);
      if (speaking === voice) speaking = undefined;
    };
    speaking = voice;
    // Queue rather than cancel: the robot's own reply may still be playing.
    window.speechSynthesis.speak(voice);
  }

  let audio: AudioContext | undefined;
  let speech = 0;
  const voices = new Set<AudioBufferSourceNode>();
  // A page may play sound only after a gesture. Any first click or key unlocks it, so a run started
  // from a terminal, or a reload mid-run, still speaks; only when the simulator renders voices.
  function unlock() {
    if (!audio && ![...link.services.values()].some(service => service.name === 'sim/speech')) return;
    try {
      audio ??= new AudioContext();
      void audio.resume();
    } catch { /* no Web Audio: browser speech still speaks */ }
    if (audio?.state === 'running') {
      window.removeEventListener('pointerdown', unlock, true);
      window.removeEventListener('keydown', unlock, true);
    }
  }
  window.addEventListener('pointerdown', unlock, true);
  window.addEventListener('keydown', unlock, true);
  async function speakFromSimulator(line: Say, who: string, index: number, generation: number) {
    if (![...link.services.values()].some(service => service.name === 'sim/speech')) return false;
    const name = simVoiceName(index, window.speechSynthesis?.getVoices() ?? [], line.locale ?? navigator.language);
    if (!name) return false;
    const run = stage?.run;
    try {
      const reply = await link.call('sim/speech', { text: line.text, voice: name }) as
        { pcm?: string; rate?: number; voice?: string } | undefined;
      // An older simulator ignores the voice and answers in the robot's: only an echo of ours counts.
      if (typeof reply?.pcm !== 'string' || typeof reply.rate !== 'number' || reply.voice !== name) return false;
      if (generation !== speech || !devices.speaker || stage?.run !== run || !stage?.playing || stage.paused) return true;
      const samples = pcmSamples(reply.pcm);
      audio ??= new AudioContext();
      const buffer = audio.createBuffer(1, samples.length, reply.rate);
      buffer.copyToChannel(samples, 0);
      const node = audio.createBufferSource();
      node.buffer = buffer;
      node.connect(audio.destination);
      // The mouth closes when the line ends, or after its length if the page never got to play it.
      const close = window.setTimeout(() => mouth(who, null), samples.length / reply.rate * 1000 + 250);
      node.onended = () => {
        clearTimeout(close);
        voices.delete(node);
        mouth(who, null);
      };
      voices.add(node);
      replayAudio('mic', samples, reply.rate);
      mouth(who, line.text, samples.length / reply.rate);
      node.start();
      return true;
    } catch {
      return false;
    }
  }


  function said(text: string) {
    if (!mine() || !stage?.playing || !text.trim()) return;
    const name = document.getElementById('lamp-name')?.textContent?.trim() || 'Robot';
    // The simulator speaks about 0.85 s plus 0.05 s a character.
    dialogue.push({ text: `${name}: ${text.trim()}`, kind: 'said', until: performance.now() + 850 + 50 * text.length + LINGER_MS });
    record(`said “${text.trim()}”`);
    render();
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
      waiting = false;
      // A run started elsewhere (another tab, the CLI) brings its moment here.
      if (next.moment) {
        chosen = next.moment;
        expand(true);
      }
      story = moment()?.story ?? '';
      dialogue = [];
      did = [];
      requests.clear();
      if (next.playing) runs.set(next.run, { since: performance.now() });
    }
    if (was?.playing && !next.playing && !changed) {
      const run = runs.get(next.run);
      if (run) run.until = performance.now();
      // Count a finished run once, only when it is known to be the learner's own program: never the
      // example, and never a run nobody can vouch for, so progress and tries stay honest.
      if (mine() && modeOf(next.run) === 'program' && !counted.has(next.run) && next.elapsed_s >= next.duration_s) {
        counted.add(next.run);
        const perfect = next.goals.every(goal => goal.status === 'met');
        tries(perfect ? 'clear' : 'miss');
        if (perfect) markDone(chosen);
      }
    }
    // A say step starts a new request for its person. Its words, language and caption come from the scene.
    const people = scene?.place?.people ?? [];
    let spoke = false;
    for (const person of mine() && next.playing ? next.people ?? [] : []) {
      const id = person.id ?? person.name ?? '';
      if (!person.speaking || person.request === undefined || requests.get(id) === person.request) continue;
      requests.set(id, person.request);
      const line = sayStep(moment()?.steps ?? [], id, next.elapsed_s);
      if (!line) continue;
      spoke = true;
      const who = person.name ?? id;
      dialogue.push({ text: line.caption ?? `${who}: ${line.text}`, kind: 'heard',
        until: performance.now() + (line.takes ?? 1) / (next.speed || 1) * 1000 + LINGER_MS });
      if (!next.paused) void speak(line, id, Math.max(0, people.findIndex(p => p.id === id)), next.speed);
    }
    if (step && next.caption && !spoke) story = momentCaption(next.caption) || story;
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
    if (!devices.speaker || root.hidden || !mine() || !next.playing || next.paused) silence();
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
  // Before a program run, ask the simulator who listens. Mirror subtracts its own subscriptions;
  // any other subscription means a program (or another tab) is connected. An older simulator can't say.
  async function listening() {
    try {
      const info = await link.call('sim/play', {}) as { listening?: Record<string, number> } | undefined;
      if (!info?.listening) return true;
      return Object.entries(info.listening).some(([topic, count]) => count > (link.reading(topic) ? 1 : 0));
    } catch { return true; }
  }
  async function tryProgram(force = false) {
    const ok = force || await listening();
    waiting = !ok;
    lastCard = '';
    if (ok) start('program');
    else render();
  }

  function start(mode: Mode = lastMode) {
    // The learner's click is the gesture a page needs before it may play sound later.
    unlock();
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
    waiting = false;
    dismissed = stage?.run ?? -1;
    starter.hidden = true;
    lastMode = 'program';
    // Choosing only opens the card. Stop a run in progress so the room is calm while reading.
    if (!chosen || stage?.playing) void command({ stop: true });
    if (!chosen) expand(false);
    lastCard = '';
    render();
  };
  play.onclick = () => mine() && stage?.playing ? void command({ pause: !stage.paused }) : start();
  restart.onclick = () => start(mine() ? modeOf(stage!.run) ?? 'program' : lastMode);
  // #11335 sets speed at the start of a run. Don't simulate a different clock locally.
  speed.onchange = () => { if (mine() && stage?.playing) start(modeOf(stage.run) ?? 'program'); };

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
      fillPicker();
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
    const saidOff = link.subscribe('voice/said', message => {
      const text = (message as { text?: unknown })?.text;
      if (typeof text === 'string') said(text);
    });
    const lightOff = link.subscribe('light/drawn', message => {
      const { on, colour, level } = (message ?? {}) as { on?: boolean; colour?: string; level?: number };
      const now = on === false ? 'light off' : `light ${colour ?? '?'} · ${level ?? '?'}`;
      if (now !== lastLight) record(now);
      lastLight = now;
    });
    const gestureOff = link.subscribe('body/gesture', message => {
      const { state, name } = (message ?? {}) as { state?: string; name?: string };
      if (state === 'began' && name && name !== 'idle') record(`gesture ${name}`);
    });
    stop = () => { sceneOff(); stageOff(); clockOff(); saidOff(); lightOff(); gestureOff(); };
  };
}
