// Only the simulator relay owns media tracks. A mute cancels a capture,
// never a button press (the relay's second mic press submits speech).
export type Device = 'camera' | 'mic' | 'speaker';
function wanted(key: Device) {
  try { return localStorage.getItem('mirror.' + key) !== 'closed'; }
  catch { return true; }
}
const preferences = { camera: wanted('camera'), mic: wanted('mic'), speaker: wanted('speaker') };
// Simulated senses do not inherit the last webcam and microphone mutes.
let inputs: 'simulated' | 'live' | 'robot' = 'simulated';
export const devices = {
  get camera() { return inputs === 'simulated' || preferences.camera; },
  get mic() { return inputs === 'simulated' || preferences.mic; },
  get speaker() { return preferences.speaker; },
};

export function selectInputs(source: typeof inputs) {
  if (source === inputs) return;
  inputs = source;
  apply('mic');
  apply('camera');
}

type Relay = {
  setCamera(enabled: boolean): void;
  setSpeaker(enabled: boolean): void;
  startMic(): void;
  discardMic(): void;
};
let relay: Relay | undefined;
function apply(key: Device) {
  if (!relay) return;
  if (key === 'mic') {
    if (inputs === 'live' && devices.mic) relay.startMic();
    else relay.discardMic();
  } else if (key === 'camera') relay.setCamera(inputs === 'live' && devices.camera);
  else relay.setSpeaker(devices.speaker);
}

export function bindRelay(next?: Relay) {
  if (relay === next) return;
  relay?.discardMic();
  relay?.setCamera(false);
  relay?.setSpeaker(false);
  relay = next;
  for (const key of ['mic', 'camera', 'speaker'] as const) apply(key);
}

export function mountDevices(changed: (device: Device) => void) {
  for (const button of document.querySelectorAll<HTMLButtonElement>('#devices [data-device]')) {
    const key = button.dataset.device as Device;
    const label = button.getAttribute('aria-label');
    const draw = () => {
      button.setAttribute('aria-pressed', String(preferences[key]));
      button.title = label + (preferences[key] ? ' enabled' : ' muted') + ' in Mirror';
    };
    button.onclick = () => {
      preferences[key] = !preferences[key];
      try { localStorage.setItem('mirror.' + key, preferences[key] ? 'open' : 'closed'); } catch { /* session only */ }
      apply(key);
      draw();
      changed(key);
    };
    draw();
  }
}
