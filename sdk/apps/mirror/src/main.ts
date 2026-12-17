// Mirror: the lamp's own page, served by pai-bridge at http://<lamp>:8765/ (~/lamp-tools/lamp-sdk/DESIGN.md). Open it
// in any browser on the lamp's network, with nothing to install, and the lamp is there live:
//   the lamp       lamp-school's 3D lamp, posed from body/joint_states, its ring from light/state (lamp.ts)
//   the camera     the bridge's camera/jpeg channel (foxglove.CompressedImage, a base64 JPEG)
//   sound          the menu monitors a microphone (mic1/audio, mic2/audio: json+pcm) through WebAudio (listen.ts); captions
//                  of what the lamp heard and said (voice/heard, voice/said: lamp_msgs/Speech) and what its voice is
//                  doing (voice/state)
//   topics         every topic with its rate and latest value; a filter; a click opens one
//   publish, call  a message on any topic, and a call to any of the bridge's services
// It talks to the bridge at the page's own address, or at ?lamp=host:port (link.ts), and reconnects by itself.

import './style.css';
import { airReadings, touchReading } from './readings.ts';
import { mountMoments } from './moments.ts';
import { mountGallery } from './rooms/gallery.ts';
import { HOME, roomOf } from './rooms/index.ts';
import { customize } from './customize/index.ts';
import { mountPanels, openPanel } from './panels.ts';
import { headPat } from './senses.ts';
import { Link, type Channel, type LinkState } from './link.ts';
import { cameraSource } from './cameraSource.ts';
import { makeReplay } from './replay.ts';
import { mountClip } from './clip.ts';
import { browserSenses } from './browser.ts';
import { CameraTurn } from './cameraturn.ts';
import { bindRelay, devices, mountDevices, selectInputs } from './devices.ts';
import { profile } from './profile.ts';
import { mountLearn } from './learn/index.ts';
import { Listening, Player } from './listen.ts';
import { isTestPicture } from './card.ts';
import { LIGHT_LASTS_MS, LampClock, ShownLight, ago, captureAge } from './fresh.ts';
import { isLoopback, destination, hostPort, mirrorOf, servingLamp, switchTo } from './address.ts';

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
const { address, robot: physical, refused: foreign } = destination(window.location, asked);
const url = (window.location.protocol === 'https:' || /^wss:/i.test(asked.get('lamp') ?? '') ? 'wss' : 'ws') + '://' + address + '/';
const link = new Link(url, { refused: foreign ?? undefined });
$('#lamp-name').textContent = profile.name;
const panels = $('#panels');
const inspect = $('#inspect');
const gallery = $<HTMLDialogElement>('#gallery');
$('#room').onclick = () => gallery.showModal();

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
  params.delete('lamp');
  params.delete('room');
  params.set('robot', to.lamp);
  window.location.search = params.toString();
});
const ownMirror = $<HTMLAnchorElement>('#lamp-mirror');
const wanted = hostPort(address);
if (foreign && wanted) {
  ownMirror.href = mirrorOf(wanted, window.location.protocol);
  ownMirror.textContent = `open ${wanted}'s own Mirror`;
  ownMirror.hidden = false;
}
document.title = `Mirror · ${profile.name}`;

const pill = $('#link-state');
const server = $('#server');
const counts = $('#counts');
const showState = (state: LinkState) => {
  pill.dataset.phase = state.phase;
  pill.querySelector('b')!.textContent = state.phase === 'open' ? '' : state.phase === 'connecting' ? 'connecting…'
    : state.phase === 'refused' ? 'refused' : 'reconnecting…';
  pill.title = state.why ? address + ' · ' + state.why : address;
  pill.querySelector('i')!.setAttribute('aria-label', state.phase === 'open' ? 'Connected' : state.phase);
  // (a lamp that turned this page down says why in the header, not a silent retry)
  server.textContent = state.phase === 'refused' ? (state.why ?? '') : (link.info?.name ?? '');
  server.dataset.level = state.phase === 'refused' ? '2' : '';
};
const simSpeech = $('#sim-speech');
const synth = window.speechSynthesis;
let lastLine = '';
const speak = () => {
  if (!devices.speaker || !lastLine || !synth || !window.SpeechSynthesisUtterance) return;
  if (mediaServices.includes('sim/speech') || mediaServices.includes('sim/host_speaker')) return;
  synth.cancel();
  synth.speak(new SpeechSynthesisUtterance(lastLine));
};

// Never lend local devices to a remote or redirected bridge. Only the kit
// simulator served by this same loopback endpoint can advertise the relay.
const note = $('#media-note');
let mediaServices = '';
let live = false;
let place = HOME;
const liveRoom = $<HTMLButtonElement>('#live-room');
document.body.dataset.place = physical ? 'robot' : HOME;
if (physical) {
  $('#room').hidden = true;
  $('#record').hidden = true;
}
/** Go to a room by its place id: one from src/rooms/index.ts, or 'live'. */
function chooseRoom(id: string) {
  const room = roomOf(id);
  if (id === place || (id === 'live' ? liveRoom.hidden : !room)) return;
  place = id;
  live = id === 'live';
  document.body.dataset.place = id;
  const label = room?.label ?? 'This computer';
  $('#room span').textContent = label;
  $('#devices .live-badge').hidden = !live;
  $('#room').setAttribute('aria-label', 'Change room · ' + (live ? 'LIVE · ' : '') + label);
  note.hidden = true;
  // Release the previous camera owner before the other source starts.
  if (!live) selectInputs('simulated');
  clearPicture('');
  roomLevel = 0;
  for (const line of lines.splice(0)) line.element.remove();
  listening.stop();
  lamp?.stage.setPlace(id);
  lamp?.stage.shot(live || !asked.has('person') ? 'hero' : 'two');
  syncMoments(live);
  replay.restart();
  window.dispatchEvent(new CustomEvent('mirror:place', {detail:{id}}));
  if (live) selectInputs('live');
  updateLearn('camera');
  updateLearn('mic');
  syncPanels();
}
liveRoom.onclick = () => { gallery.close(); chooseRoom('live'); };
window.addEventListener('pagehide', () => { if (live) chooseRoom(HOME); });
function hostSpeaker() {
  if (mediaServices.includes('sim/host_speaker')) {
    void link.call('sim/host_speaker', {on: devices.speaker}).catch(() => {});
  }
}
window.setInterval(() => { if (!devices.speaker) hostSpeaker(); }, 2000);
function syncRelay() {
  const local = !physical && isLoopback(location.hostname) && address === location.host && window.top === window;
  const names = local && !simSpeech.hidden ? [...link.services.values()].map(s => s.name)
    .filter(name => ['sim/sense', 'sim/host_speaker', 'sim/listen', 'sim/speech', 'sim/speaker'].includes(name)).sort().join(',') : '';
  if (names === mediaServices) return;
  mediaServices = names;
  liveRoom.hidden = !names.split(',').includes('sim/sense');
  hostSpeaker();
  if (live && liveRoom.hidden) chooseRoom(HOME);
  connectMedia();
}
function connectMedia() {
  bindRelay();
  note.hidden = true;
  if (mediaServices) {
    synth?.cancel();
    bindRelay(browserSenses(link, $<HTMLButtonElement>('#send-speech'), message => {
      note.textContent = message;
      note.hidden = !message;
    }, source, rms => { roomLevel = rms; }, clearPicture));
  }
}

link.onState = (state) => {
  if (state.phase !== 'open') {
    source.disconnected();
    roomLevel = 0;
  }
  simSpeech.hidden = physical || state.phase !== 'open' || link.info?.name !== 'simulated lamp-bridge';
  syncRelay();
  const robot = state.phase === 'open' && simSpeech.hidden;
  document.body.classList.toggle('robot-link', robot);
  if (!live) selectInputs(robot ? 'robot' : 'simulated');
  if (lamp) lamp.stage.simulated = !simSpeech.hidden;
  if (simSpeech.hidden && lastLine) {
    lastLine = '';
    synth?.cancel();
  }
  showState(state);
  replay.restart();
  syncPanels();
  if (state.phase !== 'open') headTurn.reset();
  syncHeadCamera();
  if (state.phase !== 'open') stagePeople?.clear();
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
  const canvas = $<HTMLCanvasElement>('#stage');
  const attach = customize(canvas, () => openPanel('customize'), color => lamp && profile.matchRing(lamp, color));
  lamp = profile.create(canvas, showModelFailed, attach);
  if (physical) {
    // Share the studio geometry only. Live owns computer capture and is never entered here.
    lamp.stage.setPlace('live');
    lamp.stage.shot('hero');
  }
  if (!physical && asked.get('people') === 'lineup') {
    // Every look side by side in front of the desk, each doing something different.
    const office = lamp.office;
    const lineup = [['owner', 'wave'], ['ana', 'gesture'], ['ben', 'toast'], ['ren', 'stand'], ['kim', 'dance'], ['elder', 'stand'], ['young', 'talk']] as const;
    void Promise.all(lineup.map(([look, action], i) => office.addPerson({
      at: { x: [-1.5, -1, -.45, .3, .75, 1.22, 1.7][i], y: -.73, z: [.25, .45, .6, .66, .6, .4, .2][i] }, facing: -.15 + .08 * (i - 3), look, action,
    }))).then(() => { $<HTMLCanvasElement>('#stage').dataset.person = 'lineup'; })
      .catch(error => console.warn('Could not load the people', error));
    lamp.stage.shot('wide');
  }
  if (!physical && asked.get('people') === 'party') {
    // A party in front of the desk, run through the same stage code as a scene: turns at talking, everyone else
    // listening, someone dancing, someone with a glass.
    const office = lamp.office;
    void import('./stagepeople.ts').then(({ StagePeople }) => {
      const stage = new StagePeople(office, () => office.roomScene);
      const centre = [.3, .95];
      const spot = (x: number, z: number): [number, number, number] =>
        [x, z, Math.atan2(centre[0] - x, centre[1] - z) * 180 / Math.PI];
      const crowd = [
        { id: 'you', name: 'You', at: spot(-.75, 1.2), pose: 'stand', colour: '#46503f' },
        { id: 'ana', name: 'Ana', at: spot(-.45, .5), pose: 'stand', colour: '#b5653f' },
        { id: 'ben', name: 'Ben', at: spot(.25, .3), pose: 'drink', colour: '#46607a' },
        { id: 'kim', name: 'Kim', at: spot(1.05, .5), pose: 'dance', colour: '#c9b48a' },
        { id: 'elder', name: 'Lee', at: spot(1.3, 1.15), pose: 'stand', colour: '#7b6a58' },
      ];
      const turns = [['ana', 'elder', 'Ana says: Did you see the lamp dance to that song?'], ['elder', 'ana', 'Lee says: I did! It kept the beat better than me.'],
        ['you', 'ben', 'You says: Next round, it picks the music.']] as const;
      let turn = 0;
      const tick = () => {
        const [who, to, line] = turns[turn++ % turns.length];
        stage.show(crowd.map(p => p.id === who ? { ...p, speaking: true, look: to } : p), 'party', [line]);
      };
      tick();
      window.setInterval(tick, 4200);
      $<HTMLCanvasElement>('#stage').dataset.person = 'party';
    }).catch(error => console.warn('Could not load the party', error));
    lamp.stage.shot('wide');
  }
  if (!physical && asked.has('person')) {
    const action = asked.get('person') || 'type';
    const seated = ['type', 'sit', 'lean', 'look', 'talk', 'wave', 'cards', 'write', 'read'].includes(action);
    const office = lamp.office;
    // Seated moves at the desk, over the shoulder; standing scene moves on the open floor beside it, whole body in
    // the wide shot, as a scenario room would place them with addPerson.
    // &floor previews any move on the open floor, facing the camera (a seated one as on an invisible chair).
    const placed = !asked.has('floor') && (seated || ['stand', 'walk'].includes(action)) ? office.placePerson(action)
      : office.addPerson(action === 'plank' ? { at: { x: 1.75, y: -.73, z: .5 }, facing: -Math.PI / 2, action: 'plank' }
        : { at: { x: 1.05, y: -.73, z: .25 }, facing: -.45, action: action as never, look: (asked.get('look') ?? undefined) as never })
        .then(person => {
          $<HTMLCanvasElement>('#stage').dataset.person = action;
          // ?say=… has the preview person speak that line every few seconds, to see the mouth follow the words.
          const line = asked.get('say');
          if (line) { person.say(line); window.setInterval(() => person.say(line), Math.max(3000, line.length * 90)); }
        });
    void placed.catch(error => console.warn('Could not load the person', error));
    lamp.stage.shot(seated && !asked.has('floor') ? 'two' : 'wide');
  }
  lamp.office.headBone = profile.head;
  if (!physical) headPat($<HTMLCanvasElement>('#stage'), link, (x, y) => lamp?.office.onHead(x, y, profile.head) ?? false);
  lampNote.textContent = 'bringing in the model';
  modelReady = lamp.load(new URL(profile.model, document.baseURI).href).then(() => true, (error: unknown) => {
    showModelFailed(`The robot could not be loaded: ${error instanceof Error ? error.message : String(error)}`);
    return false;
  });
} catch (error) {
  showModelFailed(error instanceof Error ? error.message : String(error));
  modelReady = Promise.resolve(false);
}
// ------------------------------------------------------------------ the robot's camera in a simulated room
// The simulator's robot sees the 3D room: a 320x240 picture from its head, twice a second, on camera/jpeg
// (headcam.ts). Never toward a real robot and never in the Live room (whose camera is this computer's webcam).
// The claim is the simulator's sim/camera turn, as the webcam's.
let headLoading: Promise<void> | null = null;
/** Publishes only where the simulator takes messages; a refusal is the bridge's to say, never a page error. */
const headSend = (topic: string, message: unknown) => {
  if (link.state.phase !== 'open' || !link.info?.capabilities.includes('clientPublish')) return false;
  try { link.publish(topic, message); return true; } catch { return false; }
};
// Made before anything subscribes, so the simulator's first word on who has the camera is never missed.
const headTurn = new CameraTurn(headSend);
function syncHeadCamera() {
  const office = lamp?.office;
  // The camera icon is this computer's webcam, shown in Live only; the head camera is the simulated room's own picture.
  const want = !!office && link.state.phase === 'open' && !simSpeech.hidden
    && document.body.dataset.place !== 'live' && document.visibilityState === 'visible';
  if (!want) {
    headTurn.stop();
    office?.headCamera?.stop();
    return;
  }
  if (!office.headCamera) {
    headLoading ??= import('./headcam.ts').then(({ HeadCamera }) => {
      const turn = headTurn;
      // The turn is claimed with the first frame that is ready, never before (headcam.ts CameraTurn).
      office.headCamera ??= new HeadCamera(frame => { turn.frame(frame); });
      office.headCamera.quiet = () => turn.away;
    }).finally(() => { headLoading = null; syncHeadCamera(); });
    return;
  }
  if (!office.headCamera.active) office.headCamera.start();
}
// Who has the simulator's camera: our own turn, another tab's (this tab then keeps quiet), or nobody's.
link.subscribe('sim/camera/source', message => headTurn.source(message));
window.addEventListener('mirror:place', syncHeadCamera);

// ------------------------------------------------------------------ the simulator's people
// Everyone in the simulated scene (sim/stage), drawn in the open room by stagepeople.ts; loaded on the first stage
// that has someone in it. The ?person= preview places its own person instead.
let stagePeople: import('./stagepeople.ts').StagePeople | undefined;
let stageLoading: Promise<unknown> | undefined;
// A voice speaking a scene person's line (moments, speechSynthesis) tells their mouth how long it takes:
// window.dispatchEvent(new CustomEvent('mirror:say', { detail: { who, text, seconds } })), text null at its end.
window.addEventListener('mirror:say', event => {
  const { who, text, seconds } = (event as CustomEvent).detail ?? {};
  if (typeof who === 'string') stagePeople?.say(who, typeof text === 'string' ? text : null, typeof seconds === 'number' ? seconds : undefined);
});
let stageFloor: number | undefined;
link.subscribe('sim/scene', message => {
  const floor = (message as { place?: { floor?: unknown } })?.place?.floor;
  stageFloor = typeof floor === 'number' && Number.isFinite(floor) ? floor : undefined;
  if (stagePeople) stagePeople.floor = stageFloor ?? -0.73;
});
// While a moment plays, the camera takes the scene's shot (a visitor walking up to a counter is seen in 'visit'),
// and returns to the hero shot when it ends. The person previews and the Live room keep their own camera.
let stageShot = '';
function followShot(stage: { playing?: unknown; shot?: unknown }) {
  if (!lamp || asked.has('person') || asked.has('people') || document.body.dataset.place === 'live') return;
  const wanted = stage.playing === true && typeof stage.shot === 'string' && ['two', 'visit', 'wide', 'hero'].includes(stage.shot) ? stage.shot : '';
  if (wanted === stageShot) return;
  stageShot = wanted;
  lamp.stage.shot((wanted || 'hero') as 'hero');
}
link.subscribe('sim/stage', message => {
  followShot((message ?? {}) as { playing?: unknown; shot?: unknown });
  const { people, scene, lines } = (message ?? {}) as { people?: unknown; scene?: unknown; lines?: string[] };
  const place = typeof scene === 'string' ? scene : '';
  const office = lamp?.office;
  if (!office || simSpeech.hidden || asked.has('person') || asked.has('people') || !Array.isArray(people)) return;
  if (stagePeople) { stagePeople.show(people, place, lines); return; }
  if (!people.length) return;
  stageLoading ??= import('./stagepeople.ts').then(({ StagePeople }) => {
    stagePeople = new StagePeople(office, () => office.roomScene);
    stagePeople.changed = shown => { $<HTMLCanvasElement>('#stage').dataset.stagePeople = String(shown); };
    if (stageFloor !== undefined) stagePeople.floor = stageFloor;
    stagePeople.show(people, place, lines);
  });
});
document.addEventListener('visibilitychange', syncHeadCamera);

const NAMES = profile.joints;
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
function clearPicture(label: string) {
  newestPicture = '';
  camera.removeAttribute('src');
  cameraEmpty.textContent = label || 'No picture yet';
  cameraEmpty.hidden = false;
  simulated = false;
  arrived = frames = 0;
  captured = null;
}
const source = cameraSource(link, label => clearPicture(live && !label.startsWith('Webcam') ? 'Waiting for webcam' : label));
const takePicture = (message: unknown) => {
  const image = message as { frame_id?: unknown; data?: unknown; format?: unknown; timestamp?: unknown };
  if (typeof image?.data !== 'string' || !image.data) return;
  if (!simSpeech.hidden && (image.frame_id === 'webcam') !== live) return;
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
// A recording and the open pane share one subscription, both gated by the camera control.
const cameraFrame = $('#camera-frame');
let stopCamera: (() => void) | null = null;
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
  if (!camera.hasAttribute('src')) return;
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
  cameraSimulated.hidden = !(stopCamera && simulated);
  $('#camera-toggle').title = !devices.camera ? 'Camera off in Mirror' : simulated
    ? 'Showing a test card, no live webcam picture' : 'Show camera feed in Mirror';
  cameraNote.textContent = !stopCamera ? 'camera/jpeg · closed: not read'
    : !link.channelOf('camera/jpeg') ? `camera/jpeg · not advertised${when}${last}` : `camera/jpeg · ${rateOf('camera/jpeg')}${size}${when}${last}`;
  cameraFrame.title = cameraNote.textContent;
};
window.setInterval(showCamera, 250);
setCamera(false);

// ------------------------------------------------------------------ sound and captions

const player = new Player();
const audioTopic = $<HTMLSelectElement>('#audio-topic');
const audioNote = $('#audio-note');
const meter = $('#meter').querySelector('i')!;
const isSound = (channel: Channel) => /^(pai|lamp)_msgs\/Audio$/.test(channel.schemaName) || /(^|\/)(audio|sleep_audio|play)$/.test(channel.topic);
// A developer may opt into monitoring a bus stream. Never loop a live mic to
// the speakers by default. Both the source and the output respect mute.
let chosenSound = '';
let roomLevel = 0;
let stopLevel: (() => void) | undefined;
const listening = new Listening(player, (topic, listener) => link.subscribe(topic, listener), () => {
  audioTopic.setAttribute('aria-busy', String(listening.phase === 'starting'));
  if (listening.phase === 'off') audioTopic.value = chosenSound = '';
});
audioTopic.addEventListener('change', () => {
  chosenSound = audioTopic.value;
  if (!chosenSound) { listening.stop(); return; }
  listening.choose(chosenSound);
  void listening.start();
});
window.setInterval(() => {
  const now = performance.now(), level = listening.phase === 'on' ? player.levelAt(now) : roomLevel;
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
function syncMonitor() {
  audioTopic.disabled = live || !devices.speaker || panels.hidden || folded('sound');
  for (const opt of audioTopic.options) opt.disabled = !!opt.value && !devices.mic && !opt.value.endsWith('/play');
  if ((audioTopic.disabled || audioTopic.selectedOptions[0]?.disabled) && listening.phase !== 'off') listening.stop();
}
function syncSoundTopics() {
  const offered = [...new Set([...link.channels.values()].filter(isSound).map((channel) => channel.topic))].sort();
  const shown = chosenSound && !offered.includes(chosenSound) ? [...offered, chosenSound].sort() : offered;
  const label = (topic: string) => (offered.includes(topic) ? topic : `${topic} (not advertised)`);
  if (!audioTopic.options.length || shown.map(label).join('\n') !== [...audioTopic.options].slice(1).map((option) => option.text).join('\n')) {
    audioTopic.replaceChildren(new Option("Off", ""), ...shown.map((topic) => new Option(label(topic), topic)));
  }
  audioTopic.value = chosenSound;
  syncMonitor();
  if (chosenSound) listening.choose(chosenSound);
}

const transcripts = { heard: $('#captions'), said: $('#said-lines') };
const voiceState = $('#voice-state');
type Caption = { kind: 'heard' | 'said'; request?: number; finished: boolean; element: HTMLLIElement };
const lines: Caption[] = [];
const caption = (kind: 'heard' | 'said', message: unknown) => {
  const speech = message as { text?: unknown; finished?: unknown; request?: unknown };
  if (typeof speech?.text !== 'string') return;
  const request = typeof speech.request === 'number' ? speech.request : undefined;
  const finished = speech.finished !== false;
  if (kind === 'said' && !simSpeech.hidden && finished) {
    lastLine = speech.text;
    speak();
  }
  // (words still coming replace the line they continue: the same request, or the last unfinished line of that kind)
  let line = [...lines].reverse().find((one) => one.kind === kind && !one.finished && one.request === request);
  const captions = transcripts[kind];
  const stick = captions.scrollHeight - captions.scrollTop - captions.clientHeight < 24;
  if (!line) {
    const element = make('li', kind);
    element.append(make('b', '', kind === 'heard' ? 'Heard: ' : 'Said: '), make('span'));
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
  const section = document.querySelector<HTMLDetailsElement>('#fold-' + name);
  return !section || section.hidden || !section.open;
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
const air = $('#air-readings'), touch = $('#last-touch');
let pad = '';
const feeds = [
  { pane: 'sound', topic: 'voice/heard', read: (m: unknown) => caption('heard', m) },
  { pane: 'say', topic: 'voice/said', read: (m: unknown) => caption('said', m) },
  { pane: 'touch', topic: 'controls/touch', read: (m: unknown) => {
    touch.textContent = pad = touchReading(m);
  } },
  { pane: 'touch', topic: 'controls/pet', read: () => {
    touch.textContent = pad ? pad + ' · Pet' : 'Pet detected';
    pad = '';
  } },
  { pane: 'feel', topic: 'air/state', read: (m: unknown) => {
    const rows = airReadings(m);
    air.replaceChildren(...rows.flatMap(([name, value]) => [make('dt', '', name), make('dd', '', value)]));
    if (!rows.length) air.append(make('dt', '', 'No air readings'));
  } },
];
const subscriptions = new Map<string, () => void>();
function syncPanels() {
  const open = !panels.hidden;
  setCamera(devices.camera && (replay.active() || (open && !folded('camera'))));
  const sound = open && !folded('sound');
  syncMonitor();
  if (sound && devices.mic && !live) {
    stopLevel ??= link.subscribe('ears/level', message => {
      const db = (message as {level_db?: number})?.level_db;
      if (typeof db === 'number') roomLevel = 10 ** (db / 20);
    });
  } else {
    stopLevel?.();
    stopLevel = undefined;
    if (!live || !devices.mic) roomLevel = 0;
  }
  if (!sound) {
    stopVoice?.();
    stopVoice = undefined;
  } else stopVoice ??= watchVoice();
  for (const {pane, topic, read} of feeds) {
    const stop = subscriptions.get(topic);
    if (open && !folded(pane)) {
      if (!stop) subscriptions.set(topic, link.subscribe(topic, read));
    } else if (stop) {
      stop();
      subscriptions.delete(topic);
    }
  }
  for (const row of rows.values()) if (row.open) watch(row, open && !folded('topics'));
  fitPanels();
}
let previousFocus: HTMLElement | null = null;
function setPanels(open: boolean) {
  if (!open && document.activeElement instanceof HTMLElement) previousFocus = document.activeElement;
  panels.hidden = !open;
  inspect.setAttribute('aria-expanded', String(open));
  inspect.querySelector('span')!.textContent = open ? 'Hide all panes' : 'Show all panes';
  syncPanels();
  $('#panel-menu').hidePopover();
  const fallback = document.body.classList.contains('clean') ? '[data-device=speaker]' : '#menu';
  const target = open && previousFocus?.checkVisibility({visibilityProperty:true}) ? previousFocus : $(fallback);
  target.focus({ preventScroll: true });
  if (open) previousFocus = null;
}
// While the clip panel covers the room, the room rests unless something is recording it.
let clipOpen = false;
const rest = () => {
  if (!lamp) return;
  lamp.office.resting = clipOpen && !replay.active();
  lamp.office.busy = replay.active();
};
const recorder = physical ? null : makeReplay(link, devices, camera, () => { syncPanels(); rest(); });
const replay = recorder ?? { active: () => false, frame: undefined, devices() {}, channels() {}, restart() {} };
if (lamp) lamp.office.afterDraw = replay.frame;
recorder?.connect(mountClip(open => { clipOpen = open; rest(); }));
mountDevices(key => {
  replay.devices();
  updateLearn(key);
  if (key === 'speaker') hostSpeaker();
  if (key === 'camera') { headTurn.reset(); syncHeadCamera(); }
  if (key === 'speaker' && !devices.speaker) synth?.cancel();
  if (key === 'mic' && !devices.mic) note.hidden = true;
  syncPanels();
});
mountPanels(syncPanels, profile.senses);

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
  if (document.querySelector('dialog[open]') || event.defaultPrevented || event.isComposing || event.repeat) return;
  if (event.key === 'Escape' && event.composedPath().includes(document.getElementById('learn-tour')!)) return;
  if (event.key === 'Escape' && document.fullscreenElement) { void document.exitFullscreen(); return; }
  if (event.key === 'Escape' && $('#panel-menu').matches(':popover-open')) return;
  if (event.key === 'Escape' && document.body.classList.contains('clean')) {
    document.body.classList.remove('clean');
    setPanels(true);
    return;
  }
  if (event.key === 'Escape' && !panels.hidden) { setPanels(false); return; }
  if (event.ctrlKey || event.metaKey || event.altKey ||
      (event.target as Element)?.closest?.('input,select,textarea,[contenteditable]')) return;
  if (event.key.toLowerCase() === 'f') fullscreen.click();
  if (!physical && event.key.toLowerCase() === 'r') $<HTMLButtonElement>('#record').click();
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
  replay.channels();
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
const syncMoments = physical ? () => {} : mountMoments(link);
function syncServices() {
  syncMoments(live);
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
link.onServices = () => { syncServices(); syncRelay(); };
const updateLearn = mountLearn(link, profile.id, !physical);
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
// Last: a room asked for in the address is chosen at once, which needs everything above.
if (!physical) mountGallery(link, chooseRoom, gallery);
