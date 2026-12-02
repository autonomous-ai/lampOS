// Mirror: the lamp's own page, served by lamp-bridge at http://<lamp>:8765/ (~/lamp-tools/lamp-sdk/DESIGN.md). Open it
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
import { Link, type Channel, type LinkState } from './link.ts';
import { LiveLamp } from './lamp.ts';
import { Player } from './listen.ts';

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
const link = new Link(url);

const addressBox = $<HTMLInputElement>('#address');
addressBox.value = address;
addressBox.size = Math.max(12, address.length);
addressBox.addEventListener('keydown', (event) => {
  if (event.key !== 'Enter') return;
  const next = addressBox.value.trim();
  if (!next || next === address) return;
  const params = new URLSearchParams(window.location.search);
  params.set('lamp', next);
  window.location.search = params.toString();
});
document.title = `Mirror · ${address}`;

const pill = $('#link-state');
const server = $('#server');
const counts = $('#counts');
const showState = (state: LinkState) => {
  pill.dataset.phase = state.phase;
  pill.querySelector('b')!.textContent =
    state.phase === 'open' ? 'connected' : state.phase === 'connecting' ? 'connecting' : `disconnected, retrying in ${Math.max(1, Math.round((state.retryInMs ?? 0) / 1000))} s`;
  pill.title = state.why ? `last: ${state.why}` : '';
  server.textContent = link.info?.name ?? '';
};
link.onState = (state) => {
  showState(state);
  // (what the voice was doing is not known while the lamp is not heard)
  if (state.phase !== 'open') { voiceState.textContent = 'voice'; voiceState.dataset.state = ''; }
};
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
let lamp: LiveLamp | null = null;
let modelReady: Promise<boolean>;
try {
  lamp = new LiveLamp($<HTMLCanvasElement>('#stage'), (message) => { lampNote.textContent = message; });
  lampNote.textContent = 'bringing in the model';
  modelReady = lamp.load(new URL('lamp.glb', document.baseURI).href).then(() => true, () => false);
} catch (error) {
  lampNote.textContent = error instanceof Error ? error.message : String(error);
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
link.subscribe('light/state', (message) => {
  lamp?.light(message as object);
  const light = message as { on?: boolean; colour?: string; level?: number };
  lightChip.dataset.on = String(light.on !== false);
  lightChip.querySelector('span')!.textContent = light.on === false ? `off (${light.colour ?? '?'})` : `${light.colour ?? '?'} · ${light.level ?? '?'}`;
  const swatch = lightChip.querySelector('i')!;
  swatch.style.background = light.on === false ? 'transparent' : (TINT_CSS[String(light.colour)] ?? '#ffb547');
});
const TINT_CSS: Record<string, string> = {
  yellow: '#ffcc00', red: '#ff2a2a', green: '#1fff3a', blue: '#2f6bff', cyan: '#00e5ff', purple: '#a000ff', orange: '#ff6a00',
  pink: '#ff5a8a', white: '#fff0dc', warm: '#ff9a1f',
};
modelReady.then((ok) => { if (ok) lampNote.textContent = 'waiting for body/joint_states'; });
window.setInterval(() => {
  if (!lamp) return;
  const said = lamp.said(), age = lamp.age();
  said.forEach((degrees, i) => { jointCells[i].textContent = Number.isFinite(age) ? `${degrees.toFixed(1)}°` : '–'; });
  if (lampNote.textContent === 'bringing in the model') return;
  lampNote.textContent = !Number.isFinite(age) ? 'waiting for body/joint_states' : age < 1 ? `live · ${rateOf('body/joint_states')}` : `no joint states for ${Math.round(age)} s`;
  lampNote.dataset.stale = String(age >= 1);
  lampPane.dataset.stale = String(age >= 1);
}, 200);

// ------------------------------------------------------------------ the camera

const camera = $<HTMLImageElement>('#camera');
const cameraNote = $('#camera-note');
const cameraEmpty = $('#camera-empty');
let frames = 0;
let framed = 0;
link.subscribe('camera/jpeg', (message) => {
  const image = message as { data?: unknown; format?: unknown };
  if (typeof image?.data !== 'string' || !image.data) return;
  const format = typeof image.format === 'string' && /^[a-z0-9]+$/i.test(image.format) ? image.format.toLowerCase() : 'jpeg';
  camera.src = `data:image/${format};base64,${image.data}`;
  frames += 1;
  framed = performance.now();
});
camera.addEventListener('load', () => {
  cameraEmpty.hidden = true;
  camera.dataset.frames = String(frames);
});
window.setInterval(() => {
  const size = camera.naturalWidth ? ` · ${camera.naturalWidth}×${camera.naturalHeight}` : '';
  const age = framed ? (performance.now() - framed) / 1000 : Infinity;
  // (a picture more than two seconds old is the lamp's last, not its now: it is dimmed)
  camera.classList.toggle('stale', age > 2);
  cameraNote.textContent = !link.channelOf('camera/jpeg') ? `camera/jpeg · not advertised${Number.isFinite(age) ? `, last picture ${Math.round(age)} s ago` : ''}`
    : `camera/jpeg · ${rateOf('camera/jpeg')}${size}`;
}, 500);

// ------------------------------------------------------------------ sound and captions

const player = new Player();
const listen = $<HTMLButtonElement>('#listen');
const audioTopic = $<HTMLSelectElement>('#audio-topic');
const audioNote = $('#audio-note');
const meter = $('#meter').querySelector('i')!;
let stopListening: (() => void) | null = null;
const isSound = (channel: Channel) => channel.schemaName === 'lamp_msgs/Audio' || /(^|\/)(audio|sleep_audio|play)$/.test(channel.topic);
const listenTo = (topic: string) => {
  stopListening?.();
  stopListening = topic ? link.subscribe(topic, (message) => player.push(message)) : null;
};
listen.addEventListener('click', async () => {
  if (player.playing) {
    stopListening?.();
    stopListening = null;
    player.stop();
    listen.setAttribute('aria-pressed', 'false');
    listen.textContent = 'Listen';
    return;
  }
  try {
    await player.start();
  } catch (error) {
    audioNote.textContent = `no sound: ${error instanceof Error ? error.message : String(error)}`;
    return;
  }
  listen.setAttribute('aria-pressed', 'true');
  listen.textContent = 'Stop';
  listenTo(audioTopic.value);
});
audioTopic.addEventListener('change', () => { if (player.playing) listenTo(audioTopic.value); });
$<HTMLInputElement>('#volume').addEventListener('input', (event) => player.setVolume(Number((event.target as HTMLInputElement).value)));
window.setInterval(() => {
  const loud = player.playing && player.level > 0 ? Math.max(0, Math.min(1, (20 * Math.log10(player.level) + 60) / 60)) : 0;
  meter.style.transform = `scaleX(${loud.toFixed(3)})`;
  const header = player.header;
  audioNote.textContent = !player.playing ? (audioTopic.options.length ? '' : 'no sound topic')
    : header ? `${(header.sample_rate / 1000).toFixed(header.sample_rate % 1000 ? 1 : 0)} kHz · ${header.channels === 1 ? 'mono' : `${header.channels} ch`}${player.lost ? ` · ${player.lost} lost` : ''}`
      : 'waiting for sound';
}, 100);
const syncSoundTopics = () => {
  const topics = [...new Set([...link.channels.values()].filter(isSound).map((channel) => channel.topic))].sort();
  const was = audioTopic.value;
  if (topics.join('\n') === [...audioTopic.options].map((option) => option.value).join('\n')) return;
  audioTopic.replaceChildren(...topics.map((topic) => new Option(topic, topic)));
  audioTopic.value = topics.includes(was) ? was : topics.includes('mic1/audio') ? 'mic1/audio' : (topics[0] ?? '');
  if (player.playing && audioTopic.value && audioTopic.value !== was) listenTo(audioTopic.value);
};

const captions = $<HTMLOListElement>('#captions');
const voiceState = $('#voice-state');
type Caption = { kind: 'heard' | 'said'; request?: number; finished: boolean; element: HTMLLIElement };
const lines: Caption[] = [];
const caption = (kind: 'heard' | 'said', message: unknown) => {
  const speech = message as { text?: unknown; finished?: unknown; request?: unknown };
  if (typeof speech?.text !== 'string') return;
  const request = typeof speech.request === 'number' ? speech.request : undefined;
  const finished = speech.finished !== false;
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
link.subscribe('voice/heard', (message) => caption('heard', message));
link.subscribe('voice/said', (message) => caption('said', message));
link.subscribe('voice/state', (message) => {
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
  stop: (() => void) | null;
};
const rows = new Map<string, Row>();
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
    changed: false, element, rate, preview, body, head, type, stop: null,
  };
  if (row.heavy) preview.textContent = 'sound blocks · open to watch';
  head.addEventListener('click', () => {
    row.open = !row.open;
    head.setAttribute('aria-expanded', String(row.open));
    body.hidden = !row.open;
    row.changed = true;
    if (row.heavy) watch(row, row.open);
    draw(row);
  });
  return row;
}

function watch(row: Row, on: boolean) {
  if (on && !row.stop) {
    row.stop = link.subscribe(row.topic, (message, bytes) => {
      row.latest = message;
      row.bytes = bytes;
      row.count += 1;
      row.last = performance.now();
      row.times.push(row.last);
      if (row.times.length > 400) row.times.splice(0, row.times.length - 400);
      row.changed = true;
    });
  } else if (!on && row.stop) {
    row.stop();
    row.stop = null;
  }
}

function draw(row: Row) {
  row.rate.textContent = row.count ? rateOf(row.topic) : row.stop ? 'nothing yet' : '–';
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
      if (!row.heavy) watch(row, true);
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
window.setInterval(() => { for (const row of rows.values()) if (!row.element.hidden) draw(row); }, 400);

// ------------------------------------------------------------------ publish

const publishTopic = $<HTMLInputElement>('#publish-topic');
const publishBody = $<HTMLTextAreaElement>('#publish-body');
const publishNote = $('#publish-note');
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
    publishNote.dataset.bad = 'false';
    publishNote.textContent = `published on ${topic} at ${clock()}`;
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
  'fast_brain/ask': { prompt: 'A warm one-line hello' },
  'deep_brain/ask': { task: "Check tomorrow's weather" },
  'lamp/socket': { path: '/run/…sock', line: {} },
};
let edited = false;
callBody.addEventListener('input', () => { edited = true; });
const example = (name: string) => JSON.stringify(EXAMPLES[name] ?? (/echo/.test(name) ? { hello: 'mirror' } : {}), null, 1).replace(/\n\s*/g, ' ');
callService.addEventListener('change', () => { if (!edited) callBody.value = example(callService.value); });
link.onServices = () => {
  const names = [...new Set([...link.services.values()].map((service) => service.name))].sort();
  const was = callService.value;
  if (names.join('\n') !== [...callService.options].map((option) => option.value).join('\n')) {
    callService.replaceChildren(...names.map((name) => new Option(name, name)));
    callService.value = names.includes(was) ? was : (names[0] ?? '');
    if (!edited && callService.value !== was) callBody.value = example(callService.value);
  }
  counts.textContent = `${new Set([...link.channels.values()].map((channel) => channel.topic)).size} topics · ${link.services.size} services`;
};
$<HTMLFormElement>('#call').addEventListener('submit', (event) => {
  event.preventDefault();
  const name = callService.value;
  callNote.dataset.bad = 'true';
  if (!name) { callNote.textContent = 'the lamp offers no services yet'; return; }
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
    mirror?: { ready: Promise<boolean>; drawn: () => number[]; said: () => number[]; soundBlocks: () => number; link: Link };
  }
}
window.mirror = { ready: modelReady, drawn: () => lamp?.drawn() ?? [], said: () => lamp?.said() ?? [], soundBlocks: () => player.blocks, link };
