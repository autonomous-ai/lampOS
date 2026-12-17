import { expect, test, type Page } from '@playwright/test';
import { readFile } from 'node:fs/promises';

const aacSupported = (page: Page) => page.evaluate(async () => typeof AudioEncoder !== 'undefined' &&
  !!(await AudioEncoder.isConfigSupported({codec:'mp4a.40.2',sampleRate:48000,numberOfChannels:1,bitrate:96000})).supported);

// Count encoders that encode pictures of the room, so a test can tell nothing
// records unasked. The one-time warm-up encodes a single blank picture at time 0.
async function countEncoders(page: Page) {
  await page.addInitScript(() => {
    if (!window.VideoEncoder) return;
    const seen = new WeakSet<VideoEncoder>();
    const encode = VideoEncoder.prototype.encode;
    VideoEncoder.prototype.encode = function (frame: VideoFrame, options?: VideoEncoderEncodeOptions) {
      if (frame.timestamp > 0 && !seen.has(this) && document.getElementById('clip-panel')?.hasAttribute('open') !== true) {
        seen.add(this);
        document.body.dataset.encoders = String(Number(document.body.dataset.encoders || 0) + 1);
      }
      return encode.call(this, frame, options);
    };
  });
}

// The room's first draws can stall while shaders compile. Record after it is up.
async function roomDrawn(page: Page) {
  await expect(page.locator('#record')).toBeEnabled({timeout:45000});
  await expect(page.locator('#stage')).toHaveAttribute('data-environment', 'daylight', {timeout:30000});
  await page.evaluate(() => window.mirror!.ready);
  await page.waitForTimeout(1500);
}

async function durationOf(page: Page, url: string) {
  return page.evaluate(async source => {
    const video = document.createElement('video');
    video.src = source;
    await new Promise((resolve, reject) => { video.onloadedmetadata = resolve; video.onerror = reject; });
    return video.duration;
  }, url);
}

// Keep the clip's blob URL so the test can measure what was saved.
async function keepClipURL(page: Page) {
  await page.addInitScript(() => {
    const create = URL.createObjectURL.bind(URL);
    URL.createObjectURL = blob => {
      const url = create(blob);
      if (blob instanceof File) document.body.dataset.clip = url;
      return url;
    };
  });
}

test('Record captures nothing until pressed, then Stop opens a playing clip to save or discard', async ({page}) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  await countEncoders(page);
  await keepClipURL(page);
  await page.goto('/?quality=low');
  const record = page.locator('#record');
  await expect(record).toBeEnabled({timeout:45000});
  await expect(record).toHaveText('● Record');
  await roomDrawn(page);
  expect(await page.locator('body').getAttribute('data-encoders')).toBeNull();
  await expect(page.locator('#buffer, #clip, #download, #share')).toHaveCount(0);

  await record.click();
  await expect(record).toHaveText(/■ Stop 0:0\d/);
  await expect(record).toHaveAttribute('aria-pressed','true');
  await page.waitForTimeout(4200);
  await record.click();
  await expect(record).toHaveText('● Record');
  const panel = page.locator('#clip-panel');
  await expect(panel, await record.getAttribute('title') ?? '').toBeVisible();
  await expect(panel.locator('.clip-length')).toHaveText(/0:0[45]/);
  // The fake bridge's microphone tone reached the clip, so nothing warns about sound.
  if (await aacSupported(page)) await expect(panel.locator('.clip-note')).toHaveText('');
  await expect.poll(() => panel.locator('video').evaluate((v: HTMLVideoElement) => !v.paused && v.readyState >= 2), {timeout:10000}).toBe(true);

  const saved = page.waitForEvent('download');
  await panel.getByRole('button', {name:'Save'}).click();
  const file = await saved;
  expect(file.suggestedFilename()).toBe('lamp-clip.mp4');
  const data = await readFile(await file.path());
  expect(data.toString('ascii',4,8)).toBe('ftyp');
  expect(data.includes(Buffer.from('avc1'))).toBe(true);
  if (await aacSupported(page)) expect(data.includes(Buffer.from('mp4a'))).toBe(true);
  const seconds = await durationOf(page, (await page.locator('body').getAttribute('data-clip'))!);
  expect(seconds).toBeGreaterThan(3.6);
  expect(seconds).toBeLessThan(5);
  await expect(panel.locator('.clip-note')).toHaveText('Saved lamp-clip.mp4 to your Downloads.');
  // The first picture, which X and Messages show as the thumbnail, already carries
  // the title card: its amber accent bar sits at the card's left edge.
  const accent = await page.evaluate(async source => {
    const video = document.createElement('video');
    video.muted = true;
    video.src = source;
    await new Promise(resolve => { video.onloadeddata = resolve; });
    video.currentTime = 0;
    await new Promise(resolve => { video.onseeked = resolve; });
    const canvas = document.createElement('canvas');
    canvas.width = 1280;
    canvas.height = 720;
    const ctx = canvas.getContext('2d')!;
    ctx.drawImage(video, 0, 0);
    return [...ctx.getImageData(60, 80, 1, 1).data];
  }, (await page.locator('body').getAttribute('data-clip'))!);
  expect(accent[0]).toBeGreaterThan(200);
  expect(accent[2]).toBeLessThan(140);

  // Trim the start by a second with the keyboard; the next save is a second shorter.
  await panel.getByRole('slider', {name:'Clip start'}).focus();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  const trimmed = page.waitForEvent('download');
  await panel.getByRole('button', {name:'Save'}).click();
  await trimmed;
  const shorter = await durationOf(page, (await page.locator('body').getAttribute('data-clip'))!);
  expect(Math.abs(seconds - 1 - shorter)).toBeLessThan(.2);

  await expect(panel.getByRole('button', {name:'Done'})).toBeVisible();
  // A later background render (here for a new shape) does not show progress nobody asked for.
  await panel.getByRole('button', {name:'9:16'}).click();
  await page.waitForTimeout(1500);
  await expect(panel.locator('.clip-note')).not.toHaveText(/Preparing/);
  await panel.getByRole('button', {name:'16:9'}).click();
  // 9:16 saves a vertical 720×1280 clip of the same selection.
  await panel.getByRole('button', {name:'9:16'}).click();
  await expect(panel.getByRole('button', {name:'9:16'})).toHaveAttribute('aria-pressed','true');
  // Only the two buttons carry the pressed state, not the preview that shares data-format.
  await expect(panel.locator('[aria-pressed]')).toHaveCount(2);
  const tall = page.waitForEvent('download');
  await panel.getByRole('button', {name:'Save'}).click();
  expect((await tall).suggestedFilename()).toBe('lamp-clip-vertical.mp4');
  const size = await page.evaluate(async source => {
    const video = document.createElement('video');
    video.src = source;
    await new Promise(resolve => { video.onloadedmetadata = resolve; });
    return [video.videoWidth, video.videoHeight, video.duration];
  }, (await page.locator('body').getAttribute('data-clip'))!);
  expect(size.slice(0,2)).toEqual([720,1280]);
  expect(Math.abs(size[2] - shorter)).toBeLessThan(.2);

  await panel.getByRole('button', {name:'Done'}).click();
  await expect(panel).toBeHidden();
  await expect(record).toBeFocused();
  expect(errors).toEqual([]);
});

test('a clip that heard nothing says so before it is shared', async ({page}) => {
  // Without an AAC encoder no sound can reach the clip, as with a simulator without its relay.
  await page.addInitScript(() => Object.defineProperty(window, 'AudioEncoder', {value: undefined}));
  await page.goto('/?quality=low');
  await roomDrawn(page);
  const record = page.locator('#record');
  await record.click();
  await page.waitForTimeout(2000);
  await record.click();
  const panel = page.locator('#clip-panel');
  await expect(panel.locator('.clip-note')).toHaveText(/^No sound in this clip/);
  // It stays after a trim, and Save still works.
  await panel.getByRole('slider', {name:'Clip end'}).focus();
  await page.keyboard.press('ArrowLeft');
  await expect(panel.locator('.clip-note')).toHaveText(/^No sound in this clip/);
  const saved = page.waitForEvent('download');
  await panel.getByRole('button', {name:'Save'}).click();
  expect((await saved).suggestedFilename()).toBe('lamp-clip.mp4');
});

test('Share… hands the file to the share sheet, or saves it and opens a tagged X post', async ({page}) => {
  await page.addInitScript(() => {
    const shared: string[] = [];
    navigator.canShare = data => !!data?.files?.length && document.body.dataset.sheet === 'yes';
    navigator.share = async data => {
      shared.push(...(data?.files ?? []).map(f => f.name + ' ' + f.type), data?.text ?? '');
      document.body.dataset.shared = JSON.stringify(shared);
    };
    window.open = url => { document.body.dataset.opened = String(url); return null; };
  });
  await page.goto('/?quality=low');
  const record = page.locator('#record');
  await expect(record).toBeEnabled({timeout:45000});
  await roomDrawn(page);
  await page.evaluate(() => { document.body.dataset.sheet = 'yes'; });
  // R starts and stops a recording, like T and F for the panes and full screen.
  await page.keyboard.press('r');
  await expect(record).toHaveText(/■ Stop/);
  await page.waitForTimeout(2500);
  await page.keyboard.press('r');
  const panel = page.locator('#clip-panel');
  await panel.getByRole('button', {name:'Share…'}).click();
  await expect(page.locator('body')).toHaveAttribute('data-shared', /lamp-clip\.mp4 video\/mp4/, {timeout:30000});
  expect(await page.locator('body').getAttribute('data-shared')).toContain('#LampHackathon');

  // A browser that cannot share files saves the video and opens a ready post.
  await page.evaluate(() => { document.body.dataset.sheet = 'no'; });
  const saved = page.waitForEvent('download');
  await panel.getByRole('button', {name:'Share…'}).click();
  expect((await saved).suggestedFilename()).toBe('lamp-clip.mp4');
  const draft = new URL((await page.locator('body').getAttribute('data-opened'))!);
  expect(draft.origin + draft.pathname).toBe('https://x.com/intent/post');
  expect(draft.searchParams.get('text')).toContain('#LampHackathon');
  await expect(panel.locator('.clip-note')).toContainText('Attach the video you just saved');
  await expect(panel.getByRole('link', {name:'Open the post on X'})).toHaveAttribute('href', draft.href);
});

test("a moment's run is captured while it plays and offered at its end", async ({page}) => {
  await countEncoders(page);
  await keepClipURL(page);
  await page.goto('/?quality=low');
  await roomDrawn(page);
  // Play a short run on the simulator's stage, as pai sim play would.
  await page.evaluate(async () => {
    const link = window.mirror!.link;
    link.publish('sim/scene', {name:'home-office-morning', moments:[{name:'focus-timer', title:'Focus timer'}]});
    // The story the player shows: a clock jump is not story and is left out.
    const story = ['You lean in.', 'Clock x30', 'The build failed: 3 tests', 'You say: Yes!', 'The build passed'];
    const stage = (elapsed: number, playing: boolean, met: number) => link.publish('sim/stage', {
      scene:'home-office-morning', moment:'focus-timer', run:3, step:1, playing, paused:false, speed:1,
      elapsed_s:elapsed, duration_s:4, caption:story[elapsed] ?? '', people:[],
      goals:[0,1,2].map(i => ({say:'Goal '+i, status: i < met ? 'met' : 'pending'})),
    });
    for (let i = 0; i <= 4; i++) { stage(i, true, Math.min(2, i)); await new Promise(r => setTimeout(r, 1000)); }
    stage(4, false, 3);
  });
  expect(await page.locator('body').getAttribute('data-encoders')).toBe('1');
  const toast = page.locator('#clip-toast');
  await expect(toast).toBeVisible({timeout:10000});
  await expect(toast).toContainText('Nice, 3 of 3.');
  // The moment player can tell a clip of this run is ready.
  await expect(page.locator('body')).toHaveAttribute('data-run-clip', 'ready');
  await toast.getByRole('button', {name:'🎬 Clip this run?'}).click();
  const panel = page.locator('#clip-panel');
  await expect(panel).toBeVisible();
  await expect(panel.locator('.clip-pick')).toHaveText('Focus timer · ✓ 3/3');
  // The moment's story is burned into the clip as white captions.
  const captioned = await panel.evaluate(async (dialog: HTMLDialogElement) => {
    const video = dialog.querySelector('video')!;
    const overlay = dialog.querySelector<HTMLCanvasElement>('.clip-screen canvas')!;
    video.pause();
    // The fake bridge's own chatter can replace a story line, so look across the run.
    let most = 0;
    for (let at = .2; at < 5; at += .4) {
      video.currentTime = at;
      await new Promise(resolve => { video.onseeked = resolve; });
      await new Promise(resolve => setTimeout(resolve, 150));
      // Story lines are near white; robot lines are warm and people's lines blue.
      const band = overlay.getContext('2d')!.getImageData(160, 586, 960, 58).data;
      let white = 0;
      for (let k = 0; k < band.length; k += 4) if (band[k] > 236 && band[k+1] > 236 && band[k+2] > 236 && band[k+3] > 200) white++;
      most = Math.max(most, white);
    }
    return most;
  });
  expect(captioned).toBeGreaterThan(40);
  const saved = page.waitForEvent('download');
  await panel.getByRole('button', {name:'Save'}).click();
  expect((await saved).suggestedFilename()).toBe('lamp-focus-timer.mp4');
  const seconds = await durationOf(page, (await page.locator('body').getAttribute('data-clip'))!);
  expect(seconds).toBeGreaterThan(4.5);
  expect(seconds).toBeLessThan(7.5);
  await panel.getByRole('button', {name:'Done'}).click();
  await expect(toast).toBeHidden();
  // The player's own 🎬 Clip on its result card reopens the same run.
  expect(await page.evaluate(() => !window.dispatchEvent(new CustomEvent('mirror:clip',
    {cancelable:true, detail:{moment:'focus-timer', title:'Focus timer', score:'3/3', since:0, until:performance.now()}})))).toBe(true);
  await expect(panel).toBeVisible();
  await expect(panel.locator('.clip-pick')).toHaveText('Focus timer · ✓ 3/3');
  await panel.getByRole('button', {name:'Discard'}).click();
  await expect(panel).toBeHidden();
  // The dialog's close event, which lets the run go, comes just after the panel hides.
  await expect.poll(() => page.evaluate(() => !window.dispatchEvent(new CustomEvent('mirror:clip',
    {cancelable:true, detail:{until:performance.now()}})))).toBe(false);
});

for (const missed of [false, true]) {
  test(`Focus timer clip and toast count grouped goals (${missed ? 'one missed check' : 'perfect'})`, async ({page}) => {
    const file = JSON.parse(await readFile('../../scenes/focus-timer.json', 'utf8'));
    const {name, title, lasts, goals} = file.moments[0];
    await page.goto('/?quality=low');
    await roomDrawn(page);
    await page.evaluate(async ({name, title, lasts, goals, missed}) => {
      const link = window.mirror!.link;
      link.publish('sim/scene', {name:'home-office-morning', moments:[{name, title, lasts, goals}]});
      const stage = (playing: boolean) => link.publish('sim/stage', {
        scene:'home-office-morning', moment:name, run:7, playing, elapsed_s:playing ? 0 : lasts,
        duration_s:lasts, goals:goals.map(({say}: {say:string}, i:number) => ({
          say, status:playing ? 'pending' : missed && i === 1 ? 'missed' : 'met',
        })),
      });
      stage(true);
      await new Promise(resolve => setTimeout(resolve, 1500));
      stage(false);
    }, {name, title, lasts, goals, missed});
    const toast = page.locator('#clip-toast');
    await expect(toast).toBeVisible({timeout:10000});
    await expect(toast.locator('span')).toHaveText(missed ? '2 of 3.' : 'Nice, 3 of 3.');
    await toast.getByRole('button', {name:'🎬 Clip this run?'}).click();
    await expect(page.locator('#clip-panel .clip-pick')).toHaveText(
      missed ? 'Focus timer · 2/3' : 'Focus timer · ✓ 3/3');
  });
}

test("an earlier run's offer steps aside for a new run or room, and its clip stays reachable", async ({page}) => {
  await page.goto('/?quality=low');
  await roomDrawn(page);
  const toast = page.locator('#clip-toast');
  // Play `run`, ending after `seconds`, on the simulator's stage.
  const play = (run: number, seconds: number, end = true) => page.evaluate(async ({run, seconds, end}) => {
    const link = window.mirror!.link;
    link.publish('sim/scene', {name:'home-office-morning', moments:[{name:'focus-timer', title:'Focus timer'}]});
    const stage = (elapsed: number, playing: boolean) => link.publish('sim/stage', {
      scene:'home-office-morning', moment:'focus-timer', run, step:1, playing, paused:false, speed:1,
      elapsed_s:elapsed, duration_s:seconds, caption:'', people:[], goals:[{say:'Goal', status: playing ? 'pending' : 'met'}]});
    for (let i = 0; i <= seconds; i++) { stage(i, true); await new Promise(r => setTimeout(r, 1000)); }
    if (end) stage(seconds, false);
  }, {run, seconds, end});
  await play(21, 2);
  await expect(toast).toBeVisible({timeout:10000});
  // The next run starts: the old toast must not cover it, but run 21 can still be clipped.
  await play(22, 1, false);
  await expect(toast).toBeHidden();
  expect(await page.evaluate(() => !window.dispatchEvent(new CustomEvent('mirror:clip',
    {cancelable:true, detail:{since:0, until:performance.now()}})))).toBe(true);
  await expect(page.locator('#clip-panel')).toBeVisible();
  await page.locator('#clip-panel').getByRole('button', {name:'Discard'}).click();
  // A run that ends, then another that starts before its offer arrives: no toast at all.
  await page.evaluate(() => {
    const link = window.mirror!.link;
    const stage = (run: number, playing: boolean) => link.publish('sim/stage', {scene:'home-office-morning', moment:'focus-timer', run,
      step:1, playing, paused:false, speed:1, elapsed_s:1, duration_s:2, caption:'', people:[], goals:[{say:'Goal', status:'met'}]});
    stage(22, false);
    setTimeout(() => stage(23, true), 300);
  });
  await expect(page.locator('body')).toHaveAttribute('data-run-clip', 'ready', {timeout:10000});
  await page.waitForTimeout(500);
  await expect(toast).toBeHidden();
  // A room change hides an offer too.
  await play(24, 1);
  await expect(toast).toBeVisible({timeout:10000});
  await page.evaluate(() => window.dispatchEvent(new CustomEvent('mirror:place', {detail:{id:'living-room'}})));
  await expect(toast).toBeHidden();
  // A room change while the run's capture is still finishing: its offer arrives quietly.
  await page.evaluate(() => { delete document.body.dataset.runClip; });
  await play(25, 1);
  await page.evaluate(() => window.dispatchEvent(new CustomEvent('mirror:place', {detail:{id:'open-office'}})));
  await expect(page.locator('body')).toHaveAttribute('data-run-clip', 'ready', {timeout:10000});
  await page.waitForTimeout(500);
  await expect(toast).toBeHidden();
  expect(await page.evaluate(() => !window.dispatchEvent(new CustomEvent('mirror:clip',
    {cancelable:true, detail:{since:0, until:performance.now()}})))).toBe(true);
});

test('a late first keyframe preserves a cue 750 ms into the saved MP4', async ({page}) => {
  await page.route('**/codec-check', route => route.fulfill({contentType:'text/html',body:'<!doctype html>'}));
  await page.goto('/codec-check');
  test.skip(!await aacSupported(page));
  await keepClipURL(page);
  await page.addInitScript(() => {
    let start = Infinity;
    window.VideoEncoder = class extends VideoEncoder {
      constructor(init: VideoEncoderInit) {
        super({...init, output: (chunk, meta) => setTimeout(() => {
          init.output(chunk,meta);
          if (chunk.timestamp-start >= 1500000) document.body.dataset.cueReady = 'yes';
        },1500)});
        start = Infinity;
      }
      encode(frame: VideoFrame, options?: VideoEncoderEncodeOptions) {
        start = Math.min(start,frame.timestamp);
        super.encode(frame,options);
      }
    };
    // Replace the fake bridge's continuous tone with one short, timed beep.
    window.AudioEncoder = class extends AudioEncoder {
      encode(block: AudioData) {
        const data = new Float32Array(block.numberOfFrames);
        for (let i=0;i<data.length;i++) {
          const t = (block.timestamp-start)/1e6 + i/block.sampleRate;
          if (t>=.75 && t<.85) data[i] = .5*Math.sin(2*Math.PI*440*t);
        }
        const cue = new AudioData({format:'f32',numberOfChannels:1,numberOfFrames:data.length,
          sampleRate:block.sampleRate,timestamp:block.timestamp,data});
        try { super.encode(cue); } finally { cue.close(); }
      }
    };
  });
  await page.goto('/?quality=low');
  const record = page.locator('#record');
  await expect(record).toBeEnabled({timeout:45000});
  await record.click();
  await expect(page.locator('body')).toHaveAttribute('data-cue-ready','yes',{timeout:60000});
  await page.waitForTimeout(800);
  await record.click();
  const download = page.waitForEvent('download');
  await page.locator('#clip-panel').getByRole('button', {name:'Save'}).click();
  await download;
  const timing = await page.evaluate(async () => {
    const url = document.body.dataset.clip!;
    const context = new OfflineAudioContext(1,1,48000);
    const audio = await context.decodeAudioData(await (await fetch(url)).arrayBuffer());
    const video = document.createElement('video');
    video.src = url;
    await new Promise<void>((resolve,reject) => {
      video.onloadedmetadata = () => resolve();
      video.onerror = reject;
    });
    const onset = audio.getChannelData(0).findIndex(x => Math.abs(x)>.1) / audio.sampleRate;
    return {onset, audio:audio.duration, movie:video.duration};
  });
  console.log('Delayed keyframe clip',timing);
  expect(Math.abs(timing.onset-.75)).toBeLessThan(.08);
  expect(timing.movie-timing.audio).toBeLessThan(.15);
});

test('a discarded clip can come back with Undo for a few seconds', async ({page}) => {
  await page.goto('/?quality=low');
  await roomDrawn(page);
  const record = page.locator('#record');
  await record.click();
  await page.waitForTimeout(3000);
  await record.click();
  const panel = page.locator('#clip-panel');
  await expect(panel).toBeVisible();
  const length = await panel.locator('.clip-length').textContent();
  // Esc closes the panel, as a dialog should, but the clip is not lost yet.
  await page.keyboard.press('Escape');
  await expect(panel).toBeHidden();
  const undo = page.locator('#clip-undo');
  await expect(undo).toBeVisible();
  await undo.getByRole('button', {name:'Undo'}).click();
  await expect(panel).toBeVisible();
  await expect(panel.locator('.clip-length')).toHaveText(length!);
  // Discard, then let the offer pass: it goes away with its pictures.
  await panel.getByRole('button', {name:'Discard'}).click();
  await expect(undo).toBeVisible();
  await expect(undo).toBeHidden({timeout:10000});
  // Saving first means nothing was lost: Done closes without an Undo.
  await record.click();
  await page.waitForTimeout(2000);
  await record.click();
  const saved = page.waitForEvent('download');
  await panel.getByRole('button', {name:'Save'}).click();
  await saved;
  await panel.getByRole('button', {name:'Done'}).click();
  await expect(panel).toBeHidden();
  await expect(undo).toBeHidden();
});

test("a moment's offer waits behind Undo and shows once it ends", async ({page}) => {
  await page.goto('/?quality=low');
  await roomDrawn(page);
  const record = page.locator('#record');
  await record.click();
  await page.waitForTimeout(2400);
  await record.click();
  await expect(page.locator('#clip-panel')).toBeVisible();
  await page.keyboard.press('Escape');
  const undo = page.locator('#clip-undo'), toast = page.locator('#clip-toast');
  await expect(undo).toBeVisible();
  // A short run ends while Undo is still offered.
  await page.evaluate(async () => {
    const link = window.mirror!.link;
    link.publish('sim/scene', {name:'home-office-morning', moments:[{name:'focus-timer', title:'Focus timer'}]});
    const stage = (elapsed: number, playing: boolean) => link.publish('sim/stage', {
      scene:'home-office-morning', moment:'focus-timer', run:9, step:1, playing, paused:false, speed:1,
      elapsed_s:elapsed, duration_s:2, caption:'', people:[], goals:[{say:'Goal', status: playing ? 'pending' : 'met'}]});
    for (let i = 0; i <= 2; i++) { stage(i, true); await new Promise(r => setTimeout(r, 1000)); }
    stage(2, false);
  });
  await expect(page.locator('body')).toHaveAttribute('data-run-clip', 'ready', {timeout:10000});
  await expect(undo).toBeVisible();
  await expect(toast).toBeHidden();
  // Once Undo has gone, the run's offer takes its place.
  await expect(undo).toBeHidden({timeout:10000});
  await expect(toast).toBeVisible();
  await expect(toast).toContainText('Nice, 1 of 1.');
});

test("Undo, Save and Done still leave the waiting run's offer to show", async ({page}) => {
  await page.goto('/?quality=low');
  await roomDrawn(page);
  const record = page.locator('#record'), panel = page.locator('#clip-panel');
  await record.click();
  await page.waitForTimeout(2400);
  await record.click();
  await expect(panel).toBeVisible();
  await page.keyboard.press('Escape');
  const undo = page.locator('#clip-undo'), toast = page.locator('#clip-toast');
  await expect(undo).toBeVisible();
  await page.evaluate(async () => {
    const link = window.mirror!.link;
    link.publish('sim/scene', {name:'home-office-morning', moments:[{name:'focus-timer', title:'Focus timer'}]});
    const stage = (elapsed: number, playing: boolean) => link.publish('sim/stage', {
      scene:'home-office-morning', moment:'focus-timer', run:11, step:1, playing, paused:false, speed:1,
      elapsed_s:elapsed, duration_s:2, caption:'', people:[], goals:[{say:'Goal', status: playing ? 'pending' : 'met'}]});
    for (let i = 0; i <= 2; i++) { stage(i, true); await new Promise(r => setTimeout(r, 1000)); }
    stage(2, false);
  });
  await expect(page.locator('body')).toHaveAttribute('data-run-clip', 'ready', {timeout:10000});
  // Bring the recording back, keep it, and close: then the run's offer appears.
  await undo.getByRole('button', {name:'Undo'}).click();
  await expect(panel).toBeVisible();
  await expect(toast).toBeHidden();
  const saved = page.waitForEvent('download');
  await panel.getByRole('button', {name:'Save'}).click();
  await saved;
  await panel.getByRole('button', {name:'Done'}).click();
  await expect(panel).toBeHidden();
  await expect(toast).toBeVisible();
  await expect(toast).toContainText('Nice, 1 of 1.');
});
