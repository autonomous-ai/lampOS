import { test, expect } from '@playwright/test';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { resolve } from 'node:path';
import { createInterface } from 'node:readline';

test('Try changes only the connected simulator using pai sim requests', async ({ page }, info) => {
  // Exercise the simulator even on laptops without capture permissions.
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'mediaDevices', { value: {
      async getUserMedia() { throw new DOMException('Test card only', 'NotAllowedError'); },
    } });
  });
  const home = info.outputPath('home');
  const sim = spawn('.venv/bin/python', ['-m','pai','sim','--json','--port','0','--mirror','dist'], {
    env: { ...process.env, PYTHONPATH: resolve('../../python/src'), XDG_CONFIG_HOME: home, XDG_STATE_HOME: home },
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  const lines = createInterface({ input: sim.stdout });
  try {
    const first = await lines[Symbol.asyncIterator]().next();
    if (first.done) throw new Error('pai sim did not start');
    await page.goto('http://' + JSON.parse(first.value).robot + '/?quality=low');
    await page.locator('#learn-tour').getByText('Skip').click();
    // Learn is open at the top of the left column without using the menu.
    await expect(page.locator('#side > #fold-learn[open]:first-child')).toBeVisible();
    const box = page.locator('#learn-body');
    const readings: Record<string, string> = {
      Clap: 'Last sudden sound -18 dBFS', 'Someone arrives': 'Someone is here', 'Someone leaves': 'Nobody here',
      'Stuffy air': '1520 ppm', 'Fresh air': '612 ppm',
    };
    // The overview offers every room event without opening a part first.
    await expect(box.getByRole('heading', { name: 'Try in the simulator' })).toBeVisible();
    for (const label of Object.keys(readings)) await expect(box.getByRole('button', { name: label, exact: true })).toBeEnabled();
    await box.getByRole('button', { name: 'Stuffy air', exact: true }).click();
    await expect(box.locator('output')).toHaveText('✓ Stuffy air · see Air sensors');
    await expect(box.locator('pre')).toHaveCount(0);
    for (const [part, labels] of [
      ['Microphones', ['Clap']],
      ['Camera', ['Someone arrives', 'Someone leaves']],
      ['Air sensors', ['Fresh air', 'Stuffy air']],
    ] as const) {
      await box.getByText('Parts', { exact: true }).click();
      await box.getByText(part, { exact: true }).click();
      for (const label of labels) {
        await box.getByText('Try · ' + label).click();
        const result = box.locator('output');
        await expect(box.locator('.learn-reading').filter({ hasText: readings[label] })).toBeVisible();
        await expect(result).toContainText('"sense"');
        await expect(box.locator('pre')).toContainText((await result.innerText()));
      }
    }
    await box.getByText('Parts', { exact: true }).click();
    expect(await page.evaluate(() => window.mirror!.link.reading('air/state'))).toBe(false);
    await box.getByText('Light ring').click();
    await box.getByText('Try · Light blue').click();
    await expect(box.locator('output')).toContainText(/blue/i);
    // A camera's picture shows as a picture, not as base64 text.
    await box.getByText('Parts', { exact: true }).click();
    await box.getByText('Camera', { exact: true }).click();
    await box.getByText('Try · Read camera/jpeg').click();
    const shot = box.locator('output img');
    await expect(shot).toBeVisible();
    expect(await shot.evaluate(image => (image as HTMLImageElement).naturalWidth)).toBeGreaterThan(0);
    await expect(box.locator('output')).toContainText(/A picture from camera\/jpeg, \d+ KB/);
    await expect(box.locator('output')).not.toContainText('/9j/');
  } finally {
    lines.close();
    if (sim.exitCode === null && sim.signalCode === null) {
      const exited = once(sim, 'exit');
      sim.kill('SIGINT');
      await exited;
    }
  }
});
