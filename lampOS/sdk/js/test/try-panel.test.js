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
  assert.match(source, /addEventListener\('pointerup', first, true\);\s*window\.addEventListener\('keydown', first, true\);/, 'the first click, tap or key anywhere');
  assert.match(source, /if \(!on \|\| unlocked\) return;\s*if \(await enable\(\)\)/);
  assert.match(source, /if \(!on \|\| !unlocked \|\| typeof text/, 'no browser speech before the gesture');
});

test('a real voice is told to the page only with --real-voice and the keys its route needs', async () => {
  const { voiceKeySet } = await import('../examples/twin/virtual-lamp.js');
  const keys = (...set) => ['main.gemini', 'own.deepseek', 'own.deepseek_url', 'own.deepgram', 'own.elevenlabs', 'own.openai', 'relay.key'].map((k) => `${k}: ${set.includes(k) ? 'set (file)' : 'not set'}`).join('\n');
  // --real-voice (Live) needs the Gemini key and nothing else.
  assert.equal(voiceKeySet(keys('main.gemini'), 'live'), true);
  assert.equal(voiceKeySet(keys('relay.key'), 'live'), false, 'relay-only with --real-voice has no voice');
  assert.equal(voiceKeySet(keys(), 'live'), false);
  // --real-voice=second needs the relay key, or deepseek + deepgram + (elevenlabs or openai).
  assert.equal(voiceKeySet(keys('relay.key'), 'second'), true);
  assert.equal(voiceKeySet(keys('main.gemini'), 'second'), false, 'Gemini-only with =second has no voice');
  assert.equal(voiceKeySet(keys('own.deepgram'), 'second'), false, 'a lone own.deepgram is not a route');
  assert.equal(voiceKeySet(keys('own.deepseek', 'own.deepgram'), 'second'), false, 'no speech key');
  assert.equal(voiceKeySet(keys('own.deepseek', 'own.deepgram', 'own.openai'), 'second'), true);
  assert.equal(voiceKeySet(keys('own.deepseek', 'own.deepgram', 'own.elevenlabs'), 'second'), true);
  assert.equal(voiceKeySet('own.deepseek_url: set\nrelay.key: not set\n', 'second'), false, 'a url alone is not a key');
  assert.equal(voiceKeySet('', 'second'), false, 'a failed voice-keys call is no voice');
});

test('the sound unlocks on the pointer RELEASE (a touch press is not an activation), leaves Escape alone, stays armed until the audio really runs, and a start gives way to Off', () => {
  assert.match(source, /addEventListener\('pointerup', first, true\)/);
  assert.doesNotMatch(source, /addEventListener\('pointerdown', first/);
  assert.match(source, /event\.type === 'keydown' && event\.key === 'Escape'\)\) return;/);
  assert.match(source, /if \(context\.state !== 'running'\) throw new Error/, 'on only when the browser really started its audio');
  assert.match(source, /if \(await enable\(\)\) \{\s*window\.removeEventListener\('pointerup', first, true\)/, 'the listeners go only after a good start');
  assert.match(source, /off: \(\) => \{ if \(unlocked\) set\(false\); \},/, 'a connect before the first unlock does not turn the default off');
  assert.match(source, /turn \+= 1;\s*if \(window\.twinAudio\?\.speakerOnly/, 'an Off press ends a start that is still waiting');
});

test('no word in the page, the rows or the README still names the old button', () => {
  for (const [name, text] of [['controls.js', readFileSync(new URL('../examples/twin/controls.js', import.meta.url), 'utf8')], ['README.md', readFileSync(new URL('../README.md', import.meta.url), 'utf8')]]) {
    assert.doesNotMatch(text, /turn(ed)? on ['"]Hear the lamp in this page['"]|when 'Hear the lamp in this page' is on/, `${name} says the old button name`);
  }
  assert.match(readFileSync(new URL('../README.md', import.meta.url), 'utf8'), /"Sound: on, click anywhere to hear the lamp"/);
});

test('the page starts with the person\'s calibration (not the model file\'s), and a new default drops the calibrations kept before it', () => {
  const page = readFileSync(new URL('../examples/twin/index.html', import.meta.url), 'utf8');
  assert.match(page, /const DEFAULT_CAL = \{ yaw: \{ zero_deg: 0, sign: -1 \}, shoulder: \{ zero_deg: 46, sign: 1 \}, elbow: \{ zero_deg: 56\.6, sign: -1 \}, roll: \{ zero_deg: 0, sign: 1 \}, pitch: \{ zero_deg: -43, sign: -1 \} \};/);
  assert.match(page, /JSON\.stringify\(\[model\.joints\.map\(\(j\) => \[j\.name, j\.sign, j\.zero_deg, j\.axis\]\), DEFAULT_CAL\]\)/, 'the saved calibration is tied to the default');
  assert.match(page, /bodyReach\.drawnZero\(limits\[joint\.name\], startOf\(joint\)\.zero_deg, undefined\)/, 'a lamp that says its own stand still wins');
});
