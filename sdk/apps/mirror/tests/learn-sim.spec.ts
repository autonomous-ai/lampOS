import { test, expect } from '@playwright/test';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { resolve } from 'node:path';
import { createInterface } from 'node:readline';

test('Try changes only the connected simulator using pai sim requests', async ({ page }, info) => {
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
    await page.click('#menu');
    await page.getByLabel('Learn', { exact: true }).check();
    const box = page.locator('#learn-body');
    for (const [part, labels] of [
      ['Microphones', ['Clap']],
      ['Camera', ['Someone arrives', 'Leaves']],
      ['Air sensors', ['Stuffy', 'Fresh']],
    ] as const) {
      await box.getByText('Parts', { exact: true }).click();
      await box.getByText(part, { exact: true }).click();
      for (const label of labels) {
        await box.getByText('Try · ' + label).click();
        const result = box.locator('output');
        await expect(result).toContainText('"sense"');
        await expect(box.locator('pre')).toContainText((await result.innerText()));
      }
    }
    await box.getByText('Parts', { exact: true }).click();
    await box.getByText('Light ring').click();
    await box.getByText('Try · Light blue').click();
    await expect(box.locator('output')).toContainText(/blue/i);
  } finally {
    lines.close();
    if (sim.exitCode === null && sim.signalCode === null) {
      const exited = once(sim, 'exit');
      sim.kill('SIGINT');
      await exited;
    }
  }
});
