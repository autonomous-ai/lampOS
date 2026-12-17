// Mirror: the lamp's own page, served by pai-bridge at http://<lamp>:8765/ (~/lamp-tools/lamp-sdk/DESIGN.md). Open it
// in any browser on the lamp's network, with nothing to install, and the lamp is there live:
//   the lamp       lamp-school's 3D lamp, posed from body/joint_states, its ring from light/state (lamp.ts)
//   the camera     the bridge's camera/jpeg channel (foxglove.CompressedImage, a base64 JPEG)
//   sound          Listen plays a microphone (mic1/audio, mic2/audio: json+pcm) through WebAudio (listen.ts); captions
//                  of what the lamp heard and said (voice/heard, voice/said: lamp_msgs/Speech) and what its voice is
//                  doing (voice/state)
//   topics         every topic with its rate and latest value; a filter; a click opens one
//   publish, call  a message on any topic, and a call to any of the bridge's services
// It talks to the bridge at the page's own address, or at ?lamp=host:port (link.ts), and reconnects by itself.

import './style.css';
import { mountPanels } from './panels.ts';
import { simulatedRoom } from './senses.ts';
import { Link, type Channel, type LinkState } from './link.ts';
import { makeReplay, type Devices } from './replay.ts';
import { profile } from './profile.ts';
import { Listening, Player } from './listen.ts';
import { isTestPicture } from './card.ts';
import { LIGHT_LASTS_MS, LampClock, ShownLight, ago, captureAge } from './fresh.ts';
import { foreignTo, hostPort, mirrorOf, servingLamp, switchTo } from './address.ts';

const $ = <T extends HTMLElement>(selector: string): T => {
  const found = document.querySelector<T>(selector);
  if (!found) throw new Error(`Mirror's page has no ${selector}`);
  return found;
};
const make = <K extends keyof HTMLElementTagNameMap>(tag: K, className = '', text = ''): HTMLElementTagNameMap[K] => {
  const element = document.createElement(tag);
  if (className) element.className = className;
  if (text) element.textContent = text;
  return element;
};
const clock = () => new Date().toLocaleTimeString('en-GB', { hour12: false });

// ------------------------------------------------------------------ where the lamp is

const asked = new URLSearchParams(window.location.search);
const served = window.location.protocol.startsWith('http') && window.location.host;
const address = asked.get('lamp')?.trim() || (served ? window.location.host : '127.0.0.1:8765');
const url = /^wss?:\/\//i.test(address) ? address : `${window.location.protocol === 'https:' ? 'wss' : 'ws'}://${address}/`;
// A page served by a lamp reads that lamp only: another lamp turns a page of another address down (#9502), so a
// ?lamp= naming one is not tried, and says why, with a link to that lamp's own Mirror (address.ts).
const foreign = foreignTo(window.location, asked.get('lamp'));
const link = new Link(url, { refused: foreign ?? undefined });
$('#lamp-name').textContent = profile.name;
const panels = $('#panels');
const inspect = $('#inspect');
const showRoom = simulatedRoom(link, $('#sim-room'));

const addressBox = $<HTMLInputElement>('#address');
addressBox.value = address;
addressBox.size = Math.max(12, address.length);
addressBox.title = servingLamp(window.location)
  ? "Enter another robot's address to open its own Mirror"
  : "Enter the robot's address (host:port) to connect";
addressBox.addEventListener('keydown', (event) => {
  if (event.key !== 'Enter') return;
  const to = switchTo(window.location, address, addressBox.value);
  if (!to) return;
  if ('navigate' in to) {
    window.location.href = to.navigate;              // (served by a lamp: the other lamp's own page)
    return;
  }
  const params = new URLSearchParams(window.location.search);
  params.set('lamp', to.lamp);
  window.location.search = params.toString();
});
const ownMirror = $<HTMLAnchorElement>('#lamp-mirror');
const wanted = hostPort(address);
if (foreign && wanted) {
  ownMirror.href = mirrorOf(wanted, window.location.protocol);
  ownMirror.textContent = `open ${wanted}'s own Mirror`;
  ownMirror.hidden = false;
}
document.title = `Mirror · ${address}`;

const pill = $('#link-state');
const server = $('#server');
const counts = $('#counts');
const showState = (state: LinkState) => {
  pill.dataset.phase = state.phase;
  const retry = `${Math.max(1, Math.round((state.retryInMs ?? 0) / 1000))} s`;
  pill.querySelector('b')!.textContent = state.phase === 'open' ? 'connected' : state.phase === 'connecting' ? 'connecting'
    : state.phase === 'refused' ? (state.retryInMs ? `refused, trying again in ${retry}` : 'refused') : `disconnected, retrying in ${retry}`;
  pill.title = state.why ? `last: ${state.why}` : '';
  // (a lamp that turned this page down says why in the header, not a silent retry)
  server.textContent = state.phase === 'refused' ? (state.why ?? '') : (link.info?.name ?? '');
  server.dataset.level = state.phase === 'refused' ? '2' : '';
};
const simSpeech = $('#sim-speech');
const simWords = $('#sim-speech p');
const readAloud = $<HTMLButtonElement>('#read-aloud');
const synth = window.speechSynthesis;
readAloud.hidden = !synth || !window.SpeechSynthesisUtterance;
let lastLine = '';
const speak = () => {
  if (!lastLine || readAloud.getAttribute('aria-pressed') !== 'true') return;
  synth.cancel();
  synth.speak(new SpeechSynthesisUtterance(lastLine));
};
readAloud.onclick = () => {
  const on = readAloud.getAttribute('aria-pressed') !== 'true';
  readAloud.setAttribute('aria-pressed', String(on));
  readAloud.textContent = on ? 'Read aloud on' : 'Read aloud';
  if (on) speak();
  else synth.cancel();
};

link.onState = (state) => {
  simSpeech.hidden = state.phase !== 'open' || link.info?.name !== 'simulated lamp-bridge';
  if (lamp) lamp.stage.simulated = !simSpeech.hidden;
  if (simSpeech.hidden && lastLine) {
    lastLine = '';
    simWords.textContent = 'Waiting for the simulator to speak…';
    if (readAloud.getAttribute('aria-pressed') === 'true') synth.cancel();
  }
  showState(state);
  replay.restart();
  syncPanels();
  if (state.phase === 'open') return;
  // (what the voice was doing is not known while the lamp is not heard, and its queued sound is let go)
  voiceState.textContent = 'voice';
  voiceState.dataset.state = '';
  listening.lost();
};
/** The lamp's clock, from every message's sending time but the camera's own frames, which carry the capture time. */
const lampClock = new LampClock();
link.onMessage = (topic, sentNs) => { if (topic !== 'camera/jpeg') lampClock.note(sentNs); };
link.onStatus = (level, message) => {
  server.textContent = `${link.info?.name ?? ''}${message ? ` · ${message}` : ''}`;
  server.dataset.level = String(level);
};
showState(link.state);

// ------------------------------------------------------------------ the lamp

const lampPane = $('#lamp-pane');
const lampNote = $('#lamp-note');
const jointsList = $('#joints');
const lightChip = $('#light-chip');
let lamp: ReturnType<typeof profile.create> | null = null;
let modelReady: Promise<boolean>;
/** Why the lamp cannot be drawn, once that is known: said in its note for good, over whatever the joints do. */
let modelFailed = '';
const showModelFailed = (why: string) => {
  modelFailed ||= why;
  lampNote.textContent = modelFailed;
  lampNote.dataset.error = 'true';
};
try {
  lamp = profile.create($<HTMLCanvasElement>('#stage'), showModelFailed);
  lampNote.textContent = 'bringing in the model';
  modelReady = lamp.load(new URL(profile.model, document.baseURI).href).then(() => true, (error: unknown) => {
    showModelFailed(`The robot could not be loaded: ${error instanceof Error ? error.message : String(error)}`);
    return false;
  });
} catch (error) {
  showModelFailed(error instanceof Error ? error.message : String(error));
  modelReady = Promise.resolve(false);
}
const NAMES = ['pitch', 'roll', 'yaw', 'shoulder', 'elbow'];
const jointCells = NAMES.map((name) => {
  const term = make('dt', '', name), value = make('dd', '', '–');
  jointsList.append(term, value);
  return value;
});
link.subscribe('body/joint_states', (message) => lamp?.joints(message as object));
link.subscribe('body/limits', (message) => lamp?.limits(message as object));
// The ring shows the light the lamp shows: what its ring drew (light/drawn, a program's glow from light/request
// included) while that is fresh, else the person's own light (light/state). fresh.ts ShownLight chooses.
const shownLight = new ShownLight();
let lightShown = '';
const showLight = () => {
  const now = shownLight.now(performance.now(), lampClock.lampNowMs());
  const key = JSON.stringify(now);
  if (key === lightShown) return;
  const words = lightChip.querySelector('span')!, swatch = lightChip.querySelector('i')!;
  if (!now) {
    lightChip.dataset.source = '';
    lightChip.dataset.stale = 'false';
    lightChip.title = '';
    words.textContent = 'light not heard yet';
    swatch.style.background = 'transparent';
  } else {
    const { light, source, stale } = now;
    lamp?.light(light);
    lightChip.dataset.on = String(light.on);
    lightChip.dataset.source = source;
    lightChip.dataset.stale = String(stale);
    lightChip.title = `${source === 'light/drawn' ? 'What the ring draws (light/drawn)' : "The person's light (light/state): the ring has not said lately what it draws"}`
      + `${stale ? `. Not said for over ${LIGHT_LASTS_MS / 1000} s: the lamp may show something else now.` : ''}`;
    words.textContent = `${light.on ? `${light.colour} · ${light.level}` : `off (${light.colour})`}${stale ? ' · not current' : ''}`;
    swatch.style.background = light.on ? (TINT_CSS[light.colour] ?? '#ffb547') : 'transparent';
  }
  // (kept only once drawn: a render that failed is tried again)
  lightShown = key;
};
link.subscribe('light/state', (message, _bytes, sentNs) => { if (shownLight.fromState(message, sentNs)) showLight(); });
link.subscribe('light/drawn', (message, _bytes, sentNs) => { if (shownLight.fromDrawn(message, sentNs)) showLight(); });
// (a light goes out of date with no message: looked at four times a second)
window.setInterval(showLight, 250);
const TINT_CSS: Record<string, string> = {
  yellow: '#ffcc00', red: '#ff2a2a', green: '#1fff3a', blue: '#2f6bff', cyan: '#00e5ff', purple: '#a000ff', orange: '#ff6a00',
  pink: '#ff5a8a', white: '#fff0dc', warm: '#ff9a1f',
};
modelReady.then((ok) => { if (ok && !modelFailed) lampNote.textContent = 'waiting for body/joint_states'; });
window.setInterval(() => {
  if (!lamp) return;
  const said = lamp.said(), age = lamp.age();
  said.forEach((degrees, i) => { jointCells[i].textContent = Number.isFinite(age) ? `${degrees.toFixed(1)}°` : '–'; });
  // (the joints go on being read; the note keeps saying the lamp could not be drawn)
  if (modelFailed || lampNote.textContent === 'bringing in the model') return;
  lampNote.textContent = !Number.isFinite(age) ? 'waiting for body/joint_states' : age < 1 ? `live · ${rateOf('body/joint_states')}` : `no joint states for ${Math.round(age)} s`;
  lampNote.dataset.stale = String(age >= 1);
  lampPane.dataset.stale = String(age >= 1);
}, 200);

// ------------------------------------------------------------------ the camera

const camera = $<HTMLImageElement>('#camera');
const cameraNote = $('#camera-note');
const cameraEmpty = $('#camera-empty');
const cameraSimulated = $('#camera-simulated');
/** How old a picture may be and still be shown as now, in seconds: by its capture time, and since it came. */
const FRESH_S = 2;
let frames = 0;
let arrived = 0;
let captured: unknown = null;
/** The newest picture not yet drawn: at most 5 are drawn a second, each the newest that came. */
let newestPicture = '';
/** Whether the newest picture is the simulated lamp's test card: it carries the JPEG comment "simulated camera" right after its header. */
let simulated = false;
const takePicture = (message: unknown) => {
  const image = message as { data?: unknown; format?: unknown; timestamp?: unknown };
  if (typeof image?.data !== 'string' || !image.data) return;
  const format = typeof image.format === 'string' && /^[a-z0-9]+$/i.test(image.format) ? image.format.toLowerCase() : 'jpeg';
  newestPicture = `data:image/${format};base64,${image.data}`;
  simulated = isTestPicture(image.data);
  frames += 1;
  arrived = performance.now();
  captured = image.timestamp;
};
window.setInterval(() => {
  if (!newestPicture) return;
  camera.src = newestPicture;
  newestPicture = '';
}, 200);
// The camera is read only while its pane is open: the person's choice, kept in this browser. A closed pane asks the
// bridge for nothing (a picture is about 5 KB, 1.67 a second, on a lamp).
const cameraFrame = $('#camera-frame');
let stopCamera: (() => void) | null = null;
const remembered = (key: string) => { try { return window.localStorage.getItem(key); } catch { return null; } };
const devices: Devices = {
  camera: remembered('mirror.camera') !== 'closed',
  mic: remembered('mirror.mic') !== 'closed',
  speaker: remembered('mirror.speaker') !== 'closed',
};
const setCamera = (open: boolean) => {
  cameraFrame.hidden = !open;
  if (open && !stopCamera) stopCamera = link.subscribe('camera/jpeg', takePicture);
  else if (!open && stopCamera) {
    stopCamera();
    stopCamera = null;
    newestPicture = '';
    camera.removeAttribute('src');
    cameraEmpty.hidden = false;
    arrived = 0;
  }
  showCamera();
};
camera.addEventListener('load', () => {
  cameraEmpty.hidden = true;
  camera.dataset.frames = String(frames);
});
const showCamera = () => {
  const size = camera.naturalWidth ? ` · ${camera.naturalWidth}×${camera.naturalHeight}` : '';
  const quiet = arrived ? (performance.now() - arrived) / 1000 : Infinity;
  // (a picture is the lamp's now only if it was captured lately, by the lamp's clock, and came lately: an old capture
  // that arrives late, from a slow network or a queue, is dimmed and says how old it is; a capture time that cannot be
  // read says so, and then only its arrival counts)
  const age = arrived ? captureAge(captured, lampClock.lampNowMs()) : null;
  const stale = quiet > FRESH_S || (age?.seconds !== null && age !== null && age.seconds > FRESH_S);
  camera.classList.toggle('stale', Boolean(arrived) && stale);
  camera.dataset.stale = String(Boolean(arrived) && stale);
  const when = !age ? '' : age.seconds === null ? ` · ${age.why}` : ` · captured ${ago(age.seconds)} ago${age.basis === 'computer' ? " (by this computer's clock)" : ''}`;
  const last = quiet > FRESH_S && Number.isFinite(quiet) ? ` · last came ${ago(quiet)} ago` : '';
  // (said under the picture, in the words of where to go: in the lamp's own page Mirror is framed, and its Camera button is there)
  cameraSimulated.hidden = !(stopCamera && simulated);
  cameraSimulated.textContent = window.parent !== window
    ? "Simulated camera. Use your webcam: press Camera in the lamp's page"
    : "Simulated camera (test card). For your webcam, start the lamp with its page (pai-sim --page) and press Camera there";
  cameraNote.textContent = !stopCamera ? 'camera/jpeg · closed: not read'
    : !link.channelOf('camera/jpeg') ? `camera/jpeg · not advertised${when}${last}` : `camera/jpeg · ${rateOf('camera/jpeg')}${size}${when}${last}`;
};
window.setInterval(showCamera, 250);
setCamera(false);

// ------------------------------------------------------------------ sound and captions

const player = new Player();
const listen = $<HTMLButtonElement>('#listen');
const audioTopic = $<HTMLSelectElement>('#audio-topic');
const audioNote = $('#audio-note');
const meter = $('#meter').querySelector('i')!;
const isSound = (channel: Channel) => /^(pai|lamp)_msgs\/Audio$/.test(channel.schemaName) || /(^|\/)(audio|sleep_audio|play)$/.test(channel.topic);
const showListening = () => {
  listen.textContent = listening.phase === 'off' ? 'Listen' : 'Stop';
  listen.setAttribute('aria-pressed', String(listening.phase !== 'off'));
  listen.setAttribute('aria-busy', String(listening.phase === 'starting'));
};
const listening = new Listening(player, (topic, listener) => link.subscribe(topic, listener), showListening);
listen.addEventListener('click', () => { void listening.toggle(); });
/** The sound topic the person listens to, or will on Listen: the first offered (mic1/audio if there is one) until
    they choose another. It is kept through a lost link and through an inventory that comes back without it, shown
    as not advertised, and listened to again when it is advertised again: never silently swapped for another. */
let chosenSound = '';
audioTopic.addEventListener('change', () => {
  chosenSound = audioTopic.value;
  listening.choose(chosenSound);
  syncSoundTopics();
});
$<HTMLInputElement>('#volume').addEventListener('input', (event) => player.setVolume(Number((event.target as HTMLInputElement).value)));
window.setInterval(() => {
  const now = performance.now(), level = listening.phase === 'on' ? player.levelAt(now) : 0;
  const loud = level > 0 ? Math.max(0, Math.min(1, (20 * Math.log10(level) + 60) / 60)) : 0;
  meter.style.transform = `scaleX(${loud.toFixed(3)})`;
  const header = player.header, quiet = player.quietFor(now);
  const counted = `${player.lost ? ` · ${player.lost} lost` : ''}${player.cancelled ? ` · ${player.cancelled} skipped to catch up` : ''}`;
  const missing = chosenSound && !link.channelOf(chosenSound)
    ? (link.state.phase === 'open' ? `${chosenSound} is not advertised${listening.phase === 'on' ? ': it plays when it is again' : ''}` : 'waiting for the lamp')
    : '';
  audioNote.textContent = listening.phase === 'starting' ? 'starting the sound…'
    : listening.phase === 'off' ? (listening.note || missing || (audioTopic.options.length ? '' : 'no sound topic'))
      : missing ? missing
      : !header ? 'waiting for sound'
        : `${(header.sample_rate / 1000).toFixed(header.sample_rate % 1000 ? 1 : 0)} kHz · ${header.channels === 1 ? 'mono' : `${header.channels} ch`}${counted}${quiet > 1 ? ` · no sound for ${ago(quiet)}` : ''}`;
}, 100);
function syncSoundTopics() {
  const offered = [...new Set([...link.channels.values()].filter(isSound).map((channel) => channel.topic))].sort();
  if (!chosenSound && offered.length) chosenSound = offered.includes('mic1/audio') ? 'mic1/audio' : offered[0];
  const shown = chosenSound && !offered.includes(chosenSound) ? [...offered, chosenSound].sort() : offered;
  const label = (topic: string) => (offered.includes(topic) ? topic : `${topic} (not advertised)`);
  if (shown.map(label).join('\n') !== [...audioTopic.options].map((option) => option.text).join('\n')) {
    audioTopic.replaceChildren(...shown.map((topic) => new Option(label(topic), topic)));
  }
  audioTopic.value = chosenSound;
  if (chosenSound) listening.choose(chosenSound);
}

const captions = $<HTMLOListElement>('#captions');
const voiceState = $('#voice-state');
type Caption = { kind: 'heard' | 'said'; request?: number; finished: boolean; element: HTMLLIElement };
const lines: Caption[] = [];
const caption = (kind: 'heard' | 'said', message: unknown) => {
  const speech = message as { text?: unknown; finished?: unknown; request?: unknown };
  if (typeof speech?.text !== 'string') return;
  const request = typeof speech.request === 'number' ? speech.request : undefined;
  const finished = speech.finished !== false;
  if (kind === 'heard' && !simSpeech.hidden) $('#heard').textContent = speech.text;
  if (kind === 'said' && !simSpeech.hidden) {
    simWords.textContent = speech.text;
    simSpeech.scrollTop = 0;
    if (finished) {
      lastLine = speech.text;
      speak();
    }
  }
  // (words still coming replace the line they continue: the same request, or the last unfinished line of that kind)
  let line = [...lines].reverse().find((one) => one.kind === kind && !one.finished && one.request === request);
  const stick = captions.scrollHeight - captions.scrollTop - captions.clientHeight < 24;
  if (!line) {
    const element = make('li', kind);
    element.append(make('b', '', kind), make('span'), make('time', '', clock()));
    line = { kind, request, finished, element };
    lines.push(line);
    captions.append(element);
    while (lines.length > 80) lines.shift()?.element.remove();
  }
  line.finished = finished;
  line.element.classList.toggle('partial', !finished);
  line.element.querySelector('span')!.textContent = speech.text;
  if (stick) captions.scrollTop = captions.scrollHeight;
};
const watchVoice = () => link.subscribe('voice/state', (message) => {
  const state = String((message as { state?: unknown })?.state ?? '');
  voiceState.textContent = state ? `voice: ${state}` : 'voice';
  voiceState.dataset.state = state;
});

// ------------------------------------------------------------------ topics

const topicsBox = $('#topics');
const topicsNote = $('#topics-note');
const filter = $<HTMLInputElement>('#filter');
const topicNames = $('#topic-names');
type Row = {
  topic: string; channel: Channel; heavy: boolean; open: boolean; gone: boolean;
  latest: unknown; bytes: number; count: number; times: number[]; last: number; changed: boolean;
  element: HTMLElement; rate: HTMLElement; preview: HTMLElement; body: HTMLPreElement; head: HTMLButtonElement; type: HTMLElement;
  /** Stops reading the topic for this open row; null while the row is closed (it then only overhears). */
  stop: (() => void) | null; refused: boolean;
};
const rows = new Map<string, Row>();
/** How often a shown topic's value is drawn: at most 5 times a second. */
const DRAW_EVERY_MS = 200;
const WINDOW_MS = 3000;

/** A topic's rate over the last few seconds, in words: "12.5 Hz", or how long ago it last said anything. */
function rateOf(topic: string): string {
  const row = rows.get(topic);
  if (!row || !row.count) return 'nothing yet';
  const now = performance.now();
  while (row.times.length && now - row.times[0] > WINDOW_MS) row.times.shift();
  if (row.times.length >= 2) {
    const span = Math.max(now - row.times[0], 1000 / 50);
    const hz = ((row.times.length - 1) * 1000) / Math.min(WINDOW_MS, span);
    return `${hz >= 10 ? hz.toFixed(0) : hz.toFixed(1)} Hz`;
  }
  const ago = (now - row.last) / 1000;
  return ago < 60 ? `${ago.toFixed(0)} s ago` : `${Math.round(ago / 60)} min ago`;
}

/** A value with its long strings and lists cut short, to be shown: a camera frame's base64 is not read by a person. */
function shortened(value: unknown, depth = 0): unknown {
  if (typeof value === 'string') return value.length > 160 ? `${value.slice(0, 48)}… (${value.length.toLocaleString('en')} characters)` : value;
  if (depth > 12 || value === null || typeof value !== 'object') return value;
  if (Array.isArray(value)) {
    const head = value.slice(0, 64).map((one) => shortened(one, depth + 1));
    return value.length > 64 ? [...head, `… ${value.length - 64} more`] : head;
  }
  return Object.fromEntries(Object.entries(value).map(([key, one]) => [key, shortened(one, depth + 1)]));
}

function rowFor(channel: Channel): Row {
  const element = make('div', 'topic');
  element.setAttribute('role', 'listitem');
  element.dataset.topic = channel.topic;
  const head = make('button', 'topic-head');
  head.type = 'button';
  head.setAttribute('aria-expanded', 'false');
  const names = make('span', 'names');
  const type = make('small', 'type', channel.schemaName);
  names.append(make('span', 'name', channel.topic), type);
  const rate = make('span', 'rate', '–');
  const preview = make('span', 'preview');
  head.append(names, rate, preview);
  const body = make('pre', 'json');
  body.hidden = true;
  element.append(head, body);
  const row: Row = {
    topic: channel.topic, channel, heavy: isSound(channel), open: false, gone: false, latest: undefined, bytes: 0, count: 0, times: [], last: 0,
    changed: false, element, rate, preview, body, head, type, stop: null, refused: false,
  };
  preview.textContent = CLOSED(row);
  // (what comes on the topic, whoever reads it: the row asks for it only while it is open)
  link.overhear(row.topic, (message, bytes) => {
    row.latest = message;
    row.bytes = bytes;
    row.count += 1;
    row.last = performance.now();
    row.times.push(row.last);
    if (row.times.length > 400) row.times.splice(0, row.times.length - 400);
    row.changed = true;
  });
  head.addEventListener('click', () => {
    row.open = !row.open;
    head.setAttribute('aria-expanded', String(row.open));
    body.hidden = !row.open;
    row.changed = true;
    watch(row, row.open);
    draw(row);
  });
  return row;
}

/** A closed row's line, for a topic nothing on the page reads: the topics list needs only the bridge's channels. */
const CLOSED = (row: Row) => (row.heavy ? 'sound blocks · open to read' : 'open to read');

/** Reads a row's topic while it is open: a reader that only asks the bridge for it (the row overhears what comes). */
function watch(row: Row, on: boolean) {
  if (on && !row.stop) {
    row.stop = link.subscribe(row.topic, () => undefined);
  } else if (!on && row.stop) {
    row.stop();
    row.stop = null;
  }
}

// Both columns float over the canvas. Reserve the middle for orbiting.
const folded = (name: string) => {
  const section = $<HTMLDetailsElement>('#fold-' + name);
  return section.hidden || !section.open;
};
const narrow = matchMedia('(max-width: 759px)');
function fitPanels() {
  const sides = !panels.hidden && !narrow.matches;
  const top = Math.ceil($('#bar').getBoundingClientRect().bottom) + 12;
  document.body.style.setProperty('--top', top + 'px');
  lamp?.stage.setRoom({
    left: sides ? $('#side').offsetWidth + 18 : 0,
    right: sides ? $('#messages').offsetWidth + 18 : 0,
    top, bottom: !panels.hidden && narrow.matches ? panels.offsetHeight : 0,
  });
}
let stopVoice: (() => void) | undefined;
let stopWords: (() => void)[] = [];
function syncPanels() {
  const open = !panels.hidden;
  const simulated = !simSpeech.hidden;
  $('#fold-sim').hidden = !simulated;
  showRoom(open && simulated && !folded('sim') && !folded('sound'));
  setCamera(devices.camera && ((open && !folded('camera')) || replay.active()));
  const sound = open && !folded('sound');
  if (!sound) {
    listening.stop();
    stopVoice?.();
    stopVoice = undefined;
  } else stopVoice ??= watchVoice();
  if (sound) {
    if (!stopWords.length) stopWords = [
      link.subscribe('voice/heard', message => caption('heard', message)),
      link.subscribe('voice/said', message => caption('said', message)),
    ];
  } else for (const stop of stopWords.splice(0)) stop();
  for (const row of rows.values()) if (row.open) watch(row, open && !folded('topics'));
  fitPanels();
}
function setPanels(open: boolean) {
  panels.hidden = !open;
  inspect.setAttribute('aria-expanded', String(open));
  inspect.querySelector('span')!.textContent = open ? 'Hide all panes' : 'Show all panes';
  syncPanels();
  $('#panel-menu').hidePopover();
  $('#menu').focus({ preventScroll: true });
}
const replay = makeReplay(link, devices, camera, syncPanels);
if (lamp) lamp.office.afterDraw = replay.frame;
function showDevices() {
  for (const button of document.querySelectorAll<HTMLButtonElement>('[data-device]')) {
    const key = button.dataset.device as keyof Devices;
    const enabled = devices[key];
    button.setAttribute('aria-pressed', String(enabled));
    const title = key === 'camera' ? 'Camera' : key === 'mic' ? 'Mic' : 'Speaker';
    button.title = title + (enabled ? ' on' : ' off') + ' in Mirror and replay';
    if (!button.querySelector('svg')) button.textContent = key === 'camera' ? (enabled ? 'On' : 'Off') : title + (enabled ? ' on' : ' muted');
    button.onclick = () => {
      devices[key] = !devices[key];
      try { localStorage.setItem('mirror.' + key, devices[key] ? 'open' : 'closed'); } catch { /* session only */ }
      if (!simSpeech.hidden) {
        const relay = document.querySelector<HTMLButtonElement>('#sim-media [data-media=' + key + ']');
        if (relay && (relay.getAttribute('aria-pressed') === 'true') !== devices[key]) relay.click();
      }
      if (!devices[key] && key !== 'camera') listening.stop();
      showDevices();
      replay.restart();
      syncPanels();
    };
  }
}
showDevices();
mountPanels(syncPanels);
$('#fold-sim').addEventListener('toggle', syncPanels);
inspect.onclick = () => setPanels(panels.hidden);
window.addEventListener('resize', fitPanels);
new ResizeObserver(fitPanels).observe($('#bar'));
const fullscreen = $<HTMLButtonElement>('#fullscreen');
fullscreen.disabled = !document.fullscreenEnabled;
fullscreen.onclick = async () => {
  try {
    if (document.fullscreenElement) await document.exitFullscreen();
    else await document.documentElement.requestFullscreen();
  } catch { fullscreen.title = 'Full screen is unavailable in this window'; }
};
document.addEventListener('fullscreenchange', () => {
  fullscreen.setAttribute('aria-pressed', String(!!document.fullscreenElement));
  fullscreen.title = document.fullscreenElement ? 'Exit full screen (F)' : 'Full screen (F)';
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && document.fullscreenElement) { void document.exitFullscreen(); return; }
  if (event.key === 'Escape' && $('#panel-menu').matches(':popover-open')) return;
  if (event.key === 'Escape' && document.body.classList.contains('clean')) {
    document.body.classList.remove('clean');
    setPanels(true);
    return;
  }
  if (event.key === 'Escape' && !panels.hidden) { setPanels(false); return; }
  if (event.ctrlKey || event.metaKey || event.altKey || event.repeat ||
      (event.target as Element)?.closest?.('input,select,textarea,[contenteditable]')) return;
  if (event.key.toLowerCase() === 'f') fullscreen.click();
  if (event.key.toLowerCase() === 't') {
    document.body.classList.toggle('clean', !panels.hidden);
    setPanels(panels.hidden);
  }
});
syncPanels();

function draw(row: Row) {
  const read = link.reading(row.topic);
  // (a subscription the bridge refused is said, with when it is asked for again, until it is taken)
  const refusal = read ? link.refusalOf(row.topic) : null;
  row.element.classList.toggle('refused', refusal !== null);
  if (refusal) {
    row.refused = true;
    row.rate.textContent = 'refused';
    row.preview.textContent = `refused by the bridge: ${refusal.why} · ${refusal.retryInMs ? `asked again in ${Math.ceil(refusal.retryInMs / 1000)} s` : 'asked again'}`;
    return;
  }
  if (row.refused) {
    row.refused = false;
    row.changed = true;
    if (row.count === 0) row.preview.textContent = read ? '' : CLOSED(row);
  }
  // (a topic nobody on the page reads: no rate and no value, which would be an old one; it is read when opened)
  row.element.classList.toggle('unread', !read);
  if (!read) {
    row.rate.textContent = '–';
    row.preview.textContent = CLOSED(row);
    row.count = 0;
    row.times = [];
    row.latest = undefined;
    return;
  }
  row.rate.textContent = row.count ? rateOf(row.topic) : 'nothing yet';
  if (!row.changed) return;
  row.changed = false;
  if (row.count === 0) return;
  const short = shortened(row.latest);
  const line = typeof short === 'string' ? short : JSON.stringify(short);
  row.preview.textContent = line.length > 400 ? `${line.slice(0, 400)}…` : line;
  if (row.open) row.body.textContent = `${typeof short === 'string' ? short : JSON.stringify(short, null, 2)}\n\n${row.bytes.toLocaleString('en')} bytes · ${clock()}`;
}

function applyFilter() {
  const words = filter.value.trim().toLowerCase();
  let shown = 0;
  for (const row of rows.values()) {
    const hidden = words !== '' && !row.topic.toLowerCase().includes(words) && !row.channel.schemaName.toLowerCase().includes(words);
    row.element.hidden = hidden;
    if (!hidden) shown += 1;
  }
  const live = [...rows.values()].filter((row) => !row.gone).length;
  topicsNote.textContent = words ? `${shown} of ${rows.size}` : `${live}${live !== rows.size ? ` (and ${rows.size - live} gone)` : ''}`;
}

function syncTopics() {
  const now = new Map<string, Channel>();
  for (const channel of link.channels.values()) if (!now.has(channel.topic)) now.set(channel.topic, channel);
  for (const [topic, channel] of now) {
    let row = rows.get(topic);
    if (!row) {
      row = rowFor(channel);
      rows.set(topic, row);
    }
    row.channel = channel;
    row.type.textContent = channel.schemaName;
  }
  // (a topic that went keeps its row and its last value, greyed: topics come and go, and it is read again if it comes back)
  for (const row of rows.values()) {
    row.gone = !now.has(row.topic);
    row.element.classList.toggle('gone', row.gone);
  }
  const sorted = [...rows.values()].sort((a, b) => a.topic.localeCompare(b.topic));
  if (sorted.some((row, i) => topicsBox.children[i] !== row.element)) topicsBox.replaceChildren(...sorted.map((row) => row.element));
  topicNames.replaceChildren(...sorted.map((row) => new Option(row.topic)));
  applyFilter();
  syncSoundTopics();
  counts.textContent = `${now.size} topics · ${link.services.size} services`;
}
link.onChannels = syncTopics;
filter.addEventListener('input', applyFilter);
// (a shown topic is drawn at most 5 times a second, the newest that came: the rest come and go unseen)
window.setInterval(() => {
  if (!panels.hidden && !folded('topics')) for (const row of rows.values()) if (!row.element.hidden) draw(row);
}, DRAW_EVERY_MS);

// ------------------------------------------------------------------ publish

const publishTopic = $<HTMLInputElement>('#publish-topic');
const publishBody = $<HTMLTextAreaElement>('#publish-body');
const publishNote = $('#publish-note');
/** The topic last sent on: a refusal of it is shown beside the Publish button. */
let published = '';
link.onRefused = (topic, why) => {
  if (topic !== published) return;
  publishNote.dataset.bad = 'true';
  publishNote.textContent = `refused by the bridge: ${why}`;
};
$<HTMLFormElement>('#publish').addEventListener('submit', (event) => {
  event.preventDefault();
  const topic = publishTopic.value.trim();
  publishNote.dataset.bad = 'true';
  if (!topic) { publishNote.textContent = 'a topic first'; return; }
  let message: unknown;
  try {
    message = JSON.parse(publishBody.value);
  } catch (error) {
    publishNote.textContent = `not JSON: ${error instanceof Error ? error.message : String(error)}`;
    return;
  }
  try {
    link.publish(topic, message);
    published = topic;
    publishNote.dataset.bad = 'false';
    // (sent, not taken: Foxglove's protocol acknowledges nothing, and the bridge says only a refusal, shown here)
    publishNote.textContent = `sent on ${topic} at ${clock()}`;
    publishNote.title = 'The bridge acknowledges nothing it takes: a refusal from it shows here.';
  } catch (error) {
    publishNote.textContent = error instanceof Error ? error.message : String(error);
  }
});

// ------------------------------------------------------------------ call a service

const callService = $<HTMLSelectElement>('#call-service');
const callBody = $<HTMLTextAreaElement>('#call-body');
const callNote = $('#call-note');
const callReply = $<HTMLPreElement>('#call-reply');
/** A request to begin from, for the services DESIGN.md names; others begin from {}. */
const EXAMPLES: Record<string, unknown> = {
  'voice/say': { text: 'Hello from Mirror' },
  'body/mood': { gesture: 'nod' },
  'body/gaze': {},
  'actions/call': { op: 'call', name: '', args: {} },
  'skills/call': { op: 'call', name: '', args: {} },
  'think/fast': { prompt: 'A warm one-line hello' },
  'think/slow': { task: "Check tomorrow's weather" },
  'lamp/socket': { path: '/run/…sock', line: {} },
};
let edited = false;
callBody.addEventListener('input', () => { edited = true; });
const example = (name: string) => JSON.stringify(EXAMPLES[name] ?? (/echo/.test(name) ? { hello: 'mirror' } : {}), null, 1).replace(/\n\s*/g, ' ');
/** The service the person calls: the first offered until they choose another. It is kept through a lost link and
    through a bridge that comes back without it: then none is selected (it is listed as not advertised) and Call
    refuses, rather than another service taking a request written for this one. */
let chosenService = '';
callService.addEventListener('change', () => {
  if (!callService.value) return;
  chosenService = callService.value;
  if (!edited) callBody.value = example(chosenService);
  syncServices();
});
function syncServices() {
  const names = [...new Set([...link.services.values()].map((service) => service.name))].sort();
  if (!chosenService && names.length) {
    chosenService = names[0];
    if (!edited) callBody.value = example(chosenService);
  }
  const missing = chosenService !== '' && !names.includes(chosenService);
  const options = [...(missing ? [new Option(`${chosenService} (not advertised)`, '')] : []), ...names.map((name) => new Option(name, name))];
  if (options.map((option) => option.text).join('\n') !== [...callService.options].map((option) => option.text).join('\n')) callService.replaceChildren(...options);
  callService.value = missing ? '' : chosenService;
  counts.textContent = `${new Set([...link.channels.values()].map((channel) => channel.topic)).size} topics · ${link.services.size} services`;
}
link.onServices = syncServices;
$<HTMLFormElement>('#call').addEventListener('submit', (event) => {
  event.preventDefault();
  const name = callService.value;
  callNote.dataset.bad = 'true';
  if (!name) {
    callNote.textContent = chosenService ? `${chosenService} is not advertised now: nothing was called` : 'the lamp offers no services yet';
    return;
  }
  let request: unknown;
  try {
    request = JSON.parse(callBody.value || '{}');
  } catch (error) {
    callNote.textContent = `not JSON: ${error instanceof Error ? error.message : String(error)}`;
    return;
  }
  const started = performance.now();
  callNote.dataset.bad = 'false';
  callNote.textContent = `calling ${name}…`;
  callReply.classList.remove('bad');
  link.call(name, request).then((reply) => {
    callNote.textContent = `${name} replied in ${Math.round(performance.now() - started)} ms`;
    callReply.textContent = typeof reply === 'string' ? reply : JSON.stringify(shortened(reply), null, 2);
  }, (error: unknown) => {
    callNote.dataset.bad = 'true';
    callNote.textContent = `${name} failed after ${Math.round(performance.now() - started)} ms`;
    callReply.classList.add('bad');
    callReply.textContent = error instanceof Error ? error.message : String(error);
  });
});

// ------------------------------------------------------------------ for a browser test (tests/mirror.spec.ts)

declare global {
  interface Window {
    mirror?: {
      ready: Promise<boolean>; drawn: () => number[]; said: () => number[]; soundBlocks: () => number; link: Link;
      listening: () => { phase: string; topic: string; note: string; lost: number; blocks: number; cancelled: number; pending: number; sequence: number | null; level: number };
      Player: typeof Player;
      ring: () => number[];
    };
  }
}
window.mirror = {
  ready: modelReady, drawn: () => lamp?.drawn() ?? [], said: () => lamp?.said() ?? [], soundBlocks: () => player.blocks, link,
  listening: () => ({
    phase: listening.phase, topic: listening.topic, note: listening.note, lost: player.lost, blocks: player.blocks, cancelled: player.cancelled,
    pending: player.pending, sequence: player.header?.sequence ?? null, level: player.levelAt(),
  }),
  Player,
  ring: () => lamp?.ringNow() ?? [],
};
