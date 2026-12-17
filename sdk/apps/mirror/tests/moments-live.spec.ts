import { expect, test } from '@playwright/test';
import { spawn, type ChildProcess } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { savedLamp } from './saved-lamp.ts';

const sdk = resolve(process.env.MIRROR_SIM_SRC || '../../python/src');
const python = '.venv/bin/python';

async function stop(child?: ChildProcess) {
  if (child && child.exitCode === null && child.signalCode === null) {
    const exit = once(child, 'exit');
    child.kill('SIGTERM');
    await exit;
  }
}

test('a Python program earns all three Build light goals in Mirror', async ({ page }) => {
  test.skip(!existsSync(join(sdk, 'pai/sim_scenes.py')), 'Requires the scene simulator from #11335');
  const home = mkdtempSync(join(tmpdir(), 'mirror-moments-'));
  savedLamp(home);
  const env = { ...process.env, XDG_CONFIG_HOME: home, XDG_STATE_HOME: home, PYTHONPATH: sdk };
  const sim = spawn(python, ['-m', 'pai', 'sim', '--json', '--port', '0', '--mirror', 'dist'],
    { env, stdio: ['ignore', 'pipe', 'inherit'] });
  let program: ChildProcess | undefined;
  try {
    const first = await createInterface({ input: sim.stdout })[Symbol.asyncIterator]().next();
    if (first.done) throw new Error('No simulator address');
    const { robot } = JSON.parse(first.value);
    await page.goto(`http://${robot}/`);
    await page.locator('#learn-tour .tour-skip').click();
    const player = page.locator('#moments');
    await player.locator('.pill').click();
    const choice = player.getByLabel('Moment', { exact: true });
    await choice.selectOption('build-light');
    const card = player.locator('.card');
    await expect(card.locator('.goals li')).toHaveText(
      ['Turn red when the build breaks', 'Celebrate when it passes', 'Go back to its normal light']);

    program = spawn(python, ['dev/build-light.py'],
      { env: { ...env, ROBOT: robot }, stdio: ['ignore', 'pipe', 'inherit'] });
    const output: string[] = [];
    createInterface({ input: program.stdout! }).on('line', line => output.push(line));
    await expect.poll(() => output).toContain('Ready for Build light');
    await card.getByRole('button', { name: 'Try my program' }).click();
    await expect(player.locator('.caption')).toHaveText('The build failed: 3 tests', { timeout: 15_000 });
    await expect(player.locator('.live li[data-status=met]')).toHaveCount(1, { timeout: 15_000 });
    await expect(card.locator('.lead')).toHaveText('3 of 3 ✓ Nice!', { timeout: 50_000 });
    expect(output).toEqual(['Ready for Build light', 'failed', 'passed']);
    await choice.selectOption('');
    await expect(player.locator('.pill')).toBeVisible();
  } finally {
    await stop(program);
    await stop(sim);
    rmSync(home, { recursive: true, force: true });
  }
});

test('a failed room and its retry keep Mirror, Moments and the simulator together', async ({page}) => {
  const home = mkdtempSync(join(tmpdir(), 'mirror-fallback-'));
  const env = {...process.env, XDG_CONFIG_HOME:home, XDG_STATE_HOME:home, PYTHONPATH:sdk};
  const sim = spawn(python, ['-m','pai','sim','--json','--port','0','--mirror','dist'],
    {env,stdio:['ignore','pipe','inherit']});
  try {
    const first = await createInterface({input:sim.stdout})[Symbol.asyncIterator]().next();
    if (first.done) throw Error('No simulator address');
    await page.addInitScript(() => {
      Object.defineProperty(navigator,'mediaDevices',{value:{getUserMedia:async () => {
        document.body.dataset.asks = String(Number(document.body.dataset.asks || 0)+1);
        throw new DOMException('Test input','NotAllowedError');
      }}});
    });
    let fail = true;
    await page.route('**/rooms/hotel-front-desk.glb', route =>
      fail ? route.fulfill({status:503}) : route.continue());
    await page.goto('http://'+JSON.parse(first.value).robot+'/?quality=low');
    await page.locator('#learn-tour .tour-skip').click();
    await page.waitForFunction(() => [...window.mirror!.link.services.values()].some(s => s.name === 'sim/scene'));
    const pick = async (id:string) => {
      await page.click('#room');
      await page.click('#gallery [data-room="'+id+'"]');
    };
    const check = async (id:string, moment:string) => {
      await expect(page.locator('body')).toHaveAttribute('data-place',id);
      await expect(page.locator('#stage')).toHaveAttribute('data-place',id,{timeout:30000});
      await expect.poll(() => page.evaluate(async () =>
        (await window.mirror!.link.call('sim/scene',{}) as {scene:string}).scene)).toBe(id);
      await expect(page.locator('#moments option[value="'+moment+'"]')).toHaveCount(1);
    };
    const unavailable = page.getByText(/Room unavailable/);
    await pick('hotel-front-desk');
    await expect(unavailable).toBeVisible();
    await check('home-office-morning','focus-timer');
    await pick('live');
    await expect(page.locator('body')).toHaveAttribute('data-asks','2');
    await pick('hotel-front-desk');
    await expect(unavailable).toBeVisible();
    await check('home-office-morning','focus-timer');
    await expect(page.locator('body')).toHaveAttribute('data-asks','2');
    fail = false;
    await pick('hotel-front-desk');
    await check('hotel-front-desk','late-check-in');
    await expect(page.locator('#room-loading')).toBeHidden({timeout:30000});
  } finally {
    await stop(sim);
    rmSync(home,{recursive:true,force:true});
  }
});

test('Focus timer scores the same three goals on its result card and recorded clip', async ({page}) => {
  const home = mkdtempSync(join(tmpdir(), 'mirror-focus-'));
  const env = {...process.env, XDG_CONFIG_HOME: home, XDG_STATE_HOME: home, PYTHONPATH: sdk};
  const sim = spawn(python, ['-m', 'pai', 'sim', '--json', '--port', '0', '--mirror', 'dist'],
    {env, stdio: ['ignore', 'pipe', 'inherit']});
  try {
    const first = await createInterface({input: sim.stdout!})[Symbol.asyncIterator]().next();
    if (first.done) throw new Error('No simulator address');
    await page.goto(`http://${JSON.parse(first.value).robot}/?quality=low`);
    await page.locator('#learn-tour .tour-skip').click();
    await expect(page.locator('#record')).toBeEnabled({timeout:30000});
    const player = page.locator('#moments');
    await player.locator('.pill').click();
    await player.getByLabel('Moment', {exact:true}).selectOption('focus-timer');
    await player.getByLabel('Playback speed').selectOption('2');
    const card = player.locator('.card');
    await card.getByRole('button', {name:'Watch the example'}).click();
    await expect(card.locator('.lead')).toContainText('3 of 3 ✓ Nice!', {timeout:60000});
    await card.getByRole('button', {name:'🎬 Clip'}).click({timeout:15000});
    await expect(page.locator('#clip-panel .clip-pick')).toHaveText('Focus timer · ✓ 3/3');
  } finally {
    await stop(sim);
    rmSync(home, {recursive:true, force:true});
  }
});
