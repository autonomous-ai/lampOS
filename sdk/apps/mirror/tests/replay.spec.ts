import { expect, test } from '@playwright/test';
import { readFile } from 'node:fs/promises';

test('rolling replay downloads an MP4 locally and the pane and header share device choices', async ({page}) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.goto('/?quality=low');
  const download = page.locator('#download');
  const mic = page.locator('#devices [data-device=mic]');
  const picture = page.locator('#devices [data-device=camera]');
  const voice = page.locator('#devices [data-device=speaker]');
  for (const device of [mic,picture,voice]) await expect(device).toHaveAttribute('aria-pressed','true');
  await expect(download).toBeEnabled({timeout:45000});
  await page.waitForTimeout(3200);
  const result = page.waitForEvent('download');
  await download.click();
  const file = await result;
  expect(file.suggestedFilename()).toBe('physicalai-replay.mp4');
  const data = await readFile(await file.path());
  expect(data.toString('ascii',4,8)).toBe('ftyp');
  expect(data.includes(Buffer.from('avc1'))).toBe(true);
  if (await page.evaluate(async () => typeof AudioEncoder !== 'undefined' &&
    (await AudioEncoder.isConfigSupported({codec:'mp4a.40.2',sampleRate:48000,numberOfChannels:1,bitrate:96000})).supported)) {
    expect(data.includes(Buffer.from('mp4a'))).toBe(true);
  }
  await page.keyboard.press('t');
  await expect(page.locator('#panels')).toBeHidden();
  await picture.click();
  await mic.click();
  await voice.click();
  await page.keyboard.press('t');
  await expect(page.locator('#camera-toggle')).toHaveAttribute('aria-pressed','false');
  await expect(page.locator('#camera-frame')).toBeHidden();
  await expect(page.locator('#sound-pane [data-device=speaker]')).toHaveAttribute('aria-pressed','false');
  await page.reload();
  for (const device of [mic,picture,voice]) await expect(device).toHaveAttribute('aria-pressed','false');
  await page.click('#sound-pane [data-device=mic]');
  await expect(mic).toHaveAttribute('aria-pressed','true');
  expect(errors).toEqual([]);
});

test('Share starts a local MP4 download before opening the tagged draft', async ({page}) => {
  await page.addInitScript(() => {
    const events: string[] = [];
    const click = HTMLAnchorElement.prototype.click;
    HTMLAnchorElement.prototype.click = function () {
      events.push(this.download);
      click.call(this);
    };
    window.open = url => {
      events.push(String(url));
      document.body.dataset.shareEvents = JSON.stringify(events);
      return null;
    };
  });
  await page.goto('/?quality=low');
  const share = page.locator('#share');
  await expect(share).toBeEnabled({timeout:45000});
  await page.keyboard.press('t');
  const result = page.waitForEvent('download');
  await share.click();
  const file = await result;
  const [filename, url] = JSON.parse((await page.locator('body').getAttribute('data-share-events'))!);
  expect(filename).toBe(file.suggestedFilename());
  const draft = new URL(url);
  expect(draft.origin + draft.pathname).toBe('https://x.com/intent/post');
  expect(draft.searchParams.get('text')).toContain('#LampHackathon');
  expect((await readFile(await file.path())).toString('ascii',4,8)).toBe('ftyp');
});

test('a late first keyframe preserves a cue 750 ms into the saved MP4', async ({page}) => {
  await page.route('**/codec-check', route => route.fulfill({contentType:'text/html',body:'<!doctype html>'}));
  await page.goto('/codec-check');
  test.skip(!await page.evaluate(async () => typeof AudioEncoder !== 'undefined' &&
    (await AudioEncoder.isConfigSupported({codec:'mp4a.40.2',sampleRate:48000,numberOfChannels:1,bitrate:96000})).supported));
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
    const create = URL.createObjectURL.bind(URL);
    URL.createObjectURL = blob => {
      const url = create(blob);
      if (blob instanceof Blob && blob.type === 'video/mp4') document.body.dataset.clip = url;
      return url;
    };
  });
  await page.goto('/?quality=low');
  await expect(page.locator('body')).toHaveAttribute('data-cue-ready','yes',{timeout:60000});
  await expect(page.locator('#replay-seconds')).toHaveText(/\d+ s/);
  const download = page.waitForEvent('download');
  await page.click('#download');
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
  console.log('Delayed replay',timing);
  expect(Math.abs(timing.onset-.75)).toBeLessThan(.08);
  expect(timing.movie-timing.audio).toBeLessThan(.15);
});
