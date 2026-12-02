// The page's script has no browser test, so this keeps it whole: it parses as a module, and the parts that make the page
// (the panel, the log, the picture, the listener for the server's messages) are all still there, the listener last.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

const source = readFileSync(new URL('../examples/twin/panel.js', import.meta.url), 'utf8');

test('panel.js parses as a module', (t) => {
  const folder = mkdtempSync(join(tmpdir(), 'try-panel-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const copy = join(folder, 'panel.mjs');
  writeFileSync(copy, source);
  const checked = spawnSync(process.execPath, ['--check', copy], { encoding: 'utf8' });
  assert.equal(checked.status, 0, checked.stderr);
});

test('panel.js still builds the panel, shows a picture and listens for the server, and ends with that listener', () => {
  for (const part of ['function row(', 'function section(', 'function showPicture(', "id: 'panel'", "addEventListener('twin-message'", 'const hearing = ', "detail.type === 'audio'", "detail.type === 'hear'"]) {
    assert.ok(source.includes(part), `panel.js lost ${part}`);
  }
  assert.match(source, /addEventListener\('twin-open', \(\) => \{ movesAllowed = false;/, 'a new connection is asked the yes again (the server forgot it)');
  assert.match(source.trimEnd(), /addEventListener\('twin-message'[\s\S]*\}\);$/, 'the twin-message listener is the last statement');
});

test('the sound button: off ends a speaker-only page\'s place as the lamp\'s audio, and a page with no real voice behind it does not attach', () => {
  const off = source.slice(source.indexOf('if (on && unlocked) {', source.indexOf('button.onclick')), source.indexOf("send({ type: 'hear', on: false })"));
  assert.match(off, /speakerOnly\?\.\(\) && window\.twinAudio\.state\?\.\(\) === 'off'\) window\.twinAudio\.stop\(\)/, 'off calls twinAudio.stop() for a speaker-only page (it sends page_audio off)');
  assert.match(source, /if \(lampVoice && window\.twinAudio\?\.speaker\)/, 'attaches as the speaker only when a real voice runs behind the page');
  assert.match(source, /const lampPlays = \(\) => lampVoice && /, 'the browser voice stays quiet only when the lamp has a voice here');
  assert.match(source, /typeof d\.voice === 'boolean'\) lampVoice = d\.voice/, 'the twin says whether a real voice runs (page_audio.voice)');
});

test('the twin tells the page whether a real voice runs behind its speaker', () => {
  const server = readFileSync(new URL('../examples/twin/server.js', import.meta.url), 'utf8');
  const lamp = readFileSync(new URL('../examples/twin/virtual-lamp.js', import.meta.url), 'utf8');
  assert.match(server, /available: true, voice: options\['page-audio-voice'\] !== 'no'/);
  assert.match(server, /voice: options\['page-audio-voice'\] !== 'no', log/, 'the bridge answers an ask with the same flag');
  assert.match(lamp, /'--page-audio-voice', realVoice \? 'yes' : 'no'/);
});

test('the sound starts on, says plainly that a click unlocks it, and the first click or key anywhere does what the button does', () => {
  assert.match(source, /let on = available;/, 'sound starts on');
  assert.match(source, /'on, click anywhere to hear the lamp'/, 'until the first gesture the button says so');
  assert.match(source, /addEventListener\('pointerdown', first, true\);\s*window\.addEventListener\('keydown', first, true\);/, 'the first click or key anywhere');
  assert.match(source, /if \(on && !unlocked\) enable\(\);/);
  assert.match(source, /if \(!on \|\| !unlocked \|\| typeof text/, 'no browser speech before the gesture');
});

test('a real voice is told to the page only with --real-voice and a key for it', async () => {
  const { voiceKeySet } = await import('../examples/twin/virtual-lamp.js');
  assert.equal(voiceKeySet('keys file: x (absent)\nmain.gemini: not set\nown.deepseek: not set\nown.deepseek_url: not set\nown.openai: not set\nrelay.key: not set\n'), false);
  assert.equal(voiceKeySet('own.deepseek_url: set\nrelay.key: not set\n'), false, 'a url alone is not a key');
  assert.equal(voiceKeySet('relay.key: set (file)\n'), true);
  assert.equal(voiceKeySet('main.gemini: not set\nown.elevenlabs: set (env)\n'), true);
});

test('the page starts with the person\'s calibration (not the model file\'s), and a new default drops the calibrations kept before it', () => {
  const page = readFileSync(new URL('../examples/twin/index.html', import.meta.url), 'utf8');
  assert.match(page, /const DEFAULT_CAL = \{ yaw: \{ zero_deg: 0, sign: -1 \}, shoulder: \{ zero_deg: 46, sign: 1 \}, elbow: \{ zero_deg: 56\.6, sign: -1 \}, roll: \{ zero_deg: 0, sign: 1 \}, pitch: \{ zero_deg: -43, sign: -1 \} \};/);
  assert.match(page, /JSON\.stringify\(\[model\.joints\.map\(\(j\) => \[j\.name, j\.sign, j\.zero_deg, j\.axis\]\), DEFAULT_CAL\]\)/, 'the saved calibration is tied to the default');
  assert.match(page, /bodyReach\.drawnZero\(limits\[joint\.name\], startOf\(joint\)\.zero_deg, undefined\)/, 'a lamp that says its own stand still wins');
});
