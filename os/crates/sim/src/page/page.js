// The virtual lamp's own page (lamp-sim --page, page.rs): this browser is the lamp's microphone, speaker and camera. All three are on
// by default: the person's yes is the browser's own question. What a person turns off here stays off, over reloads and later runs.
import { createAudio } from './audio.js';

const element = (id) => document.getElementById(id);
const say = (text) => { element('state').textContent = text; };
const log = (line) => { element('log').textContent = `${line}\n${element('log').textContent}`.slice(0, 2000); };

// The token comes in the link's fragment, which is never sent in a request; it is kept for this tab only and taken off the address bar.
if (location.hash.length > 1) sessionStorage.setItem('lamp-token', location.hash.slice(1));
history.replaceState(null, '', location.pathname);
const token = sessionStorage.getItem('lamp-token') ?? '';

if (element('mirror')) element('happen').open = false;

let socket;
let speaking = false;
let playing = null; // the clip being played
const send = (message) => { if (socket?.readyState === WebSocket.OPEN) socket.send(message); };
const tell = (message) => send(JSON.stringify(message));
const audio = createAudio({ send, sendJson: () => {} });

// The camera: allowed with the button, open only while the lamp is looking, so the laptop's camera light means someone is.
let allowed = false;
let wanted = false;
let eyes = null;
let camera = null; // the open stream, and the timer that sends its pictures
const closeCamera = () => {
  if (!camera) return;
  clearInterval(camera.timer);
  camera.stream.getTracks().forEach((track) => track.stop());
  camera = null;
  seen.hidden = true;
  seen.srcObject = null;
};
const seen = element('seen'); // what the lamp sees, shown only while it looks
let opening = false; // one open at a time: two would share the one <video>, and the loser would stop the picture it shows
const openCamera = async () => {
  if (opening) return;
  opening = true;
  try { await startCamera(); } finally { opening = false; }
};
const startCamera = async () => {
  const stream = await navigator.mediaDevices.getUserMedia({ video: { width: 640, height: 360 }, audio: false });
  const video = seen;
  video.srcObject = stream;
  await video.play();
  if (camera || !allowed || !wanted) { stream.getTracks().forEach((track) => track.stop()); return; }
  video.hidden = false;
  const canvas = document.createElement('canvas');
  canvas.width = 320;
  canvas.height = Math.round((320 * video.videoHeight) / video.videoWidth) || 180;
  const context = canvas.getContext('2d');
  const timer = setInterval(() => {
    context.drawImage(video, 0, 0, canvas.width, canvas.height);
    canvas.toBlob((blob) => { if (blob && wanted && eyes?.readyState === WebSocket.OPEN) eyes.send(blob); }, 'image/jpeg', 0.7);
  }, 166);
  camera = { stream, timer };
};
const look = async () => {
  element('looking').textContent = allowed && wanted ? 'The lamp is looking.' : '';
  if (!allowed || !wanted) { closeCamera(); return; }
  if (!camera) await openCamera().catch((error) => log(`No camera: ${error.message}`));
};
const stopEyes = () => { allowed = false; wanted = false; eyes?.close(); eyes = null; look(); };

const shown = (id, on) => {
  element(id).setAttribute('aria-pressed', String(on));
  element(id).querySelector('b').textContent = on ? 'on' : 'off';
};
const labels = () => {
  shown('camera', allowed);
  shown('speaker', speaking);
  shown('mic', audio.state() === 'listening');
};

const hush = () => {
  globalThis.speechSynthesis?.cancel();
  try { playing?.stop(); } catch { /* not started, or over */ }
  playing = null;
};

const off = (what) => localStorage.getItem(`lamp-off-${what}`) === '1';
const keep = (what, on) => { if (on) localStorage.removeItem(`lamp-off-${what}`); else localStorage.setItem(`lamp-off-${what}`, '1'); };
// A browser plays nothing before a click or a key in the page, so until then the lamp's voice stays where it was.
const clicked = () => navigator.userActivation?.hasBeenActive ?? true;
const hint = () => { element('hint').textContent = !speaking && !off('speaker') && !clicked() ? 'Click here to hear the lamp.' : ''; };

const speakerOn = async () => {
  const answer = await audio.speaker();
  if (!answer.ok) { log(`The browser did not give its speaker: ${answer.why}`); return; }
  speaking = true;
  tell({ speaker: true });
  labels();
  hint();
};
element('speaker').addEventListener('click', async () => {
  keep('speaker', !speaking);
  if (speaking) { speaking = false; hush(); tell({ speaker: false }); labels(); return; }
  await speakerOn();
});
document.addEventListener('click', (event) => {
  if (!element('speaker').contains(event.target) && !element('speaker').disabled && !speaking && !off('speaker')) speakerOn();
});

const micOn = async () => { await audio.start(); labels(); };
element('mic').addEventListener('click', async () => {
  const listening = audio.state() === 'listening';
  keep('mic', !listening);
  if (listening) { audio.mute(); labels(); return; }
  await micOn();
});
let asking = false; // one camera question at a time
const cameraOn = async () => {
  if (allowed || asking) return;
  asking = true;
  try {
    // The browser's own question now, at the button; the camera is closed again until the lamp looks.
    (await navigator.mediaDevices.getUserMedia({ video: true, audio: false })).getTracks().forEach((track) => track.stop());
  } catch (error) { log(`No camera: ${error.message}`); return; } finally { asking = false; }
  if (socket.readyState !== WebSocket.OPEN || off('camera')) return;
  allowed = true;
  eyes = new WebSocket(`ws://${location.host}/see`);
  eyes.onopen = () => eyes.send(JSON.stringify({ t: token }));
  eyes.onmessage = (event) => { wanted = JSON.parse(event.data).wanted === true; look(); };
  eyes.onclose = () => { if (allowed) { stopEyes(); labels(); } };
  labels();
};
element('camera').addEventListener('click', async () => {
  keep('camera', !allowed);
  if (allowed) { stopEyes(); labels(); return; }
  await cameraOn();
});
// The microphone and the camera in one question; each is then turned on by itself, and says why if it cannot be.
const turnOn = async () => {
  hint();
  const wants = { audio: !off('mic'), video: !off('camera') };
  if (wants.audio && wants.video) {
    try { (await navigator.mediaDevices.getUserMedia(wants)).getTracks().forEach((track) => track.stop()); } catch { /* said below */ }
  }
  if (socket.readyState !== WebSocket.OPEN) return;
  if (!off('speaker') && clicked()) speakerOn();
  if (!off('mic')) micOn();
  if (!off('camera')) cameraOn();
};
audio.events.addEventListener('denied', (event) => { log(event.detail?.why ?? 'No microphone.'); labels(); });

// The room: each button is one of `lamp-sim`'s own commands.
for (const button of document.querySelectorAll('[data-sim]')) {
  button.addEventListener('click', () => {
    tell({ sim: button.dataset.sim.split(' ') });
    log(button.textContent);
    button.classList.remove('fired');
    void button.offsetWidth; // the glow starts again on a second tap
    button.classList.add('fired');
    clearTimeout(button.fading);
    button.fading = setTimeout(() => button.classList.remove('fired'), 700); // also where motion is reduced and nothing fades
  });
}
element('hear').addEventListener('submit', (event) => {
  event.preventDefault();
  const words = element('words').value.trim();
  if (!words) return;
  tell({ sim: ['hear', words] });
  log(`You said: ${words}`);
  element('words').value = '';
});

const line = (message) => {
  log(`The lamp says: ${message.text}`);
  const done = () => tell({ done: message.id });
  if (!globalThis.speechSynthesis) { done(); return; }
  const spoken = new SpeechSynthesisUtterance(message.text);
  spoken.onend = done;
  spoken.onerror = done;
  speechSynthesis.speak(spoken);
};

const clip = async (bytes) => {
  const id = Number(new DataView(bytes.buffer, bytes.byteOffset + 1, 8).getBigUint64(0, true));
  try {
    const context = new AudioContext();
    const buffer = await context.decodeAudioData(bytes.slice(9).buffer);
    playing = context.createBufferSource();
    playing.buffer = buffer;
    playing.connect(context.destination);
    playing.onended = () => { tell({ done: id }); context.close(); };
    playing.start();
  } catch (error) {
    log(`A clip this browser cannot play: ${error.message}`);
    tell({ done: id });
  }
};

socket = new WebSocket(`ws://${location.host}/live`);
socket.binaryType = 'arraybuffer';
socket.onopen = () => tell({ t: token });
socket.onmessage = (event) => {
  if (typeof event.data !== 'string') {
    const bytes = new Uint8Array(event.data);
    if (bytes[0] === 3) clip(bytes); else audio.hear(bytes);
    return;
  }
  const message = JSON.parse(event.data);
  if (message.type === 'ready') {
    say('Connected to the virtual lamp.');
    element('speaker').disabled = false;
    element('mic').disabled = false;
    element('camera').disabled = false;
    element('room').disabled = false;
    turnOn();
    element('room').disabled = false;
  } else if (message.type === 'say') line(message);
  else if (message.type === 'stop') hush();
};
socket.onclose = () => {
  audio.stop();
  hush();
  speaking = false;
  stopEyes();
  labels();
  element('camera').disabled = true;
  element('room').disabled = true;
  element('speaker').disabled = true;
  element('mic').disabled = true;
  element('hint').textContent = '';
  say('Not connected: the lamp ended, another page took over, or this link is old. Open the link lamp-sim printed.');
};
