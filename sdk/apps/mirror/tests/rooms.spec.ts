import { expect, test } from '@playwright/test';

// Poker night and the house party: chosen from the gallery, loaded only then, and left again for the home office.
for (const [id, label] of [['poker-night', 'Poker night'], ['house-party', 'House party']] as const) {
  test(`${label} loads from the gallery only when chosen`, async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', e => errors.push(e.message));
    // (A missing file is checked by its response below, since its console line has no address.)
    page.on('console', e => { if (e.type() === 'error' && !e.text().startsWith('Failed to load resource')) errors.push(e.text()); });
    page.on('response', response => { if (response.status() >= 400) errors.push(`${response.status()} ${new URL(response.url()).pathname}`); });
    const fetched: string[] = [];
    page.on('request', request => fetched.push(new URL(request.url()).pathname));
    await page.goto('/');
    await page.evaluate(() => window.mirror!.ready);
    await expect(page.locator('#stage')).toHaveAttribute('data-place', 'home-office-morning', { timeout: 30_000 });
    // (The gallery's picture may come early; the room itself may not.)
    const pack = () => fetched.filter(path => path.includes(id) && !path.endsWith('.jpg'));
    expect(pack(), 'nothing of the room before it is chosen').toEqual([]);

    await page.locator('#room').click();
    const picture = page.locator(`#gallery .place[data-room="${id}"]`);
    await expect(picture).toContainText(label);
    await picture.scrollIntoViewIfNeeded();
    await expect.poll(() => picture.locator('img').evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
    await picture.click();
    await expect(page.locator('#stage')).toHaveAttribute('data-place', id, { timeout: 30_000 });
    await expect(page.locator('#room')).toContainText(label);
    for (const part of [`rooms/${id}.glb`, `rooms/${id}.hdr`, `rooms/${id}-floor.webp`]) {
      expect(fetched.some(path => path.endsWith(part)), part).toBe(true);
    }

    await page.locator('#room').click();
    await page.locator('#gallery .place[data-room="home-office-morning"]').click();
    await expect(page.locator('#stage')).toHaveAttribute('data-place', 'home-office-morning');
    expect(errors.filter(error => !/rooms\/(hotel-front-desk|office-reception)\.jpg$/.test(error))).toEqual([]);
  });
}

// Every room opens without a console error: a room's still meshes are joined at load, and three.js reports a failed
// join only on the console (a page error alone misses it).
test('each room opens without a console error', async ({ page }) => {
  test.setTimeout(240_000);
  const errors: string[] = [];
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', e => { if (e.type() === 'error' && !e.text().startsWith('Failed to load resource')) errors.push(e.text()); });
  await page.goto('/');
  await page.evaluate(() => window.mirror!.ready);
  for (const id of ['poker-night', 'house-party', 'hotel-front-desk', 'office-reception', 'music-corner', 'photo-booth',
    'cat-desk', 'shop-counter', 'museum-exhibit']) {
    await page.locator('#room').click();
    const picture = page.locator(`#gallery .place[data-room="${id}"]`);
    await picture.scrollIntoViewIfNeeded();
    await picture.click();
    await expect(page.locator('#stage')).toHaveAttribute('data-place', id, { timeout: 30_000 });
    await page.waitForTimeout(500);
    expect(errors, id).toEqual([]);
  }
});
