// The two sets of controls share one preference per device. The simulator
// relay alone owns getUserMedia, permissions and track lifetimes.
export type Device = 'camera' | 'mic' | 'speaker';
function wanted(key: Device) {
  try { return localStorage.getItem('mirror.' + key) !== 'closed'; }
  catch { return true; }
}
export const devices = { camera: wanted('camera'), mic: wanted('mic'), speaker: wanted('speaker') };

export function mountDevices(changed: (device: Device) => void) {
  const buttons = document.querySelectorAll<HTMLButtonElement>('[data-device]');
  function draw() {
    for (const button of buttons) {
      const key = button.dataset.device as Device;
      const enabled = devices[key];
      const label = key === 'camera' ? 'Camera' : key === 'mic' ? 'Mic' : 'Speaker';
      button.setAttribute('aria-pressed', String(enabled));
      button.title = label + (enabled ? ' on' : ' off') + ' in Mirror';
      if (!button.querySelector('svg')) button.textContent = key === 'camera'
        ? (enabled ? 'On' : 'Off') : label + (enabled ? ' on' : ' muted');
    }
  }
  for (const button of buttons) button.onclick = () => {
    const key = button.dataset.device as Device;
    devices[key] = !devices[key];
    try { localStorage.setItem('mirror.' + key, devices[key] ? 'open' : 'closed'); } catch { /* session only */ }
    const relay = document.querySelector<HTMLButtonElement>('#sim-media:not([hidden]) [data-media=' + key + ']');
    if (relay && (relay.getAttribute('aria-pressed') === 'true') !== devices[key]) relay.click();
    draw();
    changed(key);
  };
  draw();
}
