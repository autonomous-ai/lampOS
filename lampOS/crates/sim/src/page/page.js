// The virtual lamp's own page (lamp-sim --page, page.rs): this browser is the lamp's microphone and speaker. Nothing is opened before a
// button, and the microphone only after the browser's own question.
import { createAudio } from './audio.js';

const element = (id) => document.getElementById(id);
const say = (text) => { element('state').textContent = text; };
const log = (line) => { element('log').textContent = `${line}\n${element('log').textContent}`.slice(0, 2000); };

// The token comes in the link's fragment, which is never sent in a request; it is kept for this tab only and taken off the address bar.
if (location.hash.length > 1) sessionStorage.setItem('lamp-token', location.hash.slice(1));
history.replaceState(null, '', location.pathname);
const token = sessionStorage.getItem('lamp-token') ?? '';

let socket;
let speaking = false;
let playing = null; // the clip being played
const send = (message) => { if (socket?.readyState === WebSocket.OPEN) socket.send(message); };
const tell = (message) => send(JSON.stringify(message));
const audio = createAudio({ send, sendJson: () => {} });

const labels = () => {
  element('speaker').textContent = speaking ? 'Turn the speaker off' : 'Turn the speaker on';
  element('mic').textContent = audio.state() === 'listening' ? 'Turn the microphone off' : 'Turn the microphone on';
};

const hush = () => {
  globalThis.speechSynthesis?.cancel();
  try { playing?.stop(); } catch { /* not started, or over */ }
  playing = null;
};

element('speaker').addEventListener('click', async () => {
  if (speaking) { speaking = false; hush(); tell({ speaker: false }); labels(); return; }
  const answer = await audio.speaker();
  if (!answer.ok) { log(`The browser did not give its speaker: ${answer.why}`); return; }
  speaking = true;
  tell({ speaker: true });
  labels();
});

element('mic').addEventListener('click', async () => {
  if (audio.state() === 'listening') audio.mute(); else await audio.start();
  labels();
});
audio.events.addEventListener('denied', (event) => { log(event.detail?.why ?? 'No microphone.'); labels(); });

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
  } else if (message.type === 'say') line(message);
  else if (message.type === 'stop') hush();
};
socket.onclose = () => {
  audio.stop();
  hush();
  speaking = false;
  labels();
  element('speaker').disabled = true;
  element('mic').disabled = true;
  say('Not connected: the lamp ended, another page took over, or this link is old. Open the link lamp-sim printed.');
};
