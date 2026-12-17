// Only the simulator relay owns media tracks. A mute cancels a capture,
// never a button press (the relay's second mic press submits speech).
export type Device = 'camera' | 'mic' | 'speaker';
function wanted(key: Device) {
  try { return localStorage.getItem('mirror.' + key) !== 'closed'; }
  catch { return true; }
}
export const devices = { camera: wanted('camera'), mic: wanted('mic'), speaker: wanted('speaker') };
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
    if (devices.mic) relay.startMic();
    else relay.discardMic();
  } else if (key === 'camera') relay.setCamera(devices.camera);
  else relay.setSpeaker(devices.speaker);
}

export function bindRelay(next?: Relay) {
  if (relay === next) return;
  relay?.discardMic();
  relay?.setCamera(false);
  relay?.setSpeaker(false);
  relay = next;
  for (const key of ['camera', 'mic', 'speaker'] as const) apply(key);
}

export function mountDevices(changed: (device: Device) => void) {
  for (const button of document.querySelectorAll<HTMLButtonElement>('#devices [data-device]')) {
    const key = button.dataset.device as Device;
    const label = button.getAttribute('aria-label');
    const draw = () => {
      button.setAttribute('aria-pressed', String(devices[key]));
      button.title = label + (devices[key] ? ' enabled' : ' muted') + ' in Mirror';
    };
    button.onclick = () => {
      devices[key] = !devices[key];
      try { localStorage.setItem('mirror.' + key, devices[key] ? 'open' : 'closed'); } catch { /* session only */ }
      apply(key);
      draw();
      changed(key);
    };
    draw();
  }
}
