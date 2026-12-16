// What the page's voice looks like on the lamp: what the microphone is (capture) and whether the lamp's own speech plays (playing) are
// two things kept apart, so a muted or denied microphone stays struck through while the lamp speaks (as audio.js keeps them).
const CAPTURE = ['listening', 'muted', 'denied'];
export function createVoiceLook() {
  let capture = 'off';
  let playing = false;
  return {
    // The microphone's state (audio.js: listening, muted, denied, off); off also ends any speech.
    setCapture(state) { capture = CAPTURE.includes(state) ? state : 'off'; if (capture === 'off' && state === 'off') playing = false; },
    setPlaying(on) { playing = on === true; },
    // The mark in the shade, how strong the listening mark is, and the speaker's rings.
    look() { return { mark: capture, rings: playing, dim: playing && capture === 'listening' }; },
  };
}
