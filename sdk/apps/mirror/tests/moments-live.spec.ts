import { expect, test } from '@playwright/test';
import { spawn, type ChildProcess } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { once } from 'node:events';
import { createInterface } from 'node:readline';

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
