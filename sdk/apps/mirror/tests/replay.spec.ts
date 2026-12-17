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
