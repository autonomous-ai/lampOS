import { expect, test } from '@playwright/test';

test('the morning person loads only for a requested moment', async ({ page }) => {
  const errors: string[] = [];
  const entries = new Set<string>();
  const assets: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('request', request => {
    const path = new URL(request.url()).pathname;
    if (path.endsWith('/mirror.js')) entries.add(request.url());
    if (/person\.(js|glb)$|basis_transcoder/.test(path)) assets.push(path);
  });
  await page.goto('/');
  const canvas = page.locator('#stage');
  await expect(canvas).toHaveAttribute('data-room', 'ready', { timeout: 30000 });
  expect(assets).toEqual([]);
  await page.goto('/?person=type');
  await expect(canvas).toHaveAttribute('data-person', 'type', { timeout: 60000 });
  await page.keyboard.press('t');
  await canvas.screenshot();
  expect(assets.filter(path => path.endsWith('.glb'))).toEqual(['/person.glb']);
  expect(entries.size).toBe(1);
  expect(errors).toEqual([]);
});
